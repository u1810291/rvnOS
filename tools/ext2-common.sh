# Shared by tools/make-ext2-images.sh and scripts/make-root-image.sh (source it; needs
# `set -euo pipefail`): finding mke2fs, and the files the tests expect on an ext2 disk. The
# content must match crates/fs/ext2/tests/common/mod.rs and user/init/src/fs.rs.

# Sets `bin` to the directory holding mke2fs and e2fsck; exits with status 3 without one.
find_e2fsprogs() {
    local prefix
    if command -v mke2fs >/dev/null 2>&1; then
        bin="$(dirname "$(command -v mke2fs)")"
    elif command -v brew >/dev/null 2>&1 && prefix="$(brew --prefix e2fsprogs 2>/dev/null)" \
        && [ -x "$prefix/sbin/mke2fs" ]; then
        bin="$prefix/sbin"
    else
        echo "mke2fs not found: install e2fsprogs (brew install e2fsprogs)" >&2
        exit 3
    fi
    # Fixed times and source mtimes: two runs give the same bytes.
    export E2FSPROGS_FAKE_TIME=1700000000 SOURCE_DATE_EPOCH=1700000000 TZ=UTC LC_ALL=C
}

# ext2_content DIR: creates the test files in DIR.
ext2_content() {
    local src="$1"
    mkdir -p "$src/dir" "$src/nested/a/b"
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
}

# ext2_fixed DIR: fixed permissions and mtimes, once everything is in DIR.
ext2_fixed() {
    chmod -R u=rwX,go=rX "$1"
    find "$1" -exec touch -h -t 202001010000 {} +
}
