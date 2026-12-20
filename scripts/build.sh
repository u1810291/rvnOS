#!/usr/bin/env bash
# Builds the kernel ELF and the raw arm64 Image (what QEMU -kernel and Pixel ABL load).
# Usage: scripts/build.sh [release|debug]   Output: target/kernel/<profile>/Image[.lz4]
set -euo pipefail
cd "$(dirname "$0")/.."
[[ -f "$HOME/.cargo/env" ]] && . "$HOME/.cargo/env"
PROFILE="${1:-release}"
TARGET=aarch64-unknown-none-softfloat
FLAGS=(); [[ $PROFILE == release ]] && FLAGS=(--release)
cargo build -p kernel --target "$TARGET" "${FLAGS[@]}"
TOOLS="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/^host: //p')/bin"
ELF="target/$TARGET/$PROFILE/kernel"
OUT="target/kernel/$PROFILE"
mkdir -p "$OUT"
"$TOOLS/llvm-objcopy" -O binary "$ELF" "$OUT/Image"
python3 tools/check-image.py "$OUT/Image" "$ELF" "$TOOLS"
if command -v lz4 >/dev/null; then
  lz4 -q -f -l -12 "$OUT/Image" "$OUT/Image.lz4"   # legacy frame format, as Linux Image.lz4
fi
ls -l "$OUT"/Image*
