#!/usr/bin/env bash
# Packages the kernel for Pixel 6 Pro (raven) as boot.img + vendor_boot.img, header v4.
# This is the payload for experiment E3 (does ABL start a non-Linux arm64 Image; at which EL).
#
# Run on the host 2026-12-26: both images build and unpack (see docs/guides/pixel-first-boot.md).
# It downloads AOSP mkbootimg (Apache-2.0, pinned commit below) and executes it with python3;
# review before running. It only BUILDS images and never talks to a device.
# The procedure to try them is in docs/plans/kernel-and-pixel-roadmap.md (V3/E3) and uses `fastboot stage` +
# `fastboot boot` (RAM boot, no flash writes). UNTESTED ON HARDWARE: ABL's acceptance is E3.
#
# Format facts:
# * header v4, LZ4 ramdisk, 64 MiB partitions; the base/offset/pagesize lines are commented
#   out in AOSP device/google/gs101 BoardConfig-common.mk (main, read 2026-12-20), so
#   mkbootimg defaults are what Google's own build uses;
# * DTB goes in vendor_boot (BOARD_INCLUDE_DTB_IN_BOOTIMG with v4; Linaro pixelscripts
#   practice, track 1 §3.6); /chosen/bootargs must exist or ABL crashes (mainline DT comment).
#
# Usage: scripts/pixel-bootimg.sh [kernel cmdline]   (default: "selftest")
set -euo pipefail
cd "$(dirname "$0")/.."
CMDLINE="${1:-selftest}"
MKBOOTIMG_REV=d2bb0af5ba6d3198a3e99529c97eda1be0b5a093   # platform/system/tools/mkbootimg, 2025-03-02
TOOLS=target/tools/mkbootimg-$MKBOOTIMG_REV
OUT=target/pixel
DTB=crates/fdt/tests/fixtures/gs101-raven-mainline.dtb

fetch() { # AOSP gitiles serves base64 with ?format=TEXT
  mkdir -p "$TOOLS/$(dirname "$1")"
  [[ -s "$TOOLS/$1" ]] || curl -sSfL --retry 3 \
    "https://android.googlesource.com/platform/system/tools/mkbootimg/+/$MKBOOTIMG_REV/$1?format=TEXT" \
    | base64 -d > "$TOOLS/$1"
}
fetch mkbootimg.py
fetch unpack_bootimg.py
fetch gki/generate_gki_certificate.py

[[ -f $DTB ]] || tools/fixtures/build-raven-dtb.sh
scripts/build.sh release >/dev/null
command -v lz4 >/dev/null || { echo "lz4 is required (brew install lz4)" >&2; exit 1; }

mkdir -p "$OUT"
cp target/kernel/release/Image.lz4 "$OUT/Image.lz4"
# Empty vendor ramdisk (newc cpio holding only the trailer), LZ4 legacy like AOSP ramdisks.
# Whether ABL accepts an empty vendor ramdisk is unverified (G).
(cd "$(mktemp -d)" && cpio -o -H newc < /dev/null 2>/dev/null) > "$OUT/vendor_ramdisk.cpio"
lz4 -q -f -l "$OUT/vendor_ramdisk.cpio" "$OUT/vendor_ramdisk.lz4"

python3 "$TOOLS/mkbootimg.py" --header_version 4 \
  --kernel "$OUT/Image.lz4" --output "$OUT/boot.img"
python3 "$TOOLS/mkbootimg.py" --header_version 4 \
  --vendor_boot "$OUT/vendor_boot.img" --dtb "$DTB" \
  --vendor_ramdisk "$OUT/vendor_ramdisk.lz4" --vendor_cmdline "$CMDLINE"

max=$((0x04000000))
for img in boot vendor_boot; do
  size=$(stat -f %z "$OUT/$img.img")
  (( size <= max )) || { echo "$img.img is $size bytes > partition $max" >&2; exit 1; }
done
python3 "$TOOLS/unpack_bootimg.py" --boot_img "$OUT/boot.img" --out "$OUT/unpacked-boot" \
  | grep -E "boot magic|header version|kernel size"
python3 "$TOOLS/unpack_bootimg.py" --boot_img "$OUT/vendor_boot.img" --out "$OUT/unpacked-vendor_boot" \
  | grep -E "boot magic|header version|page size|vendor ramdisk total size|vendor command line|dtb size"
cmp -s "$OUT/unpacked-vendor_boot/dtb" "$DTB" && echo "dtb round-trip: identical"
cmp -s "$OUT/unpacked-boot/kernel" "$OUT/Image.lz4" && echo "kernel round-trip: identical"
ls -l "$OUT"/*.img
