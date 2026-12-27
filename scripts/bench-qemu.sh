#!/usr/bin/env bash
# Runs the benchmark scenarios on this kernel and, if given a Linux kernel image, on Linux, in
# identical QEMU machines (same CPU model, one CPU, same memory, the same virtio-blk disk on
# virtio-pci without an IOMMU), and prints the comparison. The default of 10 runs is the least the
# roadmap (docs/plans/reliability-and-energy-roadmap.md, section 6) accepts for reporting a spread.
# Usage: scripts/bench-qemu.sh [--runs N] [--linux-image PATH] [--hvf] [--no-build]
#   --linux-image  arm64 Linux `Image` (or a bootable image such as Alpine's vmlinuz-virt);
#                  without it only this kernel runs.
#   --hvf          run guests on the host's cores (Apple Silicon); default is TCG.
# Output: target/bench/ours-N.log, linux-N.log, report.md. Nothing here touches a phone.
# What the numbers mean: docs/testing/benchmarks.md.
set -euo pipefail
cd "$(dirname "$0")/.."
RUNS=10; LINUX_IMAGE=""; ACCEL=(); BUILD=1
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
rm -f "$OUT"/ours-*.log "$OUT"/linux-*.log "$OUT"/report.md

if [[ $BUILD == 1 ]]; then
  scripts/build.sh release >/dev/null
fi
# One CPU and the same memory on both sides, so the two yielding tasks share a CPU. The disk is
# remade before every run (the write scenario changes it); tools/make-test-disk.py is the
# formula of crates/benchcore `blk::disk_byte`, with `blk::DISK_SECTORS` sectors.
SECTORS=73728
DISK="$OUT/disk.img"
COMMON=(--smp 1 --mem 512M --pci --no-iommu --disk "$DISK" ${ACCEL[@]+"${ACCEL[@]}"})
python3 tools/make-test-disk.py "$OUT/disk.base" "$SECTORS"

for i in $(seq 1 "$RUNS"); do
  echo "this kernel, run $i/$RUNS"
  cp "$OUT/disk.base" "$DISK"
  scripts/qemu.sh "${COMMON[@]}" --append "bench" --timeout 300 > "$OUT/ours-$i.log" 2>&1 || {
    echo "this kernel: run $i failed (see $OUT/ours-$i.log)" >&2; exit 1; }
  grep -q '^bench: done' "$OUT/ours-$i.log" || { echo "this kernel: run $i did not finish" >&2; exit 1; }
done

if [[ -n $LINUX_IMAGE ]]; then
  # The comparison program, as a static musl binary, in an initramfs.
  (cd tools/linux-bench && cargo build --release --quiet)
  python3 tools/make-initramfs.py "$OUT/initramfs.cpio" \
    tools/linux-bench/target/aarch64-unknown-linux-musl/release/linux-bench >/dev/null
  # Linux twice: as it ships, and with its page-table isolation and speculation workarounds off.
  # Under TCG the default guest turns on KPTI (forced by KASLR), which makes every system call
  # several times slower for reasons that have nothing to do with kernel design; showing only
  # that column would flatter this kernel. Neither column is "the" Linux number.
  run_linux() { # tag, extra kernel arguments
    local tag="$1" extra="$2"
    rm -f "$OUT"/linux-"$tag"-*.log
    for i in $(seq 1 "$RUNS"); do
      echo "Linux ($tag), run $i/$RUNS"
      cp "$OUT/disk.base" "$DISK"
      scripts/qemu.sh "${COMMON[@]}" --image "$LINUX_IMAGE" --timeout 300 \
        --append "console=ttyAMA0 panic=-1 printk.time=1 rdinit=/init $extra" \
        -- -initrd "$OUT/initramfs.cpio" > "$OUT/linux-$tag-$i.log" 2>&1 || {
        echo "Linux ($tag): run $i failed (see $OUT/linux-$tag-$i.log)" >&2; exit 1; }
      grep -q '^bench: done' "$OUT/linux-$tag-$i.log" || { echo "Linux ($tag): run $i did not finish" >&2; exit 1; }
    done
  }
  run_linux default ""
  run_linux nomitigations "nokaslr mitigations=off"
  {
    echo "## This kernel against Linux as shipped (KPTI forced on by KASLR, speculation workarounds on)"
    echo
    python3 tools/bench-compare.py --ours "$OUT"/ours-*.log --linux "$OUT"/linux-default-*.log
    echo
    echo "## This kernel against Linux with \`nokaslr mitigations=off\`"
    echo
    python3 tools/bench-compare.py --ours "$OUT"/ours-*.log --linux "$OUT"/linux-nomitigations-*.log
    echo
    echo "Image sizes (information only, not a fair comparison: the Linux image is a general-purpose"
    echo "kernel): this kernel $(wc -c < target/kernel/release/Image | tr -d ' ') bytes," \
         "Linux $(wc -c < "$LINUX_IMAGE" | tr -d ' ') bytes."
  } | tee "$OUT/report.md"
else
  echo "no --linux-image: only this kernel ran; logs are in $OUT/"
fi
