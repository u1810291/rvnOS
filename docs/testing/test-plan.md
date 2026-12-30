# Next-generation test plan

Status (2026-12-26): **analysis only.** Nothing in this plan has been implemented or run. What was
done: read the sources listed in section 0, read the recorded benchmark logs of the first GitHub
run (5 boots per system), and checked that every cited external source exists. No kernel or
benchmark code was changed. The v1 benchmark results stay as the baseline (section 6).

## 0. What was inspected

| Area | Evidence read |
|---|---|
| Sleep and timer | `kernel/src/sched.rs` (`sleep_ms`, `park_timeout`), `kernel/src/tick.rs`, `crates/sched/src/lib.rs` (`tick`, `sleep_current`, `wake`), `crates/kcore/src/timer.rs` |
| Syscalls | `kernel/src/process.rs` (`syscall`, `write`, `sys::*`), `user/ulib/src/lib.rs` |
| Benchmarks | `crates/benchcore`, `user/init` (`bench_solo`, `bench_yield`), `kernel/src/bench.rs`, `tools/linux-bench`, `tools/bench-compare.py`, the downloaded logs of run 51910863823 |
| Existing tests | `kernel/src/selftest.rs` (about 50 named checks), host tests per crate (mm 22, fdt 16, virtio 16, mmio 14, devgraph 13, sched 12, gic-v3 12, smmu-v3 11, ...; 173 in total), `scripts/test-qemu.sh` (24 acceptance rows) |
| Roadmap | `docs/plans/kernel-and-pixel-roadmap.md` (K0-K9 done), `docs/guides/pixel-first-boot.md` |

What the source shows the kernel has (so tests may rely on it): SMP up to 8 CPUs, a preemptive
priority scheduler (100 Hz tick, 2-tick slice), per-process address spaces with ASIDs and EL0/EL1
separation, PAN, per-thread FP/SIMD state, a frame allocator, a heap, a PSCI power-off, virtio
devices behind an SMMU, and a user-space compositor interface. What it does **not** have, as far
as the source shows: a high-resolution timer (sleeps are tick-granular), guard pages below kernel
stacks (a search for "guard" in `kernel/`, `kcore` and `mm` finds none), a network stack, or any
GS101-specific driver that has run on hardware.

## 1. The seven existing benchmarks: what they establish

All seven are performance measurements. None is evidence of correctness, security or fairness.
The environment is QEMU TCG (software emulation) on a shared GitHub runner; the timer is the
emulated virtual counter (`CNTVCT_EL0`), which in TCG follows the host clock, so every absolute
number includes host scheduling noise. Only same-run ratios mean anything. The report prints
medians only (no spread), so statistical confidence is not yet recorded.

| Benchmark | What is actually measured | Components exercised | Not tested / misleading | Independent correctness tests needed |
|---|---|---|---|---|
| Null syscall (ratio 0.09) | 200,000 `getpid`: `svc`, handler, `current_pid()` (a locked map lookup in this kernel), return. Linux: musl `getpid` through its syscall entry. | Exception entry/exit, dispatch | Linux's path includes more (audit, seccomp, tracing hooks, mitigations: not enumerated here, unverified). In TCG, time follows the **number of emulated instructions**, so the ratio mostly compares instruction counts, not cycles. Says nothing about argument validation or error paths. | SYS-001 |
| Context switch (0.28) | Each process times its own 20,000 yields while a peer also yields. One yield involves a switch **to** the peer and one back: about two switches and two syscalls per reported "yield". Ours: two processes (separate address spaces). Linux: two **threads** of one process (shared address space, so cheaper in principle). | Syscall, scheduler pick, switch, TTBR0/ASID | Unequal semantics (processes vs threads; Linux 6.18 uses EEVDF, whose `sched_yield` behaviour is not ours). The last yields of each process run without a peer. Says nothing about register integrity. | SCH-001, SCH-003 |
| Integer hash (0.98) | xorshift rounds; same compiled code both sides. | CPU only | Ratio near 1.0 is expected: it shows the harness is fair, not that either kernel is fast. | none (pure code) |
| 32x32 f64 matrix (0.98) | same | CPU, FP unit; hard-float user code | same; per-thread FP state correctness is tested by `user-fp-state` (synchronous yields only) | SCH-001 (asynchronous preemption) |
| Sieve (0.96) | strided memory access over 30 KB | L1/L2 behaviour of the emulator | Not an allocator or MMU test | MEM-001, MEM-003 |
| Sleep 10 ms (1.87) | 5 sleeps of 10 ms, back to back, total/5 | `sleep_ms`, tick, scheduler wake | See section 2: the result is the worst case of the code's own rounding rule | TMR-001, TMR-002 |
| Boot (0.06) | Ours: kernel entry to first EL0 instruction (first-user mark). Linux: the `Run /init` timestamp. | Kernel boot | Different start points; Linux initialises a defconfig worth of drivers. Not comparable; indicative only. | PRF-001 |

## 2. The sleep discrepancy (investigation, with evidence and a falsifiable prediction)

**Evidence in the source (read, not yet confirmed by a test):**
- `tick.rs`: `HZ = 100`, so the tick is 10 ms; the periodic tick is the **only** time source for
  sleeping (`crates/sched` `tick()` wakes threads whose `until <= now`).
- `sched.rs::sleep_ms`: `ticks = ceil(ms * HZ / 1000).max(1)`; `until = ticks_on(cpu) + ticks + 1`.
  The comment says the wake-up "lands within one tick after `ms`".
- The existing check `sched-sleep` only accepts 50-80 ms for `sleep_ms(50)`.

**Model (derived from those lines).** Let `k = max(1, ceil(ms / 10))` and let `phi` in `[0, 10)` ms
be the time since the last tick when `sleep_ms` is called. The thread wakes at tick `T + k + 1`,
i.e. after `(k + 1) * 10 - phi` ms. So a sleep lasts between `10k` (exclusive) and `10k + 10` ms.

| `ms` | `k` | Predicted duration | "within one tick after ms" holds? |
|---|---|---|---|
| 0 | 1 | (10, 20] ms | no: a zero-duration sleep takes 10-20 ms |
| 1 | 1 | (10, 20] ms | no |
| 10 | 1 | (10, 20] ms | yes (limit 20) |
| 11 | 2 | (20, 30] ms | no (limit 21) |
| 50 | 5 | (50, 60] ms | yes |

**Why the benchmark shows 19.7 ms.** The five sleeps run back to back. Each sleep ends at a tick, so
the next one starts almost at `phi = 0`, giving about `20 - phi`. The measured 19.7 ms implies
`phi` of about 0.3 ms, a plausible wake-up-to-next-call latency. So the benchmark is phase-locked to
the tick and always reports the **worst case** of the documented rounding rule. Linux's 10.5 ms
reflects a high-resolution timer (see `nanosleep(2)`, `hrtimers`, and the timer slack in
`prctl(2)`).

**This is a hypothesis until TMR-001 and TMR-002 run.** Competing explanations that the same
experiments must exclude:

| Hypothesis | What it predicts | How the experiment separates it |
|---|---|---|
| H1 Tick rounding + extra tick (design) | Sawtooth in `ms` with the table above; uniform spread over (10k, 10k+10] when phase varies | TMR-001 phase sweep |
| H2 Benchmark phase-lock | Constant about 19.7 ms back to back, but spread over the full window with random phase | TMR-001: compare back-to-back against random-phase |
| H3 Timer programmed wrongly | Tick interval not 10 ms (frequency / HZ wrong) | TMR-002: tick-interval histogram; `late_ticks` |
| H4 Wake-up latency | Wake later than its tick by a large, load-dependent amount | TMR-002: (user instruction after wake) minus (tick deadline) |
| H5 QEMU/host jitter | Variance changes with accelerator and host load; mean unchanged | repeat under HVF and under `-icount` (deterministic virtual time, QEMU docs) |
| H6 Method error | Clock source or loop overhead wrong | cross-check against the kernel's own `tick::ticks()` and `CNTVCT_EL0` |

**Implementation options after the cause is confirmed (not decided here):** document the 1-2 tick
rounding as the contract; or program the virtual timer's compare value (`set_virtual_deadline`
already exists) for the earliest sleeper, which needs a deadline queue instead of the per-tick scan
(note: `Scheduler::tick` currently allocates a `Vec` and scans every thread on each tick, with the
scheduler lock held; the cost grows with the thread count).

### Filesystem and program tests (P1 and P2, added later)

Boot argument `fstest` with `root=0` on a copy of an image made by `scripts/make-root-image.sh`
(the files of the ext2 test images, the user programs and some that must be refused)
(`kernel/src/fstest.rs`, `kernel/src/fstest/exec.rs`, `kernel/src/fstest/fork.rs`); it ends with `FSTEST: PASS` or `FAIL`. Rows: `spawn-heap` (first, on a heap not yet cut up), `spawn-large`, `fs-read`, `fs-errors`,
`fs-concurrent`, `fs-close-on-exit`, `spawn-path`, `spawn-errors`, `spawn-from-user`,
`spawn-leak`, `wait-status`, `wait-sleep`, `wait-errors`, `wait-kill`, `orphans`, `spawn-storm`,
`wait-race`, `tpidr`, `icache` (cannot fail under TCG), `exec-basic`, `exec-state`, `exec-files`,
`exec-errors`, `exec-chain`, `exec-busy`, `exec-kill`, `exec-threads-of-others`, `exec-framebuffer` (`SKIP`
without a display), `fork-basic`, `fork-isolation`, `fork-kernel-writes`, `fork-files`,
`fork-exec-wait`, `fork-churn`, `fork-framebuffer` (`SKIP` without a display), `fork-oom`,
`fork-storm`, `fork-tlb`, `fork-cross-page`, `kill-at-start`, `fs-unbind`. `spawn-storm` and
`fork-storm` also start a program from the kernel while a user program holds every table entry it
may. The rules of the process
table are host tests in `crates/proctable`, with a fixed-seed model test.

P3.1 adds the `fstest` rows `map-basic`, `map-errors`, `map-partial`, `map-fork`, `map-exec`, `map-faults`,
`map-churn`, `map-oom`, `map-freed-at-wait` and `map-framebuffer` (`SKIP` without a display)
(`kernel/src/fstest/map.rs`, `user/progs/src/bin/mapper.rs`), and the self-test rows `map-shared-release`,
`aspace-cow-threads`, `aspace-map-threads` and `aspace-unmap-reuse` (`kernel/src/selftest/aspace.rs`): kernel
threads on several CPUs run on one address space. The list of mapped ranges has host tests in
`crates/mm/src/window.rs`, one against a model.
The programs have no `unsafe` access to a mapping. The kernel reads and writes it for them, through a pipe
(`ulib::mem::Mover`); accesses from EL0 are those of a thread whose stack is the mapping, also on both sides of a
`fork`. With `threads=1` the rows leave these out. A process that must die by a fault unmaps the stack under its own
thread, or overflows the first thread's (`ulib::thread::fault`).

P3.2 adds the `fstest` rows `thread-basic`, `thread-memory`, `thread-tid`, `thread-causes`, `thread-wait`,
`thread-limits`, `thread-errors`, `thread-fork`, `thread-exit-first`, `thread-exit-last`, `thread-end-exit`,
`thread-end-fault`, `thread-end-kill`, `thread-exec-main`, `thread-exec-other`, `thread-exec-race`,
`thread-end-left`, `thread-kill`, `thread-churn`, `thread-system-limit` and `thread-framebuffer` (`SKIP` without a
display) (`kernel/src/fstest/thread.rs`, `user/progs/src/bin/threader.rs`). With `threads=1` they are replaced by
`thread-off`. The rules (first cause, who must leave, `exec`, a child taken once) have host tests in
`crates/proctable`, among them random interleavings (`interleaving_tests.rs`).

P3.3 adds the `fstest` rows `futex-errors`, `futex-huge`, `futex-order`, `futex-apart`, `futex-hand-over`,
`futex-one-cpu`, `futex-race`, `futex-mutex`, `futex-condvar`, `futex-join`, `futex-fork`, `futex-end-exit`,
`futex-end-fault`, `futex-end-exec`, `futex-end-kill`, `futex-last` and `futex-churn`
(`kernel/src/fstest/futex.rs`, `user/progs/src/bin/futexer.rs`). With `threads=1` they are replaced by `futex-off`.
Sleeps there have no time limit: a lost wake-up makes the row fail after 30 s. The programs also print the time of one
hand-over between two CPUs and of locking a free mutex, for information. The queue has host tests and a part in the random
interleavings of `crates/proctable`.

P3.4 adds the `fstest` rows `pipe-basic`, `pipe-dup`, `pipe-spawn`, `pipe-fork`, `pipe-chain`, `pipe-chain-broken`,
`pipe-stream` (100 MB with a checksum), `pipe-memory` (refused memory), `pipe-close` (ends closed at every moment),
`pipe-end` (a process ends while its threads sleep at pipes) and `pipe-leak` (`kernel/src/fstest/pipe.rs`,
`user/progs/src/bin/piper.rs`), and host tests of the state in `crates/pipe`. With `threads=1`, `pipe-close` and
`pipe-end` are left out. The new row `futex-gap` changes a word just as a thread goes to sleep there.

Twelve deliberate mistakes were put into the pipes one at a time (2026-12-29, four CPUs, HVF, one run each):

| Mistake | Caught by |
|---|---|
| A reader enters the list without looking again | host tests, `pipe-close`, `pipe-leak` |
| Reading does not wake writers | host tests, `pipe-fork`, `pipe-chain`, `pipe-stream` and others |
| Closing the end to write wakes nobody | host tests, `pipe-stream`, `pipe-close`, `pipe-end` |
| Closing the end to read wakes nobody | host tests, `pipe-close`, `pipe-end` |
| Bytes leave the ring before the program has them | `pipe-basic` |
| Two readers copy at once | `pipe-close` |
| A piece enters in parts | `pipe-fork` |
| A sleeper does not ask whether it must leave | `pipe-end` |
| The reading lock is kept while sleeping | `pipe-end` |
| A sleeper refused its place sleeps without a limit | `pipe-memory` |
| `pipe` with a bad address leaves its descriptors open | `pipe-basic` |
| The shell keeps a copy of an end | `pipe-chain`, `pipe-chain-broken` |

`futex-gap` caught a kernel that reads the word before it enters the queue in 5 of 5 boots (four CPUs, HVF). Limits: with
one CPU a close never came before the other side's call, so `pipe-close` needs two for its full sweep; and a program gets
`ENOMEM` from `pipe` only through missing frames, as the refused heap allocations are tested from a kernel thread.

P3.5, step 1, adds the `fstest` rows `signal-basic` (every call, refusal and default, and how soon a program that never
enters the kernel is interrupted), `signal-registers` (all registers kept over signals whose handler overwrites them, while
the program runs and while it sleeps in a call) and `signal-frame` (2000 children that return from a handler with a wrong
frame or stack pointer) (`kernel/src/fstest/signal.rs`, `user/progs/src/bin/signaler.rs`). Each of the first two runs with the
child on another CPU and on the same one. All run with `threads=1` too. The frame and the flags a program may set have host
tests in `crates/signal`. Who takes a signal has host tests in `crates/proctable`, among them random interleavings
(`signal_tests.rs`) that compare the table with a plain model. Before every call these and those of `interleaving_tests.rs`
also check the flag that lets a thread go to EL0 without the table's lock (`asked_tests.rs`). The system call sweep of the
self-test calls the first three with bad arguments. In these rows a process has one thread; which of several takes a signal
is for step 4.

Step 2 adds three rows, each with the children on another CPU and on the same one, and with `threads=1`:

- `signal-sleep`: 400 signals for each of `wait`, `sleep_ms`, `futex_wait` (with and without a time limit), a pipe's `read`
  and `write`, and a write of 64 KiB under way, sent from 100 µs before the call to 100 µs into it. The handler runs once
  and the call gives `EINTR` or its result; the long write gives whole pieces and loses no byte. A call of over 2 s fails.
  Data that is there and a futex waiter that was chosen come before `EINTR`; ignored and blocked signals end no call; of two
  threads that sleep one goes on. `read_input` with an input device.
- `signal-ready`: 50 times a byte, then a signal, for a pipe's `read`, and room, then a signal, for its `write`, while the kernel
  pauses between its look at the pipe and the one for a signal. Without the second look at the pipe it fails at once; `signal-sleep`
  found that gap by chance, once in many boots.
- `signal-child`: a handler for signal 17 finds 32 children that end at once or one by one, each once, and always a status.
  Not handled, the signal ends no `wait`; a finished child comes before `EINTR`.
- `signal-family`: the table "Fork, exec, spawn, threads" of the design, and `kill` on a parent, a sibling and an orphan.

The random interleavings on the host have calls that sleep, claims, and threads that leave with one. With `threads=1` the parts
with two threads are left out. On one CPU a signal hardly ever comes between a call's look and its sleep.

Three deliberate mistakes, one at a time (2026-12-29, four CPUs, HVF, one run each):

| Mistake | Caught by |
|---|---|
| `signal_return` does not restore x30 | `signal-registers` |
| q0 to q31 are not saved in the frame | `signal-registers` |
| No new look at the waiting signals after a mask change | host tests, `signal-basic` |

Five more for step 2, in the same way:

| Mistake | Caught by |
|---|---|
| `EINTR` without claiming the signal | host tests; `signal-sleep` in 1 of 5 boots, while its two-thread part was still being changed |
| A thread leaves with its claimed signal | host tests only (since step 4 also `signal-threads`) |
| `wait` prefers `EINTR` to a finished child | host tests, `signal-child` |
| The signal for a child is sent before its status is there | `signal-child` |
| A thread that has claimed a signal is chosen for the next of the same | host tests only (since step 4 also `signal-threads`) |

Six boots of the benchmarks before and after, alternating (one CPU, HVF): `getpid` 56.6 and 56.1 ns, a yield between two
processes 321.7 and 318.7 ns; no difference beyond the noise.

Step 3 adds the row `signal-job`: 100 jobs, twice, each with two programs of which one is always in a `fork`, in several
descendants with and without a parent, and one always in a `spawn`. One signal 9 at a moment that changes leaves none of them
and loses nothing; a program of another job goes on; job 0, which is none, reaches nobody. The host tests of `crates/proctable`
signal jobs and refuse children in the random interleavings too. The keys kept and thrown away, the line, `&` and the arguments
of `kill` have host tests in `crates/cmdline`. The job `shell_signals` of `scripts/test-qemu.sh` types all this on the console:
Ctrl-C to two programs joined by a pipe, one asleep and one waiting for its data, to a family with an orphan, to a program that
handles it, which Ctrl-\ then ends, and at the prompt; `&`, `kill` and its refusals; keys typed ahead. `ps` shows nothing left
in the end.

| Mistake (2026-12-29, one at a time, one run each) | Caught by |
|---|---|
| A process that is ending may get a child | host tests, `signal-job` |
| An orphan loses its job | host tests, `signal-job`, `shell_signals` |
| `run` returns when the first program has ended | `shell_signals` |
| Ctrl-C does not throw away what was typed before it | host tests, `shell_signals` |

Step 4 adds five rows with a program of their own (`user/progs/src/bin/stormer.rs`), each with the children on another CPU and
on the same one. They take 8.5 s of the 94 s of `fstest` (four CPUs, HVF).

- `signal-threads` (not with `threads=1`):
  - 10,000 bursts of up to three signals to a process with nine threads, which block and unblock at random, end, make new
    ones, and sleep for ever in `futex_wait`, `sleep_ms` or a pipe's `read`. Nothing but a signal ends such a sleep, so one
    that is lost is never found by chance: the program says so after 3 s. Every handler reports a number to the sender, which
    sends the next burst when all are in. No handler runs in a thread that blocks its signal.
  - The thread that was chosen ends as the signal comes; the other one must be woken. A signal to a thread that has not begun:
    the handler comes before the thread's first instruction (one CPU), or at once and not at the next tick.
  - The same signal again while a thread has claimed the first and has not handled it: another thread that sleeps takes it. The
    first handler does not return until then, so a signal left with the first thread shows.
  - `exec` in one thread drives out one that has claimed a signal. That thread sleeps with no room for a frame on its stack.
    So if it takes the signal the process ends, and if not, the signal must be there when the new program unblocks it.

  The last two moments last well under a microsecond. The sender moves to and fro around them, and two processes keep the
  process table locked nearly all the time, which makes them longer. That takes four CPUs; with fewer they are hardly ever hit.
- `signal-nested`: three handlers inside each other in all six orders, a handler that unblocks its own signal and is interrupted
  by it to a depth of 40, and 300 handlers interrupted by another process. In each, all registers are checked, and the mask
  after every return is the one before.
- `signal-stack`: a frame that just fits, is moved down to a multiple of 16, crosses into pages nothing was written to, or lies
  on two pages shared after a `fork`, whose other copy does not change; one that is partly or wholly outside the mapping or over
  code ends the process. (`map` gives memory at once, so only the shared pages are filled in on the way.)
- `signal-end`: 40 signals each, from before the end to after it, to a child that exits, ends by `thread_exit`, a fault, `exec`
  or signal 9, with the signal at its default, ignored, handled or blocked, with and without two more threads. The status is
  one of those possible, and the parent's handler for signal 17 finds each child once.
- `signal-leak`: 300 short processes with pipe streams, threads, handlers and `exec`, about half ended by a signal in the
  middle, and all of the above in short, twice: nothing is lost.

Deliberate mistakes (2026-12-29, one at a time, four CPUs, HVF, only the signal rows; five boots for the last five, one for
the others):

| Mistake | Host tests | On the kernel |
|---|---|---|
| `signal_return` does not restore the condition flags | no | `signal-registers`, `signal-nested`, `signal-leak` |
| It takes the whole of SPSR from the frame | yes | the kernel stops in `signal-frame` |
| It does not restore the mask | no | all rows but `signal-job`; several hang until their time limit |
| The frame is not aligned to 16 bytes | yes | `signal-stack`, `signal-leak` |
| `exec` keeps the handlers | yes | `signal-family`, `signal-threads`, `signal-end`, `signal-leak` |
| A thread leaves with its claimed signal | yes | `signal-threads` in 5 of 5 boots |
| A thread that has claimed a signal is chosen for the next of the same | yes | `signal-threads` in 4 of 5 |
| `EINTR` without claiming the signal | yes | `signal-sleep`, `signal-threads`, `signal-leak` in 5 of 5 |
| No new look when a thread leaves | yes | `signal-threads`, `signal-leak` in 5 of 5 |
| A new thread enters EL0 without the check for signals | no | `signal-threads`, `signal-leak` in 5 of 5 |

A signal that a thread has taken for its handler, whose first instruction it has not reached when `exec` drives it out, is gone
with the old program. No test looks at that. The measurements are in [`benchmarks.md`](benchmarks.md).

An independent review of P3 (2026-12-29, reading only) found four mistakes that no test had shown. Each has one now, which fails
when the mistake is put back:

| Mistake | Caught by |
|---|---|
| A new page table is linked before its zeroes are ordered for other CPUs | 15 host tests of `crates/mm`: their memory refuses such a link |
| A page is mapped before its contents are ordered (copy-on-write) | host test `the_contents_of_a_page_are_ordered_before_its_entry` |
| `pipe` ignores the reserve of the kernel heap | `pipe-memory`, `pipe-leak` |
| A child that never started leaves its parent's waiting threads asleep | host tests of `crates/proctable` |

The host tests show that the barrier is asked for, in the right place. That the CPU then does it right is not tested: no run on
QEMU or the Mac ever showed the first two mistakes. The row `el0-counters` checks on every CPU that a program which reads
CNTVCT_EL0 or CNTPCT_EL0 is ended.

The self-test row `sleep-lock-memory` (`kernel/src/selftest/lock.rs`) refuses a thread its place in the queue of a
`SleepLock`, alone and behind a full queue: it does not get the lock while that is held, then gets it once although nobody
wakes it, and so do the others. Two deliberate mistakes, one at a time (2026-12-29, four CPUs, HVF, one run each), both
fail the row: the refused thread sleeps without a limit, or gives up.

The self-test rows `sched-wake-first` (a sleeper beside 6 busy threads of its priority: how late it wakes) and
`sched-wake-fair` (3 busy threads beside two that wake each other for ever: their part of the ticks), and the `fstest` row
`exec-busy` (a program from disk and 5 execs of it beside 8 busy threads of the kernel on the same CPU) look at the rule that a
woken thread goes first. They run with one CPU too. The policy has host tests in `crates/sched`; the random model test compares
each switch with a plain second version and checks the credit, the queue of each thread and that none waits longer than a
computed number of ticks. Deliberate mistakes, one at a time (2026-12-29; boots with four CPUs, HVF, one run each):

| Mistake | Host tests that fail | Self-test rows that fail |
|---|---|---|
| Woken threads never lose credit | 3, with the model test | `sched-wake-fair` (6% for the busy ones) |
| A displaced thread goes to the back of its queue | 4, with the model test | not run |
| A woken thread goes to the back of the normal queue, as before | 11, with the model test | `sched-wake-first` (113 ms late), `sched-wake-fair` (100% for the busy ones) |

`scripts/test-qemu.sh` adds
`files and programs from disk` on three transports, with one CPU, with `threads=1` and, on Apple
Silicon, under HVF; `init` from
`/sbin/init`; the embedded `init` on a disk without it; a `root=` disk that is not ext2; and
`ls`/`cat`, and `run`, Ctrl-C and `kill`, typed into the shell. Without `mke2fs` the cases that need the image print `SKIP`. See
[`filesystem.md`](../design/filesystem.md) and
[`processes-from-disk.md`](../design/processes-from-disk.md).

## 3. Deliverable 1: coverage gap analysis

"Perf" = measured speed only. "Func" = pass/fail correctness test.

| Subsystem | Existing test/benchmark | Establishes | Does not establish | Remaining risk | Proposed | Prerequisite |
|---|---|---|---|---|---|---|
| Syscalls | `user-hello`, `user-efault`, `user-pan`; perf: null syscall | Valid calls work; one bad kernel pointer is refused with EFAULT | Unknown numbers, argument extremes, register preservation, address arithmetic, state after refusal | Wrapping address arithmetic or a missed check becomes a kernel fault; ABI drift | SYS-001 | none |
| Scheduler | `sched-switch`, `sched-preempt` (fairness over 1 s), `sched-priority`, `sched-wakeup`, `sched-wake-first`, `sched-wake-fair`, `sched-reap`, host tests incl. `fairness_simulation`; perf: yield | Basic switching, preemption, fairness for 4 spinners, no lost wake-up in a two-thread hand-off | State kept across **asynchronous** preemption; random operation sequences; many tasks; exits during sleep | Rare interleavings, queue corruption | SCH-001, SCH-002, SCH-003 | none |
| Timers/sleep | `timer-irq` (tick count and span), `sched-sleep` (50-80 ms); perf: sleep 10 ms | Tick fires about every 10 ms; `sleep_ms(50)` is in range | Sub-tick and zero sleeps, ordering of deadlines, jitter, drift, latency | Contract mismatch (section 2), O(n) scan | TMR-001, TMR-002 | none |
| Memory: frames/heap | mm host tests (22: bitmap, heap, paging), `frame-test`, `smp-heap`, `user-cleanup` (frames back to baseline for one process) | Allocator logic on typical and a few edge cases | Randomised sequences, exhaustion and recovery, many processes, ASID reuse and wrap | Leak or stale-translation bug under churn | MEM-001, MEM-003 | none |
| Memory: stacks | none (user fault tests use unmapped loads) | User stack is mapped zeroed with a guard region above | Overflow below the stack; kernel stack overflow (no guard pages found) | Silent corruption of a neighbour | MEM-002 | kernel part needs guard pages |
| Exceptions | `exception-brk`, `user-fault-unmapped`, `user-fault-kernel-write`, `user-privileged`, `user-preempt-kill`, `crashtest` | Three fault classes kill only the offender; one kernel panic path | Instruction aborts, undefined opcodes, alignment, EL0 BRK, write to read-only text; accuracy of ESR/FAR in reports; repeated faults | Wrong diagnostics on the device, state corruption after many faults | EXC-001, EXC-002 | none |
| Parsers | fdt 16 and elf 4 host tests, fixtures | Known-good and a few bad inputs | Arbitrary byte strings | Panic or hang on a real bootloader's DTB | FUZ-001 | none |
| Boot | timeline marks, M2/M3 numbers in the kernel roadmap | Typical boot time on QEMU | Spread, per-phase budget, footprint, variants of RAM/DTB layout | Hard-coded assumptions that only a real DTB reveals | HW-001, PRF-001 | none |
| Reliability | none beyond suite repeats (5 boots/config) | A boot repeats | Hours of mixed load, leak slope, rare races | Intermittent failures | SCH-002, MEM-001 | none |
| Hardware readiness | `pixel-bootimg.sh` round-trip checks, host-built boot image, PIXEL-FIRST-BOOT checklist (never run) | Image format on the host | Caches, memory ordering, real GIC/UART/timer, firmware handoff | Everything GS101-specific | section 8, HW-002 | the phone, a UART |

## 4. Deliverable 2: ranked new scenarios

Ranking weighs defect severity, chance of finding a real defect, coverage not already present,
cost, CI automation and relevance to the phone. "Now" = runnable on today's kernel; "Blocked" lists
the missing feature. Tolerances are derived from the 10 ms tick, the architecture, or measured
distributions, not chosen arbitrarily; where a tolerance must be measured first, the scenario says so.

### 1. TMR-001: sleep-latency sweep with phase control (now)
1. **Objective:** measure the real duration of `sleep_ms(ms)` for sub-tick, exact-tick and non-multiple values at every phase of the tick; confirm or refute H1/H2.
2. **Justification:** section 2; contract text in `sched.rs`; kernel timekeeping and hrtimer documentation for the Linux contrast.
3. **Preconditions:** `clock` syscall (exists); a user mode in `user/init` (new mode number).
4. **Procedure:** for `ms` in {0, 1, 2, 5, 9, 10, 11, 15, 19, 20, 21, 50, 99, 100}: 500 samples each in two variants: (a) back to back, (b) before each sleep spin for a pseudo-random time in [0, 10 ms) from a fixed-seed generator so phase is uniform. Record each duration in ns.
5. **Expected:** (b) fills (10k, 10k+10] ms uniformly; (a) clusters near 10k+10 minus the call latency.
6. **Pass/fail:** hard: every sample >= `ms` (the contract's "at least"); model: every sample within `(10k, 10k + 10 ms + delta]`, `delta` = the p99.9 wake latency measured by TMR-002 on the same run. **Expected to flag** `ms` = 0, 1, 11 against the code's own "within one tick after ms" comment; the maintainers then choose to fix the code or the comment.
7. **Diagnostics:** per-`ms` min/p50/p99/max, a histogram, tick count at call and at wake.
8. **Environment:** QEMU TCG, HVF and `-icount`; one CPU and four.
9. **Safety:** none (user-space, bounded).
10. **Automation:** a new `bench`-style boot argument; checked by a script in `scripts/test-qemu.sh`.
11. **Dependencies:** none. 12. **Limits:** shows the tick-granular behaviour only; accuracy on the Pixel needs its own run.

### 2. SYS-001: syscall ABI and pointer-boundary robustness (now)
1. **Objective:** find any syscall input that crashes the kernel, leaks state, clobbers a register, or returns an undocumented value.
2. **Justification:** the ABI promises "all other registers preserved" (`ulib`); `write` adds an offset to a user address (`buf + done`) and relies on `copy_from_user` for validation (whether that function rejects wrapped addresses is **unverified**); syzkaller is the standard tool for this class of defect.
3. **Preconditions:** none.
4. **Procedure:** a user mode loops over syscall numbers 0..4096 plus every `2^n` and `2^n - 1` and `u64::MAX`; for each, argument sets built from {0, 1, 0xffff_ffff, `1<<63`, `u64::MAX`, a mapped user address, the last byte of user space, a kernel (TTBR1) address, an unaligned address}; plus `write` and `read_input` with buffers that straddle the end of a mapped page or the user-range top, `len` in {0, 1, 4096, 4097, `u64::MAX`}. Before and after each call, set x1..x30 to a pattern and compare. Skip calls that legitimately never return or block (`exit`, `read_input` with no input, `sleep_ms` large).
5. **Expected:** result in the documented set (0, count, `ENOSYS`, `EINVAL`, `EFAULT`, `EBUSY`, `ENODEV`); registers other than x0 unchanged; process alive or killed by a user fault.
6. **Pass/fail:** no kernel panic; no register change; frame and heap counters equal before and after the sweep; a result outside the documented set fails.
7. **Diagnostics:** the failing (number, args), result, fault registers.
8. **Environment:** QEMU, one CPU and four. 9. **Safety:** user-space only; a kernel crash is the failure signal, so run it as its own boot.
10. **Automation:** `scripts/test-qemu.sh` row; sweep takes seconds.
11. **Dependencies:** none (PAN probe stays disabled outside the self-test). 12. **Limits:** does not reach drivers that are not behind a syscall; coverage is input-space, not path-guided (a syzkaller-style fuzzer would be the follow-up).

### 3. SCH-001: register and FP/SIMD integrity across asynchronous preemption (now)
1. **Objective:** prove x0..x30, SP, NZCV, TPIDR_EL0, q0..q31, FPCR and FPSR survive being preempted at arbitrary instructions.
2. **Justification:** `user-fp-state` only yields through `svc`, so the timer-interrupt save/restore path for user threads is untested for register contents; a missed register shows up only under preemption.
3. **Preconditions:** none.
4. **Procedure:** four processes pinned to one CPU, each fills every register with a pattern unique to its pid, then spins verifying them without any syscall for 2 s of wall time (about 200 preemptions at 10 ms), covering both integer and vector code paths; a fifth process makes syscalls and sleeps to add varied switch reasons.
5. **Expected:** no mismatch. 6. **Pass/fail:** zero mismatches and at least 100 observed preemptions (counted from `switches`); a mismatch reports register and process.
7. **Diagnostics:** switch counts, register name, expected and actual value. 8. **Environment:** QEMU one CPU, then four. 9. **Safety:** user-space.
10. **Automation:** new user mode plus selftest row. 11. **Dependencies:** none. 12. **Limits:** TCG preempts at translation-block boundaries, so mid-block interrupts are underrepresented; HVF gives true asynchronous interrupts.

### 4. MEM-001: process lifecycle churn, leaks and ASID reuse (now)
1. **Objective:** detect leaks and stale translations after many create/exit/kill cycles, including ASID exhaustion and reuse.
2. **Justification:** `user-cleanup` checks frames for a single process; `AddressSpace::new` can fail with "out of ASIDs", but ASID rollover and reuse is not exercised.
3. **Preconditions:** none.
4. **Procedure:** spawn and end 20,000 processes in a pseudo-random mix (normal exit, faulting exit, killed while sleeping, killed while runnable), several alive at once; every 1,000 cycles record free frames, heap bytes, number of processes, kernel threads and ASIDs in use. A second phase gives each process a distinct memory pattern and checks it after many reuse generations.
5. **Expected:** all counters return to the baseline; no process sees another's pattern.
6. **Pass/fail:** counters equal the baseline at the end and have slope zero (linear fit across the checkpoints within one allocation unit); zero cross-process pattern mismatches.
7. **Diagnostics:** the checkpoint table, the seed. 8. **Environment:** QEMU; run length scaled for CI (fast) and nightly (long). 9. **Safety:** user-space. 10. **Automation:** selftest row plus a nightly workflow. 11. **Dependencies:** none. 12. **Limits:** TLB behaviour is emulator-defined.

### 5. SCH-003: randomised operation sequences on the scheduler model (now, host)
1. **Objective:** find violations of scheduler invariants over long random sequences of add/spawn/block/wake/sleep/tick/exit.
2. **Justification:** `crates/sched` is pure logic and runs on the host; property-based testing (proptest) and model checking (Kani, loom for interleavings) are the usual tools; 12 host tests cover only hand-written cases.
3. **Preconditions:** add `proptest` as a dev-dependency of `sched` (a dev-dependency does not enter the kernel image).
4. **Procedure:** generate sequences of 1..500 operations over up to 16 threads and 4 CPUs; after each, run an invariant checker: each thread is in exactly one place (running, one queue, sleeping, blocked, exited); no duplicates in queues; a sleeper with `until <= now` is runnable after `tick`; a `wake` on a running thread sets `wake_pending` and the next block returns at once; no runnable thread is invisible to `schedule`.
5. **Expected:** invariants hold. 6. **Pass/fail:** 100,000 cases pass; a failure shrinks to a minimal sequence and its seed is printed.
7. **Diagnostics:** the shrunk sequence. 8. **Environment:** host `cargo test`, runs in CI. 9. **Safety:** none.
10. **Automation:** part of `cargo test`. 11. **Dependencies:** none. 12. **Limits:** models the policy, not the SMP locking or interrupt masking (that is SCH-002).

### 6. FUZ-001: parser fuzzing: device tree and ELF (now, host)
1. **Objective:** make sure `fdt` and `elf` never panic, loop or read out of bounds on arbitrary bytes.
2. **Justification:** the DTB comes from the bootloader and an ELF from a file; on the phone the DTB is an input the project does not control. `cargo-fuzz` (libFuzzer) is the standard Rust tool.
3. **Preconditions:** a `fuzz/` directory; seed corpus from `crates/fdt/tests/fixtures` (including the GS101 DTB) and the init ELF.
4. **Procedure:** fuzz `Fdt::parse` plus every accessor (nodes, properties, `memory`, `reg`) and `elf::parse` for 10 minutes per target in CI, longer nightly.
5. **Expected:** only `Err` or valid output. 6. **Pass/fail:** zero crashes, hangs (timeout 10 s per input) or arithmetic overflows (build with overflow checks on).
7. **Diagnostics:** the reproducing input file. 8. **Environment:** host. 9. **Safety:** none.
10. **Automation:** short CI job plus nightly. 11. **Dependencies:** none. 12. **Limits:** covers parsing only; a parsed-but-wrong DTB is HW-001.

### 7. EXC-001: user fault matrix and repeated recovery (now)
1. **Objective:** every user-triggerable exception class kills only the offender, is reported accurately, and leaves the kernel unchanged after many repetitions.
2. **Justification:** only three classes are covered; ESR/FAR accuracy matters most on the phone, where a UART line is the only diagnostic.
3. **Preconditions:** the fault handler's report must be capturable by the test (print or counter); **unverified** which fields it records today.
4. **Procedure:** user modes for: instruction abort (jump to unmapped, to a data page), permission fault writing read-only text, undefined instruction, misaligned access, EL0 `brk`, stack overflow below the stack (see MEM-002), FP use. For each: run 200 times; after each, check the survivor process, frame counts, and the reported class and address.
5. **Expected:** class and FAR match; counters stable. 6. **Pass/fail:** all reports match the instruction's known address; zero state drift over 200 repeats.
7. **Diagnostics:** ESR/FAR/ELR per fault. 8. **Environment:** QEMU. 9. **Safety:** user-space; the offender is killed by design.
10. **Automation:** selftest rows. 11. **Dependencies:** none. 12. **Limits:** TCG implements the architectural fault classes; implementation-defined fields on real cores may differ.

### 8. TMR-002: tick jitter and wake latency (now)
1. **Objective:** separate timer programming error, interrupt latency, scheduler latency and host jitter.
2. **Justification:** needed to turn TMR-001 into a verdict (H3, H4, H5); the arithmetic comes from the Arm generic timer (CNTFRQ_EL0, compare value) in the Arm ARM.
3. **Preconditions:** a ring buffer of tick timestamps in the kernel (bench only).
4. **Procedure:** record `CNTVCT_EL0` at tick-interrupt entry for 10,000 ticks, with the deadline the handler had programmed; separately, record `CNTVCT_EL0` at the first user instruction after each wake. Compute entry minus deadline (interrupt latency) and wake minus tick entry (scheduler latency). Repeat idle and with 4 spinners.
5. **Expected:** interval 10 ms (exactly `frequency / HZ` counts); latencies small and load-dependent. 6. **Pass/fail:** mean interval equals the programmed period within 1 count of drift per tick (the code re-arms from the previous deadline); report p50/p99/p99.9/max rather than a fixed limit, and fix limits from this distribution.
7. **Diagnostics:** histograms, `late_ticks`. 8. **Environment:** TCG, HVF, `-icount`. 9. **Safety:** none.
10. **Automation:** same boot as TMR-001. 11. **Dependencies:** none. 12. **Limits:** emulated latencies; the phone's figures need a device run.

### 9. HW-001: boot with relocated and varied device trees (now)
1. **Objective:** find hard-coded platform assumptions before they meet the Pixel.
2. **Justification:** the project rule "no hard-coded board addresses", the known limits of the early tables (UART expected in GiB 0 or the image/DTB GiB; image below 512 GiB), and the GS101 DTB fixture already in the repo.
3. **Preconditions:** `qemu -M virt,dumpdtb=...` and a small DT editing script (`dtc` is **not** confirmed installed here).
4. **Procedure:** boot with edited DTBs: RAM at several bases and sizes, two memory banks, `reserved-memory` nodes, UART and GIC at other addresses, image placed at other offsets; then boot QEMU with the GS101-derived memory layout where QEMU's machine allows it.
5. **Expected:** boots wherever the documented limits allow; a clear refusal outside them. 6. **Pass/fail:** each variant either passes the boot checks or fails with the message naming the violated limit; a silent hang fails.
7. **Diagnostics:** the DTB, boot log. 8. **Environment:** QEMU (limited by what `virt` can emulate). 9. **Safety:** none.
10. **Automation:** matrix in a script. 11. **Dependencies:** a DT editor. 12. **Limits:** QEMU cannot place devices where GS101 does; passing is necessary, not sufficient.

### 10. MEM-003: allocator properties, Miri and bounded model checking (now, host)
1. **Objective:** randomised checks of `mm` (bitmap, heap, paging) against a simple reference model, including alignment, huge sizes, exhaustion and invalid frees.
2. **Justification:** Miri detects undefined behaviour in host-buildable code; Kani proves properties within bounds (applicability to these crates is **unverified until tried**; both run on the host, not on bare metal); the 22 existing tests are hand-written.
3. **Preconditions:** `proptest` dev-dependency.
4. **Procedure:** random alloc/free/reserve sequences with sizes near 0, 1, page size, `usize::MAX`; compare with a model; run the same tests under `cargo miri test`; add Kani harnesses for the arithmetic of `alloc`/`free` ranges.
5. **Expected:** no overlap, no loss, errors for invalid frees. 6. **Pass/fail:** 100,000 cases and a clean Miri run; a Kani proof or a counter-example.
7. **Diagnostics:** shrunk case. 8. **Environment:** host (Miri needs a nightly component). 9. **Safety:** none.
10. **Automation:** nightly job for Miri/Kani; proptest in `cargo test`. 11. **Dependencies:** toolchain components. 12. **Limits:** does not cover the `unsafe` code in `kcore`, which Miri cannot run.

### 11. SCH-002: SMP wake-up and sleep race stress (now)
1. **Objective:** find lost wake-ups, double wake-ups and exit/sleep races across CPUs.
2. **Justification:** `sched-wakeup` runs one two-thread hand-off; the scheduler uses IPIs for cross-CPU wake-ups; races show up only with many threads and varied timing. KCSAN (kernel docs) is the Linux analogue.
3. **Preconditions:** `-smp 4`.
4. **Procedure:** 16 threads on 4 CPUs doing random `park`, `park_timeout`, `unpark`, `sleep_ms` and exit, with a seed printed; a monitor asserts every thread makes progress within a bound and counts final states; repeat for 10 minutes (CI: 20 s).
5. **Expected:** all threads finish; no missed wake-up. 6. **Pass/fail:** zero stalled threads (progress bound from the longest sleep plus 2 ticks); counters balance.
7. **Diagnostics:** seed, per-thread counters. 8. **Environment:** QEMU `-smp 4`; HVF for true parallelism. 9. **Safety:** none.
10. **Automation:** selftest row plus nightly. 11. **Dependencies:** none. 12. **Limits:** TCG parallelism is limited.

### 12. MEM-002: stack overflow behaviour (user now; kernel blocked)
1. **Objective:** a stack overflow faults instead of corrupting memory.
2. **Justification:** kernel stacks are 32 KiB with no guard page found in the source; user stacks have an unmapped guard above them, and the region below the stack depends on the layout.
3. **Preconditions:** user part: none. Kernel part: **blocked**, needs guard pages in the kernel stack allocator.
4. **Procedure:** user: recurse until the stack is exhausted; expect a data abort at an address below `stack_base`. Kernel (after guard pages): run a thread with deep recursion.
5. **Expected:** a fault, offender killed. 6. **Pass/fail:** fault at the expected address class; no other process or kernel data changes (compare a checksum of neighbouring frames).
7. **Diagnostics:** FAR, frame checksums. 8. **Environment:** QEMU. 9. **Safety:** the kernel part can crash the kernel by design: separate boot.
10. **Automation:** selftest. 11. **Dependencies:** guard pages for the kernel part. 12. **Limits:** none notable.

### 13. EXC-002: kernel panic and diagnostic capture (now, destructive)
1. **Objective:** confirm that a kernel fault prints enough to debug from a UART log alone: exception class, ESR, FAR, ELR, registers, CPU number, and stops all CPUs.
2. **Justification:** on the phone, the UART is the only window (PIXEL-FIRST-BOOT section 5); `crashtest` covers one case (`brk`).
3. **Preconditions:** none.
4. **Procedure:** separate boots with a kernel data abort, an instruction abort, a panic on a secondary CPU, a panic with interrupts masked, a panic inside the tick handler; read the console.
5. **Expected:** every case prints the same field set and powers off or halts deterministically.
6. **Pass/fail:** a scripted pattern match on the field names and on the faulting address; no second panic.
7. **Diagnostics:** the whole log. 8. **Environment:** QEMU. 9. **Safety:** destructive by design; one case per boot, never in the shared suite process.
10. **Automation:** `crashtest`-style rows. 11. **Dependencies:** a `crashtest=` variant argument. 12. **Limits:** the real device may lose output at power-off; test with a UART capture there.

### 14. PRF-001: benchmark v2: distributions, tail latency, footprint, instruction counts (now)
1. **Objective:** make the performance numbers statistically defensible and add counts that do not depend on host noise.
2. **Justification:** Mytkowicz et al. (ASPLOS 2009) show innocuous setup differences can change results; the v1 report has medians only; QEMU TCG plugins can count executed guest instructions per operation.
3. **Preconditions:** none.
4. **Procedure:** in-guest histograms (p50/p90/p99/p99.9/max) for syscall, yield with 2/4/16/64 tasks, wake-up latency, allocation and free; at least 10 boots per configuration, spread reported (min, IQR, max); QEMU TCG `insn` plugin to count guest instructions per syscall and per switch; memory footprint (frames and heap in use after boot); per-phase boot times from the timeline.
5. **Expected:** stable distributions; instruction counts explain the time ratios. 6. **Pass/fail (regression gate):** a limit set from the baseline's own spread (for example, a new median outside the baseline's observed range across the 10 boots) rather than a fixed number.
7. **Diagnostics:** raw histograms in the artifacts. 8. **Environment:** TCG on the runner for ratios; HVF locally for a second view. 9. **Safety:** none.
10. **Automation:** extends `bench.yml`. 11. **Dependencies:** plugin path in QEMU packages (unconfirmed on the runner). 12. **Limits:** emulated hardware; see section 6.

### 15. HW-002: caches and memory ordering on real cores (HVF only; device later)
1. **Objective:** exercise weak-memory behaviour and non-coherent DMA/framebuffer handling, which TCG does not model faithfully.
2. **Justification:** the framebuffer is shared with GPU DMA and would need cache maintenance on non-coherent hardware (noted for V8); ordering bugs in `smp-spinlock` or per-CPU code appear only on real weakly-ordered cores. The Arm ARM defines the memory model; message-passing litmus tests are the usual probe.
3. **Preconditions:** Apple Silicon host with `--hvf` (this Mac). 4. **Procedure:** litmus tests (message passing, store buffering, load buffering) with and without barriers on 4 CPUs, millions of iterations; spinlock fairness under contention.
5. **Expected:** with the barriers the kernel uses, forbidden outcomes never occur. 6. **Pass/fail:** zero forbidden outcomes with barriers; the version without barriers is the control and **should** show reordering (if it never does, the test proves nothing).
7. **Diagnostics:** outcome counts. 8. **Environment:** HVF, not CI. 9. **Safety:** none.
10. **Automation:** local script only. 11. **Dependencies:** an HVF run of the kernel at four CPUs (**unverified** that the kernel's SMP bring-up works under HVF). 12. **Limits:** Apple cores differ from Cortex-A55/A76; the Pixel needs its own run.

## 5. Deliverable 3: the first five experiments

Chosen by value divided by effort, all runnable without new kernel features.

| # | Scenario | Why now | Defect it can detect | Implementation with existing infrastructure | Files | Reproduce / confirm fix | Milestone criterion |
|---|---|---|---|---|---|---|---|
| 1 | TMR-001 | Cheapest; resolves the one open benchmark question; will likely find real contract defects | `sleep_ms(0)` and sub-tick sleeps taking 10-20 ms; comment/code mismatch | New user mode in `user/init`; reuse `clock`, `bench` boot argument, `benchcore::emit`; add to `bench-compare.py` as v2 lines | `user/init/src/main.rs`, `kernel/src/bench.rs`, `crates/benchcore`, `tools/bench-compare.py` | Failure: the pass rule above is violated for `ms` = 0 or 1. Fix confirmed when the new distribution meets the revised contract and `sched-sleep` still passes | K5 acceptance gains "sleep within the stated bound for sub-tick and zero values" |
| 2 | SYS-001 | A crash here is a kernel-level bug reachable from user space | Unchecked address arithmetic, register clobber, a state leak after refusal | New `user/init` mode with the sweep; counters via existing frame/heap statistics | `user/init`, `kernel/src/process.rs`, `crates/kcore/src/user.rs`, `kernel/src/selftest.rs` | Failure: panic or mismatch printed with the (number, args). Fix: sweep clean, counters equal | K6 acceptance gains the sweep |
| 3 | SCH-003 | Host-only, no kernel build; tests the policy under random schedules | Queue corruption, lost sleeper, wrong `wake_pending` | `proptest` in `crates/sched` plus an invariant function | `crates/sched/src/lib.rs`, `crates/sched/Cargo.toml` | Failure: proptest prints a shrunk sequence and seed. Fix: case passes 100,000 times | K5 acceptance gains the invariant list |
| 4 | FUZ-001 | The DTB is external input on the phone; cheap to run | Panic, hang or overflow in `fdt` or `elf` | `cargo-fuzz` targets over existing crates and fixtures | `crates/fdt`, `crates/elf`, new `fuzz/` | Failure: crash file from libFuzzer re-run with `cargo fuzz run`. Fix: the file becomes a regression test | K3 (device graph) acceptance gains "parsers fuzzed 10 min clean" |
| 5 | SCH-001 | Preemption register integrity is a classic latent bug | Missing save/restore in the interrupt path | Extend `FP_STATE`-style mode with a no-syscall spin; reuse `process::spawn` and the switch counters | `user/init`, `kernel/src/selftest.rs`, `crates/kcore/src/thread.rs` | Failure: the mismatching register name. Fix: zero mismatches over 100+ preemptions | K9 acceptance gains the asynchronous case |

## 6. Deliverable 4: plan for the sleep result and benchmark reliability

Principles: the v1 benchmark (`sleep_10ms`, five back-to-back sleeps) and all recorded numbers stay
as they are, labelled **v1**. New measurements use new names and a version tag, never overwrite v1.

1. **Freeze the baseline.** Keep the logs of run 51910863823 (5 boots per system) as the v1 record, with run id, commit and kernel version.
2. **Add `bench v2` lines** (`sleep_phase_*`, `tick_interval`, `wake_latency`, histograms) printed under a new prefix (`BENCH2`) so `bench-compare.py` v1 parsing is unchanged; the comparison tool gains spread columns.
3. **Run TMR-001 and TMR-002** under TCG (runner), HVF (this Mac) and `-icount`, 10 boots each.
4. **Decide by the table in section 2:** if (b) is uniform over (10k, 10k+10] and (a) is constant, H1+H2 are confirmed; if the tick interval or wake latency are off, H3/H4; if the spread differs across accelerators while the centre does not, H5.
5. **Validate the other six rows** the same way: record the instruction count per operation (TCG plugin) so the ratio of 0.09 can be explained by counts; run the Linux side with threads pinned and `sched_yield` repeated to check the 0.28; state the process-versus-thread asymmetry in the report.
6. **Report with spread**, the environment (accelerator, runner type, QEMU version, kernel versions, compiler flags) and a statement of what each ratio does and does not show. No claim of general speed.
7. **Re-baseline only deliberately:** a new version number, a note on what changed, and v1 kept for comparison.

## 7. Evidence base and how it applies

"Checked" means the link resolves or Crossref returns the cited title; the papers were **not** re-read
for this plan, so their content is described only at the level of their titles.

| Source | Checked | How it applies |
|---|---|---|
| Arm Architecture Reference Manual (DDI 0487), https://developer.arm.com/documentation/ddi0487/latest | link resolves | Generic timer (CNTFRQ_EL0, compare value), exception syndrome registers, memory model for TMR-002, EXC-001, HW-002 |
| Linux kselftest, https://docs.kernel.org/dev-tools/kselftest.html | resolves | Model for user-space test programs with pass/fail output (SYS-001, SCH-001) |
| Linux KUnit, https://docs.kernel.org/dev-tools/kunit/index.html | resolves | Model for in-kernel unit tests (selftest rows) |
| Linux high-resolution timers, https://docs.kernel.org/timers/hrtimers.html and timekeeping, https://docs.kernel.org/timers/timekeeping.html | resolve | Why Linux sleeps are not tick-granular (section 2) |
| nanosleep(2), https://man7.org/linux/man-pages/man2/nanosleep.2.html; prctl(2) timer slack, https://man7.org/linux/man-pages/man2/prctl.2.html (`PR_SET_TIMERSLACK` present) | resolve | The Linux sleep contract and its slack |
| EEVDF scheduler, https://docs.kernel.org/scheduler/sched-eevdf.html | resolves | Linux 6.18's policy behind the yield comparison |
| KCSAN, https://docs.kernel.org/dev-tools/kcsan.html | resolves | Analogue for data-race detection (SCH-002) |
| QEMU TCG plugins, https://www.qemu.org/docs/master/devel/tcg-plugins.html (mentions instruction plugins); deterministic execution, https://www.qemu.org/docs/master/system/replay.html (mentions `icount`) | resolve | Instruction counting and deterministic time for PRF-001, TMR-002 |
| syzkaller, https://github.com/google/syzkaller | resolves | The standard syscall-fuzzing approach behind SYS-001 |
| Kani https://github.com/model-checking/kani; Miri https://github.com/rust-lang/miri; loom https://github.com/tokio-rs/loom; cargo-fuzz https://github.com/rust-fuzz/cargo-fuzz; proptest https://github.com/proptest-rs/proptest | resolve | Tools for SCH-003, MEM-003, FUZ-001; applicability to this code base is a proposal, to be tried |
| Klein et al., "seL4: Formal Verification of an OS Kernel", SOSP 2009, doi 10.1145/1629575.1629596 | Crossref title and year | Evidence that kernel functional correctness can be proven; context for what tests alone cannot show |
| Nelson et al., "Hyperkernel: Push-Button Verification of an OS Kernel", SOSP 2017, doi 10.1145/3132747.3132748 | Crossref | Verification of a small kernel's system-call interface by design for automation (relevant to SYS-001's state-integrity framing) |
| Boos et al., "Theseus: an Experiment in Operating System Structure and State Management", OSDI 2020, https://www.usenix.org/conference/osdi20/presentation/boos | page title | A Rust OS; context for state-leak and cleanup testing (MEM-001) |
| Mytkowicz et al., "Producing wrong data without doing anything obviously wrong!", ASPLOS 2009, doi 10.1145/1508244.1508275 | Crossref | Measurement bias; supports the spread, repeat and environment rules of section 6 |
| In-repo: Track 2 notes in `docs/research/reports/` and `docs/research/notes/`, `docs/guides/pixel-first-boot.md` | read | GS101 boot procedure and its unverified items (section 8) |

Published evidence is limited to what the table says. Everything else in this plan (the model in
section 2, thresholds, scenario designs) is the author's proposal, to be confirmed by running it.

## 8. Deliverable 5: gate before the first run on the Pixel 6 Pro

The first device attempt aims only at steps 1-4 of `../guides/pixel-first-boot.md` (banner on the UART). It
may start only when all of the following hold.

| # | Requirement | Evidence required |
|---|---|---|
| G1 | Image validity | `scripts/pixel-bootimg.sh` run on the commit to be tried; magic, header v4, 64 MiB limit, kernel and DTB round-trip identical; the sha256 of `boot.img` and `vendor_boot.img` recorded |
| G2 | QEMU suite | `scripts/test-qemu.sh` 24/24 on that commit, plus TMR-001, SYS-001, SCH-001, SCH-003, FUZ-001, EXC-001 and HW-001 passing, and 10 consecutive clean boots in each of EL1 and EL2 with both A55 and A76 models |
| G3 | Device-tree handling | The GS101 fixture DTB parses without panic and reaches the memory-map and UART-discovery steps under HW-001; the known limits (UART in GiB 0 or the image/DTB GiB; image below 512 GiB) are checked against that DTB and recorded as pass or fail |
| G4 | Diagnostics | EXC-002 passes; the first output is a banner printed before any device probe so a silent hang is distinguishable from a crash; the UART path (Samsung UART driver, host-tested only so far) is flagged **unverified on hardware** |
| G5 | Recovery rehearsed without risk | Before unlocking: backup done; `fastboot devices` sees the phone; the stock bootloader text is read on the UART adapter; the recovery key sequence (Power + Volume Down about 60 s) practised on the stock system |
| G6 | Evidence labelling | Every result stored as "emulated" or "device" with date, commit, image sha256, bootloader version, adapter, and outcome (pass, fail, not run). No QEMU result is used as device evidence |
| G7 | Stop rule | A silent first boot is debugged with `../guides/pixel-first-boot.md` section 5 for one session, with each attempt recorded; no flashing, no relock until stock boots normally |

**What QEMU can and cannot validate.** QEMU can validate instruction semantics, the exception
model, MMU permission and ASID logic as modelled, GICv3 distributor logic as modelled, PSCI,
generic-timer arithmetic, and parsers. It cannot validate caches and coherency (TCG), real memory
ordering (HVF gives partial evidence on Apple cores, not on GS101), the Samsung UART and the
GS101 interrupt wiring, SysMMU/S2MPU, firmware handoff exception level, the real `CNTFRQ_EL0`, or
any real timing. Passing in QEMU therefore never establishes GS101 integration.

## 9. Repository evidence still needed

| Open question | Where to look / what to run |
|---|---|
| Whether `copy_from_user` rejects a wrapping `buf + done` | `crates/kcore/src/user.rs`; SYS-001 settles it |
| Which fields the user-fault handler records or prints (EXC-001 precondition) | `kernel/src/process.rs::user_fault` |
| Whether SMP bring-up works under HVF (HW-002) | run `scripts/qemu.sh --hvf --smp 4` |
| Whether `dtc` and the QEMU TCG plugin library exist on the runner and here (HW-001, PRF-001) | check the runner image and `qemu-system-aarch64 -plugin` |
| Whether Kani and Miri can analyse `mm` and `sched` unchanged | try on one crate |
| Why the Linux yield costs 3.5x ours (instruction count versus policy) | PRF-001 instruction counts |
