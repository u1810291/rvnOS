# Benchmarks: this kernel against Linux

Status (2026-12-28): run end to end on the development Mac against the Linux 6.18.71 kernel that the
GitHub workflow built (Release `bench-linux-6.18.71`), 10 boots per system, on the Mac's own cores
(HVF) and under emulation (TCG). The current results are in the last section, "Corrected comparison".
They are proxies, not phone measurements.

## What is compared

Both systems run the same scenarios in a QEMU `virt` machine with the same CPU model
(`cortex-a76`), one CPU and the same memory. The compute scenarios call the same Rust
functions (`crates/benchcore`), compiled with the same compiler settings (opt-level `s`, LTO);
the operating-system scenarios call each system's own interface.

| Scenario | What it measures | This kernel | Linux |
|---|---|---|---|
| `syscall_null` | entering and leaving the kernel | `getpid` via `svc` | `getpid` via std/musl |
| `yield_switch` | switches between two processes | two processes calling `yield` | two processes calling `sched_yield` |
| `yield_thread` | switches between two threads of a process, which keep the address space | two threads calling `yield` | two threads calling `sched_yield` |
| `compute_int` | integer ALU | 10M xorshift rounds | same code |
| `compute_fp` | floating point | 300 products of 32x32 f64 matrices | same code |
| `compute_mem` | memory in strides | 200 sieves below 30000 | same code |
| `sleep_10ms` | timer and wake-up | `sleep_ms(10)` x5 | `nanosleep` 10 ms x5 |
| `syscall_clock` | a time read that really enters the kernel | the `clock` system call | a raw `clock_gettime` system call (not the vDSO) |
| `proc_spawn_exit` | start a process from an ELF image and wait | the kernel starts a trivial process | `/init` re-executes itself and waits |
| `proc_fault_reap` | a process faults and is reaped | `FAULT_UNMAPPED` (load from an unmapped address) | child stores to address 0 (SIGSEGV) |
| `isolation` | a survivor keeps computing while others die | survivor hashes 20M rounds beside 20 faulters | same, with a child process |
| `blk_read_4k`, `blk_read_1m` | virtio-blk reads | `block::read` in the kernel | `O_DIRECT` `pread` on `/dev/vda` |
| `blk_write_4k`, `blk_flush` | virtio-blk writes and flush | `block::write`, `block::flush` | `O_DIRECT` `pwrite`, `fsync` |
| boot | start-up cost | kernel entry to first user program | `[ t ] Run /init` timestamp |

Each checked scenario carries a checksum (the compute results, the bytes read or written, the
number of faults seen, the survivor's hash). `tools/bench-compare.py` fails if the two systems
print different checksums for a scenario, because then they did different work.

## Running it

- **Here, this kernel only:** `scripts/bench-qemu.sh --runs 3` (the default is 10)
- **Here, against a Linux kernel you provide:**
  `scripts/bench-qemu.sh --runs 3 --linux-image PATH_TO_ARM64_IMAGE`
  (`--hvf` runs the guests on the Mac's own cores). Output: `target/bench/`.
- **On GitHub:** Actions, "Benchmark vs Linux", "Run workflow". It is manual only and never runs
  on push or pull request. The result appears in the run's summary page.

## The Linux kernel: built once, then reused

The workflow builds the Linux kernel only if no stored build exists for the chosen version.
The build (arm64 `defconfig` from the kernel.org tarball, checked against kernel.org's published
sha256 and, for the default version, a checksum pinned in the workflow) is stored as the GitHub
Release `bench-linux-<version>` with its `config` and `SHA256SUMS`. Later runs download and
verify it. To refresh: change `linux_version`, or tick `rebuild_linux`.

- A binary is deliberately **not committed**: it would stay in the history of a public repository
  forever, and Release assets can be replaced or deleted.
- The default is `6.18.71`, the newest long-term release on kernel.org when this was written
  (a mainline long-term kernel, not an Android one).
- Linux is GPL-2.0-only. The Release notes point to the exact source tarball and attach the
  configuration. Publishing it is a redistribution; keep that in mind with the open kernel
  licence decision (R9).

### Android kernels: not covered yet

"The kernel Android devices run" is not what the workflow builds. The Pixel 6 Pro kernel is
Google's Android common kernel plus Tensor GS101 drivers. It cannot boot on QEMU `virt`, and
the repository's own device research does not give a verified branch to build. Two routes, both
unverified and not implemented:
1. Build an Android common-kernel branch with the same `defconfig` recipe (compares against what
   Android is derived from, still in QEMU).
2. Extract the stock kernel from a factory image with `unpack_bootimg` and boot both systems on
   the phone (needs the first-boot work in `../guides/pixel-first-boot.md`).

## What the numbers mean

- **Only the ratio matters**, and only for these scenarios. QEMU TCG on a shared runner has noisy
  absolute times and says nothing about the Pixel; the timer is the emulated virtual counter.
- Linux does much more per operation (security checks, accounting, tracing hooks, SMP locking,
  many drivers). A smaller kernel winning a micro-benchmark is expected and is not a claim that
  it is a better kernel.
- Boot: this kernel's time starts at its first instruction; Linux's timestamp starts when its
  clock starts, and Linux initialises far more before `/init`. Indicative only.
- The yield scenarios' two tasks finish a few yields apart; the tail is about 1 in 20000. A yield
  returns when the other task has yielded back, so one takes two switches, on both systems. The Linux
  program also prints how often it really switched, as `sched_yield` does not promise it.
- Both systems compute for about 30 ms before each yield scenario. After the sleep scenario the
  host's core is idle, and on HVF the same kernel's switches then took 457 ns instead of 345.
- On HVF, and under TCG, an idle guest's 10 ms sleep takes about 12 ms on both systems: the host
  wakes it late. Before 2026-12-28 this kernel showed 10.0 to 10.5 ms, as its benchmark thread woke
  every millisecond and kept the host awake.
- The compute scenarios mostly measure the TCG translation of the same instructions, so expect a
  ratio near 1.0. A ratio far from 1.0 there points at a measurement problem, not at the kernel.
- Real performance claims need the same scenarios on the phone (stock kernel against this
  kernel, same cores and clock). That is not possible until the kernel boots there.

## Comparing two versions of this kernel

`scripts/bench-versions.sh [--runs N] [--hvf] [--smp N] BASE NEW` answers "did this change make it slower?". It
builds both git revisions (committed code only) in a temporary worktree, boots them alternately on the
same machine as above, and writes `target/bench-versions/report.md`. `--smp N` sets the number of CPUs (default 1).
`scripts/make-bench-root.sh` makes the root disk for the path scenarios, the same one for both versions.

These scenarios run on this kernel only and are shown only here:

| Scenario | What it measures |
|---|---|
| `blk_rebind` | removing the virtio-blk driver and binding it again, 32 times |
| `display_small` | filling and showing 8x8 pixels: the cost of a flush |
| `display_full` | filling and showing the whole screen (1280x800 in QEMU): mostly pixels |
| `yield_crowded` | `yield_switch` beside 200 sleeping threads: what a switch costs because other threads exist |
| `signal_self` | a process signals itself: `kill`, an empty handler and its return, 20,000 times |
| `signal_running` | from before `kill` to the handler of a child that computes on another CPU, 2,000 times; ends with one reading of the clock, a system call. Needs two CPUs, so with one (the default of `bench-versions.sh`) `bench` says it is skipped |
| `signal_asleep` | the same for a child that sleeps in `futex_wait` |
| `open_nested` | a process opens and closes `/a/b/c/d/leaf` on the ext2 root disk, 500 times |
| `spawn_path` | the kernel starts `/bin/exit0` from that disk and waits for it, 1,000 times |
| `scale_compute_K` | the same work on K CPUs at once, K = 1, 2, 4 and all if there are more; here 100 hash rounds, no system call: the control |
| `scale_getpid_K` | the same with the null system call |
| `scale_yield_K` | the same with two processes on each CPU that yield to each other; one operation is one yield |
| `scale_futex_K` | the same with two threads on each CPU that take turns through a futex; one operation is one turn: a wake and a sleep |

The `scale` scenarios run last. Each CPU has a process (or pair) of its own, and they share nothing. All start at the same
counter value and count what they finish in 300 ms. `iters` is the sum over all CPUs, so the value in the table is the time per
operation of all CPUs together: with K CPUs that do not disturb each other it is 1/K of that with one. There is no clock without a
system call, so each process reads it once in 1,000 operations; operations after the last reading in time are not counted (at most
1,000 per process). A further line gives the count of each CPU. With one CPU only K = 1 runs, and `bench` says so.

The last column: "clear" means that no samples overlap, "likely" that the middle halves do not, "within
noise" that they do. With many rows, a "likely" can appear by chance. Before believing a small change,
compare a version with itself, or with a commit that does not touch the code in question.

Key presses are not measured: the time would include QEMU delivering the key.

### D2.7 (removable virtio drivers), 2026-12-27

`main` at `b965e68` against `feat/d2-virtio-driver` at `3ea91de`, 20 boots each, on the development Mac
(M1, in normal use). The control compares `3ea91de` with the same drivers plus the new scenarios.

| Scenario | Unit | HVF before | HVF after | Change | Control | TCG change | TCG control |
|---|---|---:|---:|---:|---:|---:|---:|
| virtio-blk read, 4 KiB | us | 167.5 | 167.1 | -0.2% | -0.2% | +0.8% | -0.9% |
| virtio-blk read, 1 MiB | us | 1,167.0 | 1,156.0 | -0.9% | -0.6% | -5.5% (likely) | -2.0% |
| virtio-blk write, 4 KiB | us | 59.2 | 60.0 | +1.4% | +2.2% | +0.2% | -0.0% |
| virtio-blk flush | us | 374.3 | 373.5 | -0.2% | +1.1% | +3.8% | +0.1% |
| context switch | ns | 462.6 | 464.0 | +0.3% | -1.9% | -1.4% | -1.2% |
| null system call | ns | 91.8 | 92.1 | +0.4% (likely) | -0.1% | -7.3% | -6.2% |
| boot to first user program | ms | 25.0 | 25.0 | +0.2% | -1.1% | +4.0% (likely) | -0.8% |

- **No slowdown was found in disk requests.** Their changes are within the noise or are improvements.
- **Boot under TCG is about 3 ms slower** (84.7 to 88.0 ms). On the Mac's own cores it is unchanged.
  The cause is not measured.
- The other rows (compute, sleep, clock, process start and fault) are within the noise on both.

First values of the new scenarios (medians, HVF / TCG): `blk_rebind` 1,345 / 2,213 us, `display_small`
65 / 83 us, `display_full` 537 / 2,285 us. There is no earlier version to compare them with.

### F3 (context switch), 2026-12-28

`3ea91de` (before processes and threads were added) with the warm-up of the current benchmark, the state
before the fix, and after it. Medians in ns per yield, 12 boots each (HVF) and 5 each (TCG), in turn.

| Scenario | HVF: `3ea91de` | HVF before | HVF after | Change | TCG: `3ea91de` | TCG before | TCG after |
|---|---:|---:|---:|---:|---:|---:|---:|
| yield between two processes | 283 | 332 | 292 | -12% | 20,320 | 21,551 | 20,420 |
| yield between two threads | - | 284 | 254 | -11% | - | 6,174 | 4,615 |
| the first, beside 200 sleeping threads | - | 550 | 321 | -42% | - | 26,229 | 21,591 |

The null system call and the compute rows did not move. What is left of the slowdown (9 ns, 3%) is about the size
of what unchanged scenarios differ by between builds.

### F4 (searching for free memory), 2026-12-28

The allocator of `crates/mm/src/bitmap.rs` before and after, built for the Mac (M1) and called through its public
functions: 262,144 units, the size of the 4 MiB heap. Medians of 31 runs (first five rows) and 15 (the others, which
start from the beginning of the bitmap). Not measured on a phone core.

| Case | Before | After |
|---|---:|---:|
| allocate and free 1 unit | 9.2 ns | 10.4 ns |
| 4 units | 12.4 ns | 11.1 ns |
| 16 units, aligned to 4 | 24.6 ns | 10.1 ns |
| 256 units | 295 ns | 26.7 ns |
| 4,096 units | 4,675 ns | 578 ns |
| only the last unit is free, 1 wanted | 1,520 us | 3.3 us |
| every 2nd unit used, 2 wanted (refused) | 738 us | 11.7 us |
| every 9th used, 16 wanted (refused) | 172 us | 33.1 us |
| every 60th used, 64 wanted (refused) | 29.7 us | 49.8 us |
| every 2nd used, 256 wanted (refused) | 738 us | 12.6 us |

With 3,145,728 units (12 GiB of 4 KiB frames) the searches take 12 times as long: at most 598 us in these cases, where it was
17.8 ms. One case is slower: long free runs that are all just too short for the request.

In the kernel (HVF, 5 boots each, in turn) the system call, yield and compute rows did not move. Starting a process went
from 112.0 to 106.9 us, but the ranges of the two overlap.

### F5 (copies to and from programs), 2026-12-28

`copy_from_user` and `copy_to_user` before and after, timed inside the kernel by a temporary patch of the self-test: HVF, 5
boots each in turn, medians in ns per call. Both addresses are multiples of 8.

| Bytes | From user: before | After | To user: before | After |
|---:|---:|---:|---:|---:|
| 4 | 5.9 | 5.6 | 5.1 | 5.6 |
| 16 | 11.2 | 4.7 | 11.2 | 3.1 |
| 64 | 35.8 | 7.2 | 35.8 | 7.2 |
| 256 | 150 | 19.4 | 150 | 19.4 |
| 4,096 | 2,115 | 300 | 2,114 | 300 |

The same loops as a program on the Mac: unaligned addresses cost the same at 4 KiB, and copies of 1 to 7 bytes take about
0.5 ns longer than before. The effect on whole programs was not measured.

### Reading 1 MiB, 2026-12-28

**Cause.** A request cost about the same whatever its size, and this kernel sent 16 of 64 KiB one after another where Linux
sends one. Time for 1 MiB by the size of a request, HVF, one CPU, 3 boots of each system in turn, medians of 9 (temporary code
in both; `O_DIRECT` and `mitigations=off` on Linux; the number of requests is from its `/sys/block/vda/stat`):

| Request | Ours | of it waiting | copying | Linux | requests on Linux |
|---:|---:|---:|---:|---:|---:|
| 64 KiB | 921 us | 793 | 70 | 3,432 us | 16 |
| 128 KiB | 539 us | 438 | 69 | 1,738 us | 8 |
| 256 KiB | 336 us | 252 | 68 | 922 us | 4 |
| 512 KiB | 244 us | 167 | 69 | 513 us | 2 |
| 1 MiB | 198 us | 125 | 68 | 301 us | 1 |

Waiting for the interrupt by spinning instead of sleeping was not faster. This table reads data that the host has read
before; the benchmark `blk_read_1m` reads it for the first time, so its numbers are higher.

**Change.** A request, a read of the file system and one `read` call now carry up to 256 KiB instead of 64. The buffer of
each disk grows by 192 KiB; 1 MiB would have cost 960 KiB for less further gain. HVF, one CPU, before and after in turn:

| What | Boots | Before | After |
|---|---:|---:|---:|
| `blk_read_1m` | 12 | 1,132 us | 576 us |
| `blk_read_4k` | 12 | 165.5 us | 166.7 us |
| `blk_write_4k` | 12 | 59.1 us | 61.6 us |
| a program reads 6.2 MiB, asking for 256 KiB at a time | 5 | 9.7 ms | 6.1 ms |
| the same, 64 KiB at a time | 5 | 9.9 ms | 9.8 ms |
| the same, 4 KiB at a time | 5 | 94.3 ms | 93.8 ms |

Linux took 481 to 536 us for `blk_read_1m` in the 3 boots above, against 509 to 584 us here now: about equal. They were
not run in turn with the final version. The 4 KiB write is about 4% slower; the cause is not known. Nothing was measured on a
phone.

### P3.5 (signals), 2026-12-29

Every return to EL0 now asks one question more. Before is `4b6e987`, the last commit without signals. Built and booted as
`bench-versions.sh` does, in turn, 6 boots each, HVF, one CPU. Medians, and the range of the boots:

| Scenario | Unit | Before | After |
|---|---|---:|---:|
| null system call | ns | 92.4 (92.3-92.9) | 91.9 (91.5-92.8) |
| yield between two processes | ns | 474.7 (473.8-478.1) | 469.1 (466.1-471.0) |
| yield between two threads of a process | ns | 404.7 (403.9-407.2) | 414.7 (413.6-416.4) |
| yield beside 200 sleeping threads | ns | 532.7 (531.3-534.5) | 549.0 (546.8-550.3) |
| start a trivial process and wait for it | us | 100.0 (98.7-100.8) | 103.0 (101.1-104.2) |

The system call did not get slower. A yield between two processes takes 1% less, one between two threads 2.5% more, and one
beside 200 sleeping threads 3% more; these ranges do not overlap. The cause was not looked for: a different layout of the code can do
as much. The start of a process takes 3% more, with ranges that just do not overlap.

The new scenarios, 6 boots, HVF, with four CPUs but for the first (four CPUs: 966.6 ns):

| Scenario | Median | Range |
|---|---:|---:|
| `signal_self` | 961.2 ns | 959.7-963.7 |
| `signal_running` | 14.0 us | 13.9-14.7 |
| `signal_asleep` | 21.6 us | 21.4-22.1 |

Most of the last two is probably the interrupt from one virtual CPU to another, which goes through the host; that was not measured
apart. They say nothing about a phone.

### Woken threads go first, 2026-12-29

A thread that was woken runs before the busy ones of its priority, for at most about half of the ticks. Before is `6bb67aa` with
the new test rows. HVF. The first four lines: median and range of 5 boots each in turn, of images that ran only these
rows of `fstest`, the stream three times in each boot. The others: median and middle half of 6 boots each, one CPU
(`scripts/bench-versions.sh --runs 6 --hvf 6bb67aa a2939cf`).

| What | Before | After |
|---|---:|---:|
| start `/bin/chain` from disk and 5 execs of it beside 8 busy threads, one CPU | 23,519 ms (all five) | 169 ms (169-170) |
| the same, four CPUs, all on one of them | 19,360 ms (all five) | 172 ms (all five) |
| 100 MB through a pipe, one CPU | 639 ms (636-647) | 638 ms (634-644) |
| 100 MB through a pipe, four CPUs | 513 ms (511-640) | 512 ms (511-642) |
| null system call | 91.4 ns (91.4-91.5) | 91.6 ns (91.5-91.6) |
| yield between two processes | 467.9 ns (454.4-479.6) | 475.2 ns (462.5-488.2) |
| yield between two threads of a process | 414.0 ns (400.7-426.7) | 422.4 ns (408.8-434.0) |
| yield beside 200 sleeping threads | 533.1 ns (520.1-544.9) | 551.8 ns (538.7-563.1) |
| start a trivial process and wait for it | 109.4 us (107.7-110.2) | 110.7 us (109.7-111.3) |

Equal times come from waiting for whole ticks. A yield takes 2 to 4% more, the start of a process about 1%. Nothing was measured on a phone.

### The same work on several CPUs, 2026-12-29

Finding F8 of the audit: what do the global locks cost when several CPUs make system calls? HVF, 5 boots each with 4 and with 8
CPUs. Million operations per second of all CPUs together, median and range. The lines for 1, 2 and 4 CPUs are from the boots with
4 CPUs; those with 8 gave the same within 4%. "Factor" is the rate over that of one CPU.

| Scenario | 1 CPU | 2 CPUs | 4 CPUs | 8 CPUs | Factor with 4 | Factor with 8 |
|---|---:|---:|---:|---:|---:|---:|
| `scale_compute` | 2.82 (2.82-2.82) | 5.63 (5.63-5.64) | 11.27 (10.67-11.29) | 19.83 (19.80-20.27) | 4.00 | 7.03 |
| `scale_getpid` | 11.05 (10.99-11.06) | 3.79 (3.68-4.22) | 2.44 (2.39-2.44) | 1.14 (1.00-1.21) | 0.22 | 0.10 |
| `scale_yield` | 4.03 (4.02-4.03) | 3.36 (3.30-3.40) | 2.25 (2.24-2.29) | 0.64 (0.59-0.64) | 0.56 | 0.16 |
| `scale_futex` | 2.20 (2.19-2.20) | 0.90 (0.87-0.90) | 0.56 (0.56-0.57) | 0.17 (0.12-0.18) | 0.25 | 0.08 |

The control grows with the CPUs, so the host is not the cause up to 4. With 8, every CPU of the host is in use, also by other
programs, and a virtual CPU can lose its core while it holds a lock.

More CPUs do less work together than one. Little of that is waiting for a lock that is held: with 4 CPUs, counted in the path that
waits, 2 to 5% of the CPU time for `getpid`, 23 to 25% for the yield, about 15% for the futex. Most of the rest is not seen by that
count. Where the locks lie in memory matters: with every `IrqCell` on a cache line of its own (128 bytes) and nothing else changed,
`getpid` on 4 CPUs reached 4.37 million (3 boots). So a change that only moves data can change these numbers by a factor of two;
compare versions with that in mind. Nothing was measured on a phone.

#### After: no shared lock in a null system call

Changed (`threads-pipes-signals.md`, "Without a lock when there is nothing to do"): a thread keeps its place in the process
table and a flag that says whether to ask that table; every `IrqCell` and frequently written per-CPU value has cache lines
of its own; waking a futex waiter takes the scheduler's lock once less. Base 3243610 and the change were booted in turn on
the same day, HVF, 5 boots each with 4 CPUs (lines for 1, 2 and 4) and 3 with 8 CPUs (lines for 8). Million operations per
second of all CPUs together, median and range; "factor" is the rate over that of one CPU in the same boots.

| Scenario | CPUs | Before | After | Factor before | Factor after |
|---|---:|---:|---:|---:|---:|
| `scale_compute` | 1 | 4.54 (4.49-4.56) | 4.57 (4.53-4.58) | | |
| | 2 | 8.89 (8.89-8.91) | 8.91 (8.89-8.93) | 1.96 | 1.95 |
| | 4 | 17.10 (16.89-17.14) | 17.13 (16.97-17.24) | 3.76 | 3.75 |
| | 8 | 25.95 (25.63-26.09) | 25.79 (25.62-25.83) | 5.65 | 5.66 |
| `scale_getpid` | 1 | 17.75 (17.75-17.78) | 21.91 (21.81-21.93) | | |
| | 2 | 6.10 (5.95-6.36) | 43.37 (42.97-43.56) | 0.34 | 1.98 |
| | 4 | 3.64 (3.59-3.64) | 83.53 (83.20-83.82) | 0.21 | 3.81 |
| | 8 | 1.44 (1.42-1.46) | 121.31 (119.80-122.18) | 0.08 | 5.54 |
| `scale_yield` | 1 | 6.47 (6.41-6.49) | 6.77 (6.75-6.77) | | |
| | 2 | 5.35 (5.25-5.40) | 10.71 (10.61-10.84) | 0.83 | 1.58 |
| | 4 | 3.39 (3.34-3.41) | 7.10 (6.99-7.17) | 0.52 | 1.05 |
| | 8 | 0.99 (0.95-1.06) | 2.19 (1.82-2.21) | 0.16 | 0.33 |
| `scale_futex` | 1 | 3.53 (3.53-3.54) | 4.01 (3.98-4.02) | | |
| | 2 | 1.41 (1.40-1.43) | 3.36 (3.34-3.42) | 0.40 | 0.84 |
| | 4 | 0.84 (0.81-0.86) | 2.23 (2.21-2.23) | 0.24 | 0.56 |
| | 8 | 0.28 (0.04-0.32) | 1.28 (0.50-1.42) | 0.08 | 0.33 |

The null system call now grows with the CPUs as the control does. Yield and futex still take the scheduler's lock and, for
the futex, that of the process table. Share of the CPU time spent waiting for them after the change, counted in the path
that waits (3 boots, a temporary build): yield, scheduler 40% with 4 CPUs and 75% with 8; futex, process table 5% and 22%,
scheduler 1% and 11%. In `getpid` no wait was counted.

The rates of the base are higher than in the table above, also in the control: 1.5 to 1.6 times with 1 to 4 CPUs, 1.3 to 1.6
times with 8. That table came with this very commit. The cause was not looked for; the clock of the host's cores is one
possibility. So compare only within one table.

With one CPU (`--smp 1`, 20 boots each in turn, median and middle half, `tools/bench-compare.py`):

| Scenario | Before | After | Verdict |
|---|---:|---:|---|
| null system call | 56.9 ns (56.5-57.5) | 46.6 ns (46.1-46.9) | -18%, clear |
| clock read by system call | 65.3 ns (64.2-65.4) | 56.1 ns (55.3-56.3) | -14%, clear |
| turn of two threads through a futex | 282.0 ns (281.2-282.5) | 248.4 ns (247.3-248.8) | -12%, clear |
| signal to oneself, empty handler and return | 591.1 ns (587.2-593.7) | 579.2 ns (576.7-583.3) | -2%, likely |
| yield between two processes | 320.4 ns (305.8-330.5) | 305.7 ns (291.5-314.0) | within noise |
| yield between two threads | 262.6 ns (250.2-266.8) | 249.8 ns (237.2-253.5) | within noise |
| start a trivial process and wait for it | 69.6 us (68.1-71.7) | 69.7 us (66.7-71.4) | within noise |

It costs memory: a `Thread` with its reference counts takes 640 bytes instead of 208, the image in memory 20 KiB more. There
is no scenario for pipes. Nothing was measured on a phone.

### P4 (users and permissions), 2026-12-30

957fab4 (P4's benchmarks only) against cf1b851, `--hvf`, 40 boots each, medians, on a Mac restarted just before. In brackets the
base against itself, also 40 boots each. With 20 boots `proc_spawn_exit` differed by 2 to 3% from itself, hence 40.

| Measurement | One CPU | Four CPUs | Limit |
|---|---|---|---|
| `syscall_null` | -0.4% (+0.4%) | -0.4% (+0.1%) | +5% |
| `open_nested` | +0.1% (-0.0%) | -0.1% (-0.1%) | +5% |
| `spawn_path` | +0.9% (+0.0%) | +0.5% (+0.1%) | +5% |
| `proc_spawn_exit` | -0.7% (+0.4%) | +1.9% (-0.8%) | +5% |
| `scale_getpid`, one CPU over four | | 45.4 / 11.9 ns = 3.8 | at least 3.0 |

`open_nested` makes no disk request more: `a_path_walk_reads_each_group_descriptor_once` counts them, 11 and then 9 as before P4.

**Slower, without a limit: the futex turn.** `scale_futex` with two CPUs at once went from 277 to 338 ns (+22%, clear); with
one CPU from 248 to 256 ns (+3%), with four no change. The yield of two processes with two CPUs at once is 4% slower. The base
against itself differed by 0.4% at most in these. By commit (6 boots each, two CPUs): step 2 (IDs in the table) +6%, step 3 (file
permissions) +19%, every later one 18 to 22%. Step 3 changes nothing in the futex, the scheduler or the process table, and the
locks of both lie in cache lines of their own before and after. So where the code lies in memory is the likely cause. That is
not proven.

## Sleep sweep (TMR-001)

Why: the v1 benchmark `sleep_10ms` reported 19.7 ms for a 10 ms sleep (ratio 1.87 against
Linux). The v1 numbers stay as recorded; this adds a separate measurement
(`docs/testing/test-plan.md`, section 2 and scenario TMR-001).

Run: `scripts/bench-sleep.sh [--samples N] [--icount] [--hvf]`. The kernel prints every sample
(`BENCH2 sleep_sweep ... us=...`); `tools/sleep-analyze.py` checks them. Fourteen lengths
(0 to 100 ms, around the 10 ms tick), each measured back to back and after a random pause of up
to one tick (a fixed seed, so every phase of the tick is covered).

The model, derived from `kernel/src/sched.rs::sleep_ms` (`until = ticks_now + max(1, ceil(ms/10)) + 1`):
with `k = max(1, ceil(ms / 10))` a sleep lasts `(10k, 10k + 10]` ms, depending on where in the
tick it starts.

Measured on this Mac, 100 samples per case (2,800 samples per run), kernel at the commit that
added this section:

| Run | Samples shorter than requested | Samples at or below the model's lower edge | Samples above the model's upper edge (max excess) |
|---|---|---|---|
| QEMU TCG, wall-clock time | 11 (worst 1.58 ms short) | 31 | 852 (median 0.48 ms, max 86.9 ms) |
| QEMU TCG, `-icount shift=0,sleep=off` (deterministic) | 0 | 0 | 0 |
| QEMU HVF, wall-clock time (60 samples per case, 1,680 samples) | 0 | 0 | 568 (median 0.42 ms, max 4.7 ms) |

What this shows:
- **The 19.7 ms is the design, not a measurement artefact.** Under deterministic time every one of
  the 2,800 samples is inside the model window. A back-to-back `sleep_ms(ms)` for `ms` 0 to 10
  takes 19.95-20.00 ms (the first sample of a case can be shorter), because each sleep starts just
  after a tick. With a random phase the durations spread across (10, 20] ms.
- **`sleep_ms(0)` and `sleep_ms(1)` take 10-20 ms**, and `sleep_ms(11)` takes 20-30 ms: sleeps are
  rounded up to whole ticks and one more tick is added. The comment in `sched.rs` ("the wake-up
  lands within one tick after `ms`") holds only for multiples of 10 ms; the analysis counts the
  samples that break it (1,571 of 2,800 in the deterministic run).
- **Early returns appear only with wall-clock time** (11 of 2,800 on TCG, all at multiples of the
  tick: 10, 20 and 100 ms; none on HVF's 1,680 samples; none in the deterministic run), so host
  timing matters. A possible mechanism, **not yet verified**: when a tick is delivered late and
  the next one arrives on the original schedule, the tick count advances faster than the wall
  clock, shortening sleeps counted in ticks. TMR-002 (tick lateness against sleep shortfall) is
  the test that would confirm or refute it. If it holds, `sleep_ms` can return before the requested
  time under interrupt delays on hardware too.
- The deterministic row in `scripts/test-qemu.sh` (`sleep-sweep`, 20 samples per case) therefore
  asserts the model strictly: it is repeatable because host timing cannot enter.

What this does not show: accuracy on the Pixel, the cost of the wake-up path itself, or any
comparison with Linux (the Linux side of the sweep is not implemented yet).

### After the fix: absolute counter deadlines

`sleep_ms` and `park_timeout` now register an absolute deadline in counter ticks
(`CNTVCT_EL0` + the requested time, rounded up) and the virtual timer is armed for the earliest
sleeper on the CPU (`tick::arm_wake`), not only for the 10 ms tick. A sleeper therefore wakes
when its deadline passes: never early, and later only by interrupt and scheduling latency.
`sleep_ms(0)` just yields. The scheduler crate gained `wake_due` (wake the due sleepers without
charging a time slice) and `next_wake` (the earliest deadline on a CPU).

The table above is the behaviour **before** this change. Same sweep afterwards (this Mac, 100
samples per case, 2,800 samples per run):

| Run | Samples shorter than requested | Excess over the requested time |
|---|---|---|
| QEMU TCG, deterministic (`-icount shift=0,sleep=off`) | 0 | every sample `ms` + 2 us (0 us for `ms` = 0), independent of the phase of the tick |
| QEMU TCG, wall-clock time | 0 (was 11) | median 0.61 ms, p99 1.56 ms, max 67.7 ms (5 samples above one tick: host stalls) |

- The unchanged v1 benchmark `sleep_10ms` takes 10.3 ms per sleep (three runs: 51.5-51.7 ms for
  five), against 19.0 ms per sleep on the previous kernel on the same host. The 1.87 ratio against
  Linux in the first GitHub run was this effect; it has not been re-measured against Linux.
- `scripts/test-qemu.sh` row `sleep-sweep` now checks `[ms, ms + 1 ms]` strictly under
  deterministic time. The kernel prints `sleep=deadline` in the `BENCH2 tick` line so
  `tools/sleep-analyze.py` picks the matching model; logs without the token still use the old
  tick model.
- New self-test rows: `sched-sleep-subtick` (median of five 1 ms sleeps below 5 ms; zero sleeps
  return at once) and `sched-sleep-order` (sleepers of 30, 10 and 20 ms wake in that deadline
  order, none early).
- Not shown by this: the real timer on the Pixel, and whether the extra timer interrupts matter
  on battery (one interrupt per distinct earliest deadline).

## Process, isolation and block scenarios

Added with the comparison of 2026-12-27. Setup: QEMU `virt` on an Apple M1 host, TCG, `-cpu
cortex-a76`, one CPU, 512 MiB, both guests on the same virtio-blk disk (a 36 MiB image from
`tools/make-test-disk.py`, remade before every boot) on virtio-pci without an IOMMU. Linux is
6.18.71 built from `arm64 defconfig` by this repository's workflow (checksums verified against
the Release's `SHA256SUMS`). 10 boots of each system; `scripts/bench-qemu.sh --linux-image
target/bench/linux618/Image` after downloading the Release.

### Linux twice, and why

Under TCG the default Linux guest logs `kernel page table isolation forced ON by KASLR` and turns
on Spectre workarounds, which makes every system call much slower for reasons that have nothing to
do with kernel design (a null system call is 13.7 us against 1.7 us). The script therefore runs
Linux as shipped and with `nokaslr mitigations=off`. Neither is "the" Linux number; this kernel
has no equivalent mitigations, and whether they matter on the Pixel's real Cortex-A76 is not
measured here.

### Results of 2026-12-27 (medians; min-max in the tool's output)

**Superseded for switches, process start and sleep** by "Corrected comparison" below: the switch row
compares two processes here with two threads on Linux, and both process rows contain waits of 1 ms
that only this kernel's benchmark made.

| Scenario | Unit | This kernel | Linux as shipped | ratio | Linux, mitigations off | ratio |
|---|---|---:|---:|---:|---:|---:|
| null system call | ns | 1,383 | 13,700 | 0.10 clear | 1,691 | 0.82 overlap |
| context switch | ns/yield | 18,678 | 58,315 | 0.32 clear | 11,562 | **1.62 clear** |
| clock read by system call | ns | 1,327 | 16,601 | 0.08 clear | 2,012 | 0.66 overlap |
| integer hash / f64 matmul / sieve | | | | 0.99 / 0.99 / 0.95 overlap | | 1.00 / 1.00 / 0.97 overlap |
| sleep 10 ms | ms | 10.5 | 12.6 | 0.84 clear | 12.7 | 0.83 clear |
| start a trivial process | us | 1,662 | 2,819 | 0.59 clear | 1,493 | 1.11 overlap |
| start a process that faults, reap it | us | 2,125 | 2,673 | 0.79 clear | 1,425 | **1.49 clear** |
| survivor's time, 20 faulters dying | ms | 72.2 | 112.8 | 0.64 clear | 87.3 | 0.83 overlap |
| virtio-blk read, 4 KiB | us | 153 | 356 | 0.43 clear | 304 | 0.50 clear |
| virtio-blk read, 1 MiB | us | 1,274 | 870 | 1.46 clear | 802 | **1.59 overlap** |
| virtio-blk write, 4 KiB | us | 52 | 258 | 0.20 clear | 201 | 0.26 clear |
| virtio-blk flush after 256 writes | us | 519 | 1,545 | 0.34 clear | 1,453 | 0.36 clear |
| boot to first user program | ms | 48.6 | 674 | 0.07 clear | 715 | 0.07 clear |

"clear" means the min-max ranges of the two systems do not overlap; "overlap" means they do, and
the ratio is not evidence of a difference. Every checked scenario printed the same checksum on
both systems, including the survivor's hash, the data read and written, and the 100 of 100
faults seen.

### What this does and does not say

* **Fault isolation held on both systems.** A survivor finished with the correct hash while 20
  faulting processes were started and killed beside it, here and on Linux.
* **Where this kernel looked slower than Linux with mitigations off:** context switch (1.62x) and
  starting a faulting process (1.49x). Both were faults of the measurement, see below. Reading 1 MiB
  is also slower (1.59x) but its ranges overlap; the cause is not measured.
* **The block rows compare different layers.** Ours is a call into the in-kernel driver, with no
  system call, no block layer and no page cache; Linux's is `O_DIRECT` through a system call and
  the block layer. A lower number here is the cost of less work, not a better design.
* **Process start is not the same work either.** Ours is driven from kernel code (there is no
  spawn system call) and loads an ELF into a fresh address space; Linux's `/init` runs `posix_spawn`
  and `exec` of a static musl binary. The fault row includes this kernel's one-line report per kill,
  which Linux does not print.
* **Boot is not comparable.** Linux's figure is to `/init`, after a full general-purpose kernel
  has initialised; this kernel supports far less hardware.
* **Image sizes** (556,024 bytes against 49,613,312) are printed for information only: the Linux
  image is a defconfig build with drivers for hardware this kernel does not support.
* **Environment.** QEMU TCG on one host, one CPU, no IOMMU. Nothing here was measured on the
  Pixel 6 Pro; the Linux comparison on the phone needs the phone (see the roadmap).
* The 2.9 ns integer hash, 0.9 ms matrix product and 0.14 ms sieve are the same code on both
  systems (the checksums agree) and are within the spread, as they should be.

## Corrected comparison, 2026-12-28

The [performance audit](../research/algorithm-and-performance-audit.md) found two faults (D1, D2):

- `process::wait` looked every millisecond whether the process had ended, so starting any process
  seemed to take about 1 ms. It now sleeps until the end of the process wakes it.
- The switch row compared two processes here with two threads on Linux. Both systems now run both.

Same setup as above, 10 boots of each system, on an M1 in normal use. Medians; the ratio is ours
divided by Linux's. "Overlap" means that the ranges of the samples overlap: no evidence of a difference.

| Scenario | Unit | HVF: ours | HVF: Linux, mitigations off | ratio | TCG: ours | TCG: Linux, mitigations off | ratio |
|---|---|---:|---:|---:|---:|---:|---:|
| null system call | ns | 59.7 | 121.9 | 0.49 | 1,431 | 1,396 | 1.03 overlap |
| yield between two processes | ns | 343 | 816 | 0.42 | 20,446 | 50,864 | 0.40 |
| yield between two threads | ns | 291 | 699 | 0.42 | 5,204 | 8,757 | 0.59 |
| sleep 10 ms | ms | 12.3 | 12.0 | 1.02 overlap | 12.6 | 12.5 | 1.01 overlap |
| start a trivial process | us | 70.7 | 55.5 | 1.27 overlap | 571 | 1,508 | 0.38 |
| start a process that faults, reap it | us | 421.8 | 52.1 | **8.09** | 778 | 1,521 | 0.51 |
| survivor's time, 20 faulters dying | ms | 59.5 | 59.4 | 1.00 overlap | 60.7 | 92.4 | 0.66 |
| virtio-blk read, 4 KiB | us | 138.7 | 245.5 | 0.57 | 151.9 | 306.1 | 0.50 |
| virtio-blk read, 1 MiB | us | 803 | 427 | **1.88** | 1,110 | 800 | **1.39** |
| virtio-blk write, 4 KiB | us | 44.0 | 141.0 | 0.31 | 48.7 | 194.9 | 0.25 |
| boot to first user program | ms | 16.2 | 127.6 | 0.13 | 58.5 | 689.7 | 0.08 |

- **Switching is faster here than on Linux**, not slower. Linux switched on every yield (19,993 to
  20,001 times in 20,000).
- **A faulting process costs 422 us on HVF because the kernel prints a line about it.** Without that
  line the same benchmark took 62 to 66 us (5 boots, a build made only for this test): the rest is 72
  characters on the emulated serial port. Linux prints nothing.
- **Reading 1 MiB at once is slower than on Linux.** This is the one real gap left in the table. Closed
  since: see "Reading 1 MiB".
- Linux as shipped (not in the table) differs little on HVF and is much slower under TCG, for the
  reason given in "Linux twice, and why".
- What the older sections say about different work on the two systems still holds.
