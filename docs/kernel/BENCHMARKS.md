# Benchmarks: this kernel against Linux

Status (2026-12-26): the pipeline was run end to end **on the development Mac only**, with one
stock Alpine arm64 kernel as a smoke test (scenarios print, checksums match, the comparison
tool reads both). **The GitHub workflow has never run**, in particular its Linux kernel build and
release steps. **No benchmark result is recorded in this repository yet.**

## What is compared

Both systems run the same scenarios in a QEMU `virt` machine with the same CPU model
(`cortex-a76`), one CPU and the same memory. The compute scenarios call the same Rust
functions (`crates/benchcore`), compiled with the same compiler settings (opt-level `s`, LTO);
the operating-system scenarios call each system's own interface.

| Scenario | What it measures | This kernel | Linux |
|---|---|---|---|
| `syscall_null` | entering and leaving the kernel | `getpid` via `svc` | `getpid` via std/musl |
| `yield_switch` | context switch | two processes calling `yield` | two threads calling `sched_yield` |
| `compute_int` | integer ALU | 10M xorshift rounds | same code |
| `compute_fp` | floating point | 300 products of 32x32 f64 matrices | same code |
| `compute_mem` | memory in strides | 200 sieves below 30000 | same code |
| `sleep_10ms` | timer and wake-up | `sleep_ms(10)` x5 | `nanosleep` 10 ms x5 |
| boot | start-up cost | kernel entry to first user program | `[ t ] Run /init` timestamp |

Each compute line carries a checksum. `tools/bench-compare.py` fails if the two systems print
different checksums for a scenario, because then they did different work.

## Running it

- **Here, this kernel only:** `scripts/bench-qemu.sh --runs 3`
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
   the phone (needs the first-boot work in `PIXEL-FIRST-BOOT.md`).

## What the numbers mean

- **Only the ratio matters**, and only for these scenarios. QEMU TCG on a shared runner has noisy
  absolute times and says nothing about the Pixel; the timer is the emulated virtual counter.
- Linux does much more per operation (security checks, accounting, tracing hooks, SMP locking,
  many drivers). A smaller kernel winning a micro-benchmark is expected and is not a claim that
  it is a better kernel.
- Boot: this kernel's time starts at its first instruction; Linux's timestamp starts when its
  clock starts, and Linux initialises far more before `/init`. Indicative only.
- The yield scenario's two processes finish a few yields apart; the tail is about 1 in 20000.
- The compute scenarios mostly measure the TCG translation of the same instructions, so expect a
  ratio near 1.0. A ratio far from 1.0 there points at a measurement problem, not at the kernel.
- Real performance claims need the same scenarios on the phone (stock kernel against this
  kernel, same cores and clock). That is not possible until the kernel boots there.

## Sleep sweep (TMR-001)

Why: the v1 benchmark `sleep_10ms` reported 19.7 ms for a 10 ms sleep (ratio 1.87 against
Linux). The v1 numbers stay as recorded; this adds a separate measurement
(`docs/kernel/TEST-PLAN.md`, section 2 and scenario TMR-001).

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
