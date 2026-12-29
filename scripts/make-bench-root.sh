#!/usr/bin/env bash
# Makes the root filesystem image for the path benchmarks (kernel/src/bench.rs): /a/b/c/d/leaf
# and /bin/exit0, a hand-written program, so that every version of the kernel runs the same
# image. All owned by 0:0.
# Usage: scripts/make-bench-root.sh OUT
# Needs e2fsprogs (mke2fs, e2fsck, debugfs); without it: exit status 3.
set -euo pipefail
[[ $# -eq 1 ]] || { echo "usage: scripts/make-bench-root.sh OUT" >&2; exit 2; }
out="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
root="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=tools/ext2-common.sh
. "$root/tools/ext2-common.sh"
find_e2fsprogs

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
src="$work/src"
mkdir -p "$src/a/b/c/d" "$src/bin"
printf 'leaf\n' >"$src/a/b/c/d/leaf"
python3 -I - "$src/bin/exit0" <<'PY'
import struct, sys


def elf(code):
    """A static PIE of one segment at 0x1000 (System V gABI, ELF64; EM_AARCH64 = 183)."""
    offset = 64 + 56
    header = struct.pack("<4sBBB9xHHIQQQIHHHHHH", b"\x7fELF", 2, 1, 1, 3, 183, 1,
                         0x1000, 64, 0, 0, 64, 56, 1, 0, 0, 0)
    segment = struct.pack("<IIQQQQQQ", 1, 5, offset, 0x1000, 0x1000, len(code), len(code), 0x1000)
    return header + segment + code


# exit(0): movz x0, #0; movz x8, #0; svc #0 (Arm ARM, A64 encodings).
with open(sys.argv[1], "wb") as f:
    f.write(elf(struct.pack("<III", 0xD2800000, 0xD2800008, 0xD4000001)))
PY
ext2_fixed "$src"

uuid=11111111-2222-3333-4444-555555555555
rm -f "$out"
"$bin/mke2fs" -q -F -N 32 -m 0 -U "$uuid" -b 1024 -t ext2 -O "none,filetype,sparse_super" \
    -E "root_owner=0:0,hash_seed=$uuid" -d "$src" "$out" 1m

printf '%s\n' '0755 0 0 /bin/exit0' '0755 0 0 /lost+found' >"$work/owners"
ext2_owners "$out" "$src" "$work/owners"

checked="$("$bin/e2fsck" -fn "$out" 2>&1)" || { echo "$checked" >&2; exit 1; }
