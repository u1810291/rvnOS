# Fatal faults: policy, report and event ring (task F1)

Status (2026-12-26): implemented and tested in QEMU only. Nothing here has run on the Pixel.
Design background and evidence classes: `../research/reliability-and-energy-analysis.md` (risks R1, R2, R13) and
`../plans/reliability-and-energy-roadmap.md` (task F1).

## What changed

Before F1 a panic printed one message (for an unhandled exception: ELR, FAR, SPSR and four
registers) and halted **that CPU only**; the other CPUs kept running, and nothing identified the
thread, the build, or what happened just before.

Now a fatal fault does the following, in this order:
1. The first CPU to panic owns the report. A later panic on another CPU halts quietly; a panic
   while the report is being written prints one `NESTED PANIC` line and halts (no recursion).
2. It sends a stop IPI (SGI 3) to every other online CPU and waits up to two scheduling ticks
   (20 ms) for acknowledgements.
3. It force-releases the console lock, which a stopped CPU may have died holding.
4. It prints one bounded report (below).
5. It applies the policy: `panic=halt|poweroff|reset|legacy` (default: power off when the run
   asked for it with `selftest`, `poweroff` or `bench`, otherwise halt).

A panic is never recovered from.

## The report

```
================ KERNEL PANIC ================
build   : <commit> (<profile>)
message : <panic message with file:line>
where   : cpu<N>, thread <tid> "<name>"
exception frame (<vector>):            <- only for an unhandled exception
  ELR .. FAR .. SPSR .. ESR .. SP_EL0 ..
  x0 .. x30 (four per line)
cpus    :  one line per CPU: reporting / stopped / NOT STOPPED / not started
threads : up to 16 threads: id, name, cpu, priority, state, run time, switches, current marker
trace   : the last 12 events of each CPU, with the time before the panic
================ end of panic report ================
```
About 50-60 lines on four CPUs. The scheduler is read with a try-lock: if the panic happened
inside the scheduler lock the report says "scheduler state unavailable (its lock is held)"
instead of waiting or panicking again.

## The event ring

`kernel/src/trace.rs`: 256 events per CPU (3 words each, about 6 KiB per CPU) in `.bss`. An event
is one atomic slot reservation and three stores: no lock, no allocation, no formatting. Recorded:
interrupt dispatch, system call entry (number and first argument), context switch, user fault,
sleep, explicit wake-up, and the panic and stop events themselves. Only the owner of the report
reads the rings. An entry of a CPU that did not stop may be torn, and the report says so.
Not recorded before the MMU is on (atomic read-modify-write is not allowed there).

**Cost, measured in QEMU TCG** (interleaved runs on this Mac, 6 per setting, the unchanged v1
benchmark `bench`, ring on versus `trace=off`; QEMU timing, not hardware):

| Benchmark | ring on, median | ring off, median | on / off |
|---|---|---|---|
| null system call | 2305 ns | 2011 ns | 1.146 |
| context switch (yield) | 27330 ns | 24718 ns | 1.106 |

A first version with an ordered counter read gave 1.152 and 1.119. The cost is the worst case
(one event per call in a tight loop); in TCG most of it is the emulated register reads and the
atomic add. The effect on real cores is **not measured**. The ring is on by default; `trace=off`
turns it off. Whether 10-15% on these micro-benchmarks is acceptable is a decision for the
project owner, and instruction counts (PRF-001) would say how much of it is emulation.

## Boot arguments

| Argument | Effect |
|---|---|
| `panic=halt` | print the report, leave the machine halted |
| `panic=poweroff` | print the report, PSCI `SYSTEM_OFF` |
| `panic=reset` | print the report, PSCI `SYSTEM_RESET`. **No limit on reboot loops yet** (a counter that survives a reset is not available); leave it off unless watched |
| `panic=legacy` | the one-line message of before F1, no report (rollback) |
| `trace=off` | do not record events |
| `crashtest=<kind>` | fault injection: `brk` (default), `dabt`, `iabt`, `lock`, `tick`, `secondary`, `peer-hang` |

## Verification

Acceptance rows in `scripts/test-qemu.sh` (test REL-001 of `../testing/test-plan.md`/`../plans/reliability-and-energy-roadmap.md`),
each on four CPUs; all passed (suite 35 PASS, 0 FAIL):

| Kind | What is injected | Required in the output |
|---|---|---|
| `brk` | unhandled breakpoint at EL1 | the frame, `x30`, ELR |
| `dabt` | read of an unmapped kernel address | data abort EC 0x25, FAR equal to that address |
| `iabt` | branch to an unmapped kernel address | instruction abort EC 0x21, ELR equal to that address |
| `lock` | panic while holding the scheduler lock | "scheduler state unavailable" |
| `tick` | panic inside the tick interrupt handler | the message, an `irq` event |
| `secondary` | panic on CPU 1 | `where: cpu1`, `cpu0: stopped` |
| `peer-hang` | CPU 1 hangs holding the console lock with interrupts masked | `cpu1: NOT STOPPED`, and the report still prints |

Every row also requires: exactly one `KERNEL PANIC`, the build line, the CPU table, the trace,
the end marker, no CPU left running (except the deliberate one in `peer-hang`), and a clean
power-off. Policy rows: `halt` (report, stays up), `reset` (report, PSCI reset), `legacy`
(one line, no report).

The new rows were checked against planted bugs (reverted afterwards; nothing planted is in the
tree):

| Planted bug | Result |
|---|---|
| the stop IPI never sent | three CPUs reported `NOT STOPPED`: the rows fail |
| the console lock not force-released | `peer-hang` never prints a report (exit 142): the row fails |
| the report waits for the scheduler lock | `NESTED PANIC` and no report (exit 142): the row fails; the recursion guard worked |

## Limits

- A CPU can be stopped only if it takes interrupts. A CPU running with interrupts masked is
  reported as `NOT STOPPED` after 20 ms; the GIC's NMI feature is not used.
- The ring and thread list of a CPU that did not stop may be torn.
- The report is on the console only. Nothing survives a reset: whether memory or a register
  survives a warm reset on the phone is unknown (see `../research/reliability-and-energy-analysis.md` section 1.5).
- A panic before the MMU is on takes the single-CPU path with plain accesses; no stop IPI is sent
  before the other CPUs exist.
- Output speed on the phone's UART, PSCI reset behaviour with a RAM-booted kernel, and the
  stop IPI on the real GIC are untested.
- User faults are not panics: a faulting process is still killed alone.
