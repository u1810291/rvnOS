#!/usr/bin/env bash
# Builds the mainline Linux device tree for Pixel 6 Pro ("raven") into a DTB test fixture.
# Source files are GPL-2.0 (see the SPDX headers fetched into $WORK); the compiled DTB is a
# test input only and is not linked into the kernel. Pinned to the commit the Track 2
# research used, so results are reproducible.
set -euo pipefail
LINUX_REV="${LINUX_REV:-1e61db4fe7c354e8414e0ea90424301678ab0d41}"
MIRRORS=(
  "https://raw.githubusercontent.com/torvalds/linux/$LINUX_REV"
  "https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain"
)
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUT="$ROOT/crates/fdt/tests/fixtures/gs101-raven-mainline.dtb"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

try_fetch() { # $1 = path inside the kernel tree; returns non-zero if no mirror has it
  mkdir -p "$WORK/$(dirname "$1")"
  local m url
  for m in "${MIRRORS[@]}"; do
    if [[ $m == *git.kernel.org* ]]; then url="$m/$1?id=$LINUX_REV"; else url="$m/$1"; fi
    if curl -sSfL --retry 3 --retry-delay 2 --connect-timeout 20 "$url" -o "$WORK/$1" 2>/dev/null; then
      # Git symlinks arrive as a one-line relative path; follow them.
      if [[ $(wc -l < "$WORK/$1") -eq 0 ]] && grep -qE '^\.\./' "$WORK/$1"; then
        local target
        target=$(python3 -c 'import os,sys; print(os.path.normpath(os.path.join(os.path.dirname(sys.argv[1]), open(sys.argv[2]).read().strip())))' "$1" "$WORK/$1")
        try_fetch "$target" && cp "$WORK/$target" "$WORK/$1" && return 0
        return 1
      fi
      return 0
    fi
  done
  rm -f "$WORK/$1"
  return 1
}
fetch() { try_fetch "$1" || { echo "cannot fetch $1" >&2; exit 1; }; }

DTS_DIR=arch/arm64/boot/dts/exynos/google
fetch "$DTS_DIR/gs101-raven.dts"
# Resolve #include / /include/ chains until no new files appear.
while :; do
  new=0
  while IFS= read -r f; do
    dir=$(dirname "$f")
    for inc in $(grep -hoE '^\s*(#include|/include/)\s*[<"][^>"]+[>"]' "$WORK/$f" | sed -E 's/.*[<"]([^>"]+)[>"]/\1/'); do
      if [[ -f "$WORK/$dir/$inc" || -f "$WORK/include/$inc" ]]; then continue; fi
      try_fetch "$dir/$inc" || fetch "include/$inc"
      new=1
    done
  done < <(cd "$WORK" && find . -type f \( -name '*.dts' -o -name '*.dtsi' -o -name '*.h' \) | sed 's|^\./||')
  [[ $new -eq 0 ]] && break
done

clang -E -nostdinc -undef -x assembler-with-cpp -D__DTS__ -I "$WORK/include" -I "$WORK/$DTS_DIR" \
    "$WORK/$DTS_DIR/gs101-raven.dts" -o "$WORK/raven.pre.dts"
dtc -q -I dts -O dtb -o "$OUT" "$WORK/raven.pre.dts"
echo "wrote $OUT (linux $LINUX_REV)"
