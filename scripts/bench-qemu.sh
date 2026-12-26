#!/usr/bin/env bash
# Runs the benchmark scenarios on this kernel and, if given a Linux kernel image, on Linux, in
# identical QEMU machines (same CPU model, one CPU, same memory), and prints the comparison.
# Usage: scripts/bench-qemu.sh [--runs N] [--linux-image PATH] [--hvf] [--no-build]
#   --linux-image  arm64 Linux `Image` (or a bootable image such as Alpine's vmlinuz-virt);
#                  without it only this kernel runs.
#   --hvf          run guests on the host's cores (Apple Silicon); default is TCG.
# Output: target/bench/ours-N.log, linux-N.log, report.md. Nothing here touches a phone.
# What the numbers mean: docs/kernel/BENCHMARKS.md.
set -euo pipefail
cd "$(dirname "$0")/.."
RUNS=3; LINUX_IMAGE=""; ACCEL=(); BUILD=1
while [[ $# -gt 0 ]]; do
  case "$1" in
    --runs) RUNS="$2"; shift 2 ;;
    --linux-image) LINUX_IMAGE="$2"; shift 2 ;;
    --hvf) ACCEL=(--hvf); shift ;;
    --no-build) BUILD=0; shift ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
OUT=target/bench
mkdir -p "$OUT"
rm -f "$OUT"/ours-*.log "$OUT"/linux-*.log

if [[ $BUILD == 1 ]]; then
  scripts/build.sh release >/dev/null
fi
# One CPU and the same memory on both sides, so the two yielding tasks share a CPU.
COMMON=(--smp 1 --mem 512M ${ACCEL[@]+"${ACCEL[@]}"})

for i in $(seq 1 "$RUNS"); do
  echo "this kernel, run $i/$RUNS"
  scripts/qemu.sh "${COMMON[@]}" --append "bench" --timeout 300 > "$OUT/ours-$i.log" 2>&1 || {
    echo "this kernel: run $i failed (see $OUT/ours-$i.log)" >&2; exit 1; }
  grep -q '^bench: done' "$OUT/ours-$i.log" || { echo "this kernel: run $i did not finish" >&2; exit 1; }
done

if [[ -n $LINUX_IMAGE ]]; then
  # The comparison program, as a static musl binary, in an initramfs.
  (cd tools/linux-bench && cargo build --release --quiet)
  python3 tools/make-initramfs.py "$OUT/initramfs.cpio" \
    tools/linux-bench/target/aarch64-unknown-linux-musl/release/linux-bench >/dev/null
  for i in $(seq 1 "$RUNS"); do
    echo "Linux, run $i/$RUNS"
    scripts/qemu.sh "${COMMON[@]}" --image "$LINUX_IMAGE" --timeout 300 \
      --append "console=ttyAMA0 panic=-1 printk.time=1 rdinit=/init" \
      -- -initrd "$OUT/initramfs.cpio" > "$OUT/linux-$i.log" 2>&1 || {
      echo "Linux: run $i failed (see $OUT/linux-$i.log)" >&2; exit 1; }
    grep -q '^bench: done' "$OUT/linux-$i.log" || { echo "Linux: run $i did not finish" >&2; exit 1; }
  done
  python3 tools/bench-compare.py --ours "$OUT"/ours-*.log --linux "$OUT"/linux-*.log | tee "$OUT/report.md"
else
  echo "no --linux-image: only this kernel ran; logs are in $OUT/"
fi
