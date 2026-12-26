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
