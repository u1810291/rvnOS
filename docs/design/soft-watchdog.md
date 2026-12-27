# Soft watchdog (F4)

Roadmap item F4 of `../plans/reliability-and-energy-roadmap.md`, risk R4 of `../research/reliability-and-energy-analysis.md`, test REL-002. A hang
used to be silent: a CPU looping with interrupts masked, or two CPUs holding two locks in opposite
order, left the machine frozen with no evidence, and on the phone it needs a power cycle. Now the
kernel stops itself through the fatal-fault path (`fatal-faults.md`) and prints one report that names
the stuck CPU or lock and carries every CPU's recent event ring.

## What it does

Two detectors share one limit (default 1000 ms).

| Detector | Where | Catches | Needs |
|---|---|---|---|
| Heartbeat | `kernel/src/watchdog.rs`, called from every timer interrupt | a CPU that has taken no timer interrupt for longer than the limit: interrupts masked in a loop, or stuck inside a critical section | a second CPU (a CPU cannot see itself hang) |
| Bounded lock wait | `SpinLock::wait_for` in `crates/kcore/src/sync.rs` | a lock waited on for longer than the limit, which is a deadlock or a holder that hung | any CPU count above one |

* **Heartbeat.** Each timer interrupt stores the counter in the CPU's slot. Each interrupt also looks
  at every other online CPU's slot; one older than the limit makes the checking CPU panic with
  `WATCHDOG: cpuN has taken no timer interrupt for X ms (limit L ms), detected on cpuM`. A CPU that
  is online but has not ticked yet is timed from the moment a checker first saw it, so a CPU that
  hangs before its first tick is caught as well (this was a real gap during development: the first
  induced hang happened 1 ms after the CPU came up).
* **Bounded lock wait.** The uncontended path reads no timer. A waiter reads the counter once when it
  starts to wait and once every 1024 spins; past the limit it panics with
  `WATCHDOG: cpuN waited X ms for lock 0x... (limit L ms), held by cpuM`. This is the detector for a
  deadlock between two CPUs, which have both stopped ticking and so cannot be seen by the heartbeat.
  `SpinLock` also records the longest wait that ended normally.
* Both use only atomics. The watchdog never waits for the thing it watches.
* The report is the F1 report. The stuck CPU shows as `NOT STOPPED: no acknowledgement` (it cannot take
  the stop IPI with interrupts masked), and its event ring shows what it did last.

### Report from the induced masked loop (`-smp 2`, `watchdog=200`)

```
message : panicked at kernel/src/watchdog.rs:84:13:
WATCHDOG: cpu1 has taken no timer interrupt for 200 ms (limit 200 ms), detected on cpu0; ...
cpus    :
  cpu0: reporting
  cpu1: NOT STOPPED: no acknowledgement (interrupts masked or hung); its trace may be torn
...
  cpu1: 1 of 1 events
    -  225460 us  irq        0x0 0x0
```

cpu1's ring says the last thing it did was take interrupt 0 (the call IPI that started the loop), 225 ms
before the panic. The same run's deadlock report names the lock and the holder:
`WATCHDOG: cpu0 waited 200 ms for lock 0xffff00004028a408 (limit 200 ms), held by cpu1`.

## Controls

| Argument | Meaning |
|---|---|
| `watchdog=<ms>` | limit in milliseconds, at least 50 (a few ticks, so one late tick cannot trip it) |
| `watchdog=off` | rollback: no heartbeat check and no lock-wait limit |
| `crashtest=hang-masked` | cpu1 loops with interrupts masked (needs `-smp 2` or more) |
| `crashtest=hang-deadlock` | cpu0 and cpu1 take two locks in opposite orders (needs `-smp 2` or more) |
| `crashtest=soak soak=<s>` | two workers per CPU for `s` seconds (default 60): a shared lock, sleeps, 2 ms of non-yielding work, console output; powers off and prints the longest gaps |

## Where the limit comes from

The roadmap asks for a limit derived from the measured maximum interrupts-masked interval, not a guess.
The kernel records, always, the longest gap between two timer interrupts on each CPU and the longest
completed lock wait, and the selftest prints them. QEMU TCG, `-smp 4`, release build, 8 boots each:

| Condition | Longest timer gap (any CPU) | Longest lock wait |
|---|---|---|
| Idle host | 34.8 ms (typical boot: 11.3 ms; the period is 10 ms) | 1.44 ms |
| Host oversubscribed by 10 `yes` processes on 8 cores | 78.3 ms | 41.7 ms |

The default is 1000 ms, which is 12.8 times the worst gap observed under load and 28.7 times the worst
idle gap. The margin is a stated choice, not a derived one. These are QEMU numbers: they include host
scheduling jitter and say nothing about the phone, where console output is slower (a console lock held
across a long report could be waited on for longer) and the interrupts-masked intervals are unmeasured.
Treat 1000 ms as the QEMU default and re-derive it on the device.

## Verification

All on QEMU TCG. Commands are in `scripts/test-qemu.sh`.

| Check | Result |
|---|---|
| Masked loop, `-smp 2`, `watchdog=200` | one report, stopped after 209 ms (limit 200) |
| Lock deadlock, `-smp 2`, `watchdog=200` | one report, stopped after 200 ms; names the lock and its holder |
| Masked loop, `-smp 4`, default limit | one report, stopped after 1006 ms (limit 1000) |
| Each report | one `KERNEL PANIC`; contains the trace section and the end marker; the stall is within `limit .. limit + 30 ms` |
| `watchdog=off` | the same hang is not reported (the harness timeout ends it) |
| Soak, `-smp 4`, 20 s, default limit | no report; longest timer gap 10.1 to 11.3 ms per CPU in the suite run (a stand-alone run saw up to 62 ms from host jitter), far under the limit |
| Selftest, `-smp 4` | new row `watchdog-heartbeat`: every online CPU's heartbeat advances |
| Host tests | 6 new, in `crates/sched/src/watchdog.rs`: parsing, unit conversion, stale-heartbeat decision including the race where a peer's beat is newer than the checker's `now` |

### Planted-bug controls

Each bug was planted, the build confirmed to have changed, the watchdog rows run, and the bug reverted.

| Planted bug | Result |
|---|---|
| Heartbeat check never fires | masked-loop and default-limit rows FAIL (hang until the harness timeout); the deadlock row still passes, as it should |
| Lock-wait limit never set | the deadlock row FAILS; the others pass |
| A CPU that has not ticked yet is skipped | masked-loop and default-limit rows FAIL |
| Limit 50 times too small (20 ms) | the three hang rows FAIL on the stall window; the soak row still PASSES, because unloaded gaps (about 12 ms) are under 20 ms |
| Limit 500 times too small (2 ms) | the soak row FAILS |

The last two together show what the soak can and cannot say: it is evidence of no false positive **at the
limit used and under the load applied**, nothing more.

## Not done, and limits

* **The 1-hour loaded soak of REL-002 has not been run.** What exists is a 20 s soak in the suite and the
  16 selftest boots in the measurement table. Zero false positives is shown for those, not for an hour.
* **A single CPU cannot detect its own masked loop.** With one CPU the heartbeat has nobody to check it
  (the lock-wait limit still works). A hardware watchdog would cover this; the `google,gs101-wdt`
  nodes are unverified on the device (R4) and untouched here.
* **No starvation report.** The roadmap also proposes reporting a runnable thread that has not been
  scheduled for a second threshold. That needs per-thread timestamps in the scheduler and is not
  included. REL-005 (a lock-order checker) is not included either; the lock-wait limit finds a
  deadlock after the fact, not the cycle before it.
* **Tickless idle is exempt, so a hang while idle is not seen by the heartbeat.** F2 stops the tick
  on idle CPUs. `tick::idle_enter` and `idle_leave` call `watchdog::set_idle`: the heartbeat check
  skips an idle CPU, and on leaving idle its heartbeat restarts from that moment, so idle time never
  counts against the limit (idle ticks are also left out of the measured gaps). A CPU that hangs
  with interrupts masked while it is in idle is therefore not reported by the heartbeat; the bounded
  lock wait still applies. This was added when F4 met F2 in `main`, and checked by the full suite
  on the merged tree (idle soak, induced hangs); the 20 s soak and the induced-hang rows ran with
  tickless idle on.
* **A long legitimate critical section would trip it.** Anything that holds a lock or masks interrupts
  for longer than the limit is reported as a hang. The measured maxima in QEMU are far below 1000 ms;
  the phone's are unknown.

## Cost

QEMU TCG, `-smp 4`, release build, `bench`, 5 interleaved runs of `main` and this branch, medians:

| | `main` | F4 |
|---|---|---|
| `syscall_null` | 1712 ns | 1705 ns |
| `yield_switch` (a yield through the scheduler lock) | 18544 ns | 18603 ns |

The differences (0.4 % and 0.3 %) are inside the run-to-run spread (`yield_switch` ranged 17051 to 18796 ns).
The uncontended lock path gained one branch and no timer read; each tick gains a store and a loop over
the other CPUs' slots. Not measured on the phone.
