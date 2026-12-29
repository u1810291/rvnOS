#!/usr/bin/env bash
# Makes the root filesystem image the kernel's tests boot with: the files of the ext2 test images
# (tools/ext2-common.sh), the user programs as built now (/sbin/init, /bin/args, /bin/spawner,
# /bin/tpidr, /bin/waiter and, for exec, /bin/execer, /bin/chain, /bin/dirty, /bin/fresh,
# /bin/touch, for fork /bin/forker, for map /bin/mapper, for threads /bin/threader, for futexes
# /bin/futexer, for pipes /bin/piper, /bin/cat and /bin/wc, for signals /bin/signaler and
# /bin/stormer, for users /bin/user, and /bin/large, 6 MiB) and programs that must be refused or are
# written by hand. /perm holds the files of the permission tests. Every owner and mode on the disk is
# set from the table below and checked.
# Usage: scripts/make-root-image.sh OUT
# Needs e2fsprogs (mke2fs, e2fsck); without it: exit status 3.
set -euo pipefail
[[ $# -eq 1 ]] || { echo "usage: scripts/make-root-image.sh OUT" >&2; exit 2; }
out="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
root="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=tools/ext2-common.sh
. "$root/tools/ext2-common.sh"
find_e2fsprogs
[[ -f "$HOME/.cargo/env" ]] && . "$HOME/.cargo/env"

# The same build as kernel/build.rs, so after a kernel build there is nothing left to compile.
target=aarch64-unknown-none
(cd "$root/user" && env -u CARGO_ENCODED_RUSTFLAGS -u RUSTFLAGS -u CARGO_TARGET_DIR \
    -u CARGO_BUILD_TARGET cargo build -q --release --target "$target" -p init -p progs \
    --target-dir "$root/target/user")
built="$root/target/user/$target/release"
strip="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/^host: //p')/bin/llvm-strip"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
src="$work/src"
ext2_content "$src"
mkdir -p "$src/sbin" "$src/bin" "$src/perm/closed/sub" "$src/perm/search" "$src/perm/list"
cp "$built/init" "$src/sbin/init"
for program in args spawner tpidr waiter execer chain dirty fresh touch forker mapper threader futexer piper signaler stormer user cat wc large; do
    cp "$built/$program" "$src/bin/$program"
done
if [[ -x $strip ]]; then
    "$strip" "$src/sbin/init" "$src"/bin/*
fi
# Cut inside a segment's bytes.
head -c $((5 << 20)) "$src/bin/large" > "$src/bin/large-cut"
# A root-only program for user-drop.
cp "$src/bin/user" "$src/perm/x-root"
for file in root owner owner-not group group-not other big closed/file closed/sub/file search/file \
    list/file; do
    printf '%s\n' "$file" >"$src/perm/$file"
done
python3 -I - "$src/bin" "$src/perm" <<'PY'
import struct, sys
bin, perm = sys.argv[1:]


def elf(code, memsz=None, flags=5):
    """A static PIE of one segment at 0x1000 (System V gABI, ELF64; EM_AARCH64 = 183)."""
    offset = 64 + 56
    header = struct.pack("<4sBBB9xHHIQQQIHHHHHH", b"\x7fELF", 2, 1, 1, 3, 183, 1,
                         0x1000, 64, 0, 0, 64, 56, 1, 0, 0, 0)
    segment = struct.pack("<IIQQQQQQ", 1, flags, offset, 0x1000, 0x1000, len(code),
                          memsz or len(code), 0x1000)
    return header + segment + code


def exits(status):
    """exit(status): movz x0, #status; movz x8, #0; svc #0 (Arm ARM, A64 encodings)."""
    return struct.pack("<III", 0xD2800000 | status << 5, 0xD2800008, 0xD4000001)


def reads(register):
    """MRS X0, register (its A64 encoding); exit(0): only if EL0 may read it."""
    return struct.pack("<I", register) + exits(0)


def unblocks():
    """read(9, sp - 16, 8); signal_mask(1, ~0); exit(8): the smallest that unblocks a signal once
    another process says that it was sent (A64 encodings; user/progs/src/bin/stormer.rs)."""
    return struct.pack("<12I", 0xD2800000 | 9 << 5, 0xD10043E1, 0xD2800102, 0xD2800188,
                       0xD4000001, 0xD2800020, 0x92800001, 0xD2800408, 0xD4000001,
                       0xD2800100, 0xD2800008, 0xD4000001)


files = {
    "code1": elf(exits(11)),
    "code2": elf(exits(22)),
    # udf #0 (the all-zero word, permanently undefined): killed at once.
    "crash": elf(struct.pack("<I", 0)),
    # b . (A64 unconditional branch to itself): runs until killed.
    "spin": elf(struct.pack("<I", 0x14000000)),
    # 32 MiB of memory from a few bytes of file.
    "big": elf(exits(0), memsz=32 << 20),
    # Writable and executable: never loaded.
    "wx": elf(exits(0), flags=7),
    "unblocks": elf(unblocks()),
    # CNTVCT_EL0 and CNTPCT_EL0, which EL0 may not read here.
    "cntvct": elf(reads(0xD53BE040)),
    "cntpct": elf(reads(0xD53BE020)),
    "notelf": b"#!/bin/sh\necho not an ELF\n",
    "truncated": open(bin + "/args", "rb").read(200),
}
for name, data in files.items():
    with open(f"{bin}/{name}", "wb") as f:
        f.write(data)
# Each exits with a code of its own.
for name, status in (("x-only", 33), ("x-owner", 34), ("no-x", 35)):
    with open(f"{perm}/{name}", "wb") as f:
        f.write(elf(exits(status)))
# Large files, for loading that must not depend on the kernel's heap: one as large as it and one
# a large part of it (both sparse, neither an ELF), and a program that is nearly all relocations.
with open(bin + "/heap-4m", "wb") as f:
    f.truncate(4 << 20)
with open(bin + "/heap-half", "wb") as f:
    f.truncate(5 << 19)


def relocating(count, last=0x2000):
    """A static PIE whose data is one word and `count` R_AARCH64_RELATIVE entries for it, the
    value base + 33; it exits with that word (AArch64 ELF ABI; Arm ARM, LDR (literal)). The
    last entry's target is `last`."""
    text = struct.pack("<III", 0x58000000 | (0x1000 // 4) << 5, 0xD2800008, 0xD4000001)
    dynamic = struct.pack("<8Q", 7, 0x2048, 8, 24 * count, 9, 24, 0, 0)
    data = bytes(8) + dynamic + struct.pack("<QQQ", 0x2000, 1027, 33) * (count - 1)
    data += struct.pack("<QQQ", last, 1027, 33)
    offset = 64 + 3 * 56
    header = struct.pack("<4sBBB9xHHIQQQIHHHHHH", b"\x7fELF", 2, 1, 1, 3, 183, 1,
                         0x1000, 64, 0, 0, 64, 56, 3, 0, 0, 0)
    segments = [(1, 5, offset, 0x1000, len(text)),
                (1, 6, offset + len(text), 0x2000, len(data)),
                (2, 6, offset + len(text) + 8, 0x2008, len(dynamic))]
    table = b"".join(struct.pack("<IIQQQQQQ", kind, flags, at, va, va, size, size, 8)
                     for kind, flags, at, va, size in segments)
    return header + table + text + data


with open(bin + "/heap-relocs", "wb") as f:
    f.write(relocating((3 << 20) // 24))
# Its last relocation, far into the table, targets the text: found only as it is applied.
with open(bin + "/bad-reloc", "wb") as f:
    f.write(relocating(4096, last=0x1000))
# Over 4 MiB of zeros: no ELF, whatever its size.
with open(bin + "/huge", "wb") as f:
    f.truncate((4 << 20) + 1)
PY
ext2_fixed "$src"

uuid=11111111-2222-3333-4444-555555555555
rm -f "$out"
"$bin/mke2fs" -q -F -N 192 -m 0 -U "$uuid" -b 1024 -t ext2 -O "none,filetype,sparse_super" \
    -E "root_owner=0:0,hash_seed=$uuid" -d "$src" "$out" 32m
# Programs, and what the tests expect ENOEXEC from, may be run by everybody.
cat >"$work/owners" <<'TABLE'
0755 0 0 /sbin/init
0755 0 0 /bin/*
0755 0 0 /empty
0600 0 0 /perm/root
0400 1000 0 /perm/owner
0044 1000 1000 /perm/owner-not
0040 0 2000 /perm/group
0604 0 2000 /perm/group-not
0004 0 0 /perm/other
0400 70000 80000 /perm/big
0700 0 0 /perm/closed
0711 0 0 /perm/search
0744 0 0 /perm/list
0111 0 0 /perm/x-only
0700 0 0 /perm/x-root
0500 1000 0 /perm/x-owner
0644 0 0 /perm/no-x
TABLE
ext2_owners "$out" "$src" "$work/owners"
checked="$("$bin/e2fsck" -fn "$out" 2>&1)" || { echo "$checked" >&2; exit 1; }
