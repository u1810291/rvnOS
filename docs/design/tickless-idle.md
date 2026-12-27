# Tickless idle (F2)

Roadmap item F2 (`../plans/reliability-and-energy-roadmap.md`, risk R5). An idle CPU no longer takes the 100 Hz scheduling
tick. Its timer is armed only for the earliest sleeper, or left off.

## Behaviour

- Each CPU has a periodic tick (`HZ = 100`) that charges the running thread's time slice.
- When a CPU runs its **idle thread**, there is nothing to charge. `tick::idle_enter()` (called by
  the idle loops before each `wfi`) suspends the tick and programs the timer for the earliest sleeper
  on that CPU, or stops it when there is none. Any other interrupt (device, IPI) still wakes the CPU.
- When the scheduler switches to a thread that is not idle, `tick::idle_leave()` (called from
  `reschedule`) restarts the tick one period from now, or at an earlier sleeper's deadline.
- A job in a secondary CPU's mailbox is work, not idleness, so it leaves idle first (it may wait on
  ticks).
- The decision of when the timer must fire is the pure function `sched::timer_target`, tested on the
  host. Sleeper deadlines are absolute counter values (PR #7), so skipping ticks cannot delay them.
- Rollback: boot argument `tick=periodic` keeps the tick running while idle (the old behaviour).

## Measurement (ENR-001, QEMU TCG, 4 CPUs)

The `idle-wakeups` selftest row counts timer interrupts per CPU while the boot thread sleeps 500 ms,
so every CPU is idle.

| Mode | Timer interrupts per CPU in about 500 ms |
|---|---|
| periodic tick (before this change) | `[51, 51, 51, 51]` in 502 ms |
| `tick=periodic` (rollback, after) | `[51, 50, 50, 50]` in 501 ms |
| tickless (default) | `[1, 0, 0, 0]` in 504 ms |

The single interrupt on CPU 0 is the boot thread's own sleep deadline. The row's limit in tickless
mode is 3 per CPU. These are single runs of a deterministic count, not timings.

## Verification

- `cargo test`: 190 passed (188 before plus the two `timer_target` tests).
- Full `scripts/test-qemu.sh`: exit 0, 25 PASS, 0 FAIL. This includes the sleep rows, the preemption
  and fairness rows, the user-mode rows, and two new rows: tickless idle, and the `tick=periodic`
  rollback.
- One defect found on the way: the per-CPU timer check (`smp-percpu`) runs on a secondary CPU's idle
  thread and waits for ticks, so it failed once the tick was suspended. Fixed by leaving idle around
  a mailbox job.
- Planted-bug controls (reverted; none is in the tree), 2 of 2 caught:
  - the tick never restarts after idle: 8 rows fail (`sched-preempt`, `smp-percpu`, the user-mode
    rows);
  - a sleeper's deadline is ignored while idle: the boot hangs and the run is killed by the timeout.
    (My first attempt at this plant did not apply, because rustfmt had reflowed the text. I noticed
    that the suite still passed, checked the plant was in the build, and redid it.)

## Limits

- Not measured on the phone: the energy effect is unproven (evidence class E5 until ENR-005), as is
  the real interrupt controller's behaviour with the timer stopped.
- Only the idle thread is tickless. A thread that waits with `wfi` in a loop (the debug shell does:
  it sleeps 10 ms per poll) is a normal thread and keeps its tick; the shell's poll is itself 100
  wakeups per second on CPU 0. A UART receive interrupt would remove it; this is not done here.
- `sched-switch` reads 1190, 1336 and 1965 ns per switch in three single runs (before, after,
  rollback). QEMU under wall-clock TCG varies that much between runs, so this document draws no
  conclusion about switch cost. The roadmap's interleaved-median comparison (PRF-001) was not run.
- The SCH-003 model test does not yet have a tick-skipping operation; only the pure `timer_target`
  decision is covered on the host. The glue is covered by the QEMU rows and the controls above.
