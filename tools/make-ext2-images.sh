#!/usr/bin/env bash
# Builds the ext2 test images of crates/fs/ext2 (committed in tests/images/) and checks each with
# e2fsck. Needs e2fsprogs (mke2fs, e2fsck); on macOS: brew install e2fsprogs.
# The content is tools/ext2-common.sh.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/crates/fs/ext2/tests/images"
# shellcheck source=tools/ext2-common.sh
. "$root/tools/ext2-common.sh"
find_e2fsprogs
uuid=11111111-2222-3333-4444-555555555555

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
src="$work/src"
mkdir -p "$out"
ext2_content "$src"
ext2_fixed "$src"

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
