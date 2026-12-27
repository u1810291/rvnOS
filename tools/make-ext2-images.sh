#!/usr/bin/env bash
# Builds the ext2 test images of crates/fs/ext2 (committed in tests/images/) and checks each with
# e2fsck. Needs e2fsprogs (mke2fs, e2fsck); on macOS: brew install e2fsprogs.
# The content must match crates/fs/ext2/tests/common/mod.rs.
set -euo pipefail

out="$(cd "$(dirname "$0")/.." && pwd)/crates/fs/ext2/tests/images"

if command -v mke2fs >/dev/null 2>&1; then
    bin="$(dirname "$(command -v mke2fs)")"
elif command -v brew >/dev/null 2>&1 && prefix="$(brew --prefix e2fsprogs 2>/dev/null)" \
    && [ -x "$prefix/sbin/mke2fs" ]; then
    bin="$prefix/sbin"
else
    echo "mke2fs not found: install e2fsprogs (brew install e2fsprogs)" >&2
    exit 1
fi

# Fixed times, identifiers and source mtimes: two runs give the same bytes.
export E2FSPROGS_FAKE_TIME=1700000000 SOURCE_DATE_EPOCH=1700000000 TZ=UTC LC_ALL=C
uuid=11111111-2222-3333-4444-555555555555

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
src="$work/src"
mkdir -p "$src/dir" "$src/nested/a/b" "$out"

printf 'Hello from ext2!\n' >"$src/hello.txt"
: >"$src/empty"
printf 'deep\n' >"$src/nested/a/b/deep.txt"
ln -s hello.txt "$src/link"
python3 -I - "$src" <<'PY'
import sys
src = sys.argv[1]
with open(src + "/pattern.bin", "wb") as f:
    f.write(bytes((i * 7 + i // 251) % 256 for i in range(100_000)))
# Direct, single, double and triple indirect blocks with 1 KiB blocks.
with open(src + "/sparse.bin", "wb") as f:
    for k, at in enumerate((0, 20 << 10, 400 << 10, 70 << 20)):
        f.seek(at)
        f.write(bytes((k + 1) * 40 + j % 37 for j in range(1024)))
# 80 long names; the last is as long as a name may be.
for n in range(80):
    name = f"entry-{n:02}-".ljust(255 if n == 79 else 100, "x")
    open(f"{src}/dir/{name}", "wb").close()
PY
chmod -R u=rwX,go=rX "$src"
find "$src" -exec touch -h -t 202001010000 {} +

# image NAME SIZE MKE2FS-ARGS...
image() {
    local name="$1" size="$2"
    shift 2
    rm -f "$out/$name"
    "$bin/mke2fs" -q -F -N 128 -m 0 -U "$uuid" "$@" "$out/$name" "$size"
    "$bin/e2fsck" -fn "$out/$name"
}

ext2=(-t ext2 -O "none,filetype,sparse_super" -E "root_owner=0:0,hash_seed=$uuid" -d "$src")
image ext2-1k.img 192k -b 1024 "${ext2[@]}"
image ext2-2k.img 224k -b 2048 "${ext2[@]}"
image ext2-4k.img 288k -b 4096 "${ext2[@]}"
# Two block groups, and 128-byte inodes (the other images have 256-byte ones).
image ext2-1k-groups.img 512k -b 1024 -g 256 -I 128 "${ext2[@]}"
# Revision 0 has no feature flags, so no file types in directory entries.
image ext2-rev0.img 192k -b 1024 -t ext2 \
    -E "revision=0,root_owner=0:0,hash_seed=$uuid" -d "$src"
# An ext4 filesystem with the default features, which the driver must refuse.
image ext4.img 256k -b 1024 -t ext4 -E "root_owner=0:0,hash_seed=$uuid"
