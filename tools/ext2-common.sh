# Shared by tools/make-ext2-images.sh and scripts/make-root-image.sh (source it; needs
# `set -euo pipefail`): finding mke2fs, the files the tests expect on an ext2 disk, and their
# owners and modes. The content must match crates/fs/ext2/tests/common/mod.rs and user/init/src/fs.rs.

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

# ext2_owners IMAGE SRC TABLE: sets the owner and mode of every inode of IMAGE, made from the tree
# SRC with `mke2fs -d`, which copies the IDs of whoever runs it. A line of TABLE is
# "MODE UID GID PATH", with PATH ending in /* for every file directly in a directory; an exact
# path counts before such a line. Everything else is 0:0, a directory 0755, a symbolic link 0777
# and a file 0644 (/lost+found 0700, as mke2fs makes it). Then reads every inode back: debugfs
# succeeds even if a command fails, so anything unexpected fails here.
ext2_owners() {
    python3 -I - "$bin/debugfs" "$@" <<'PY'
import os, re, stat, subprocess, sys

debugfs, image, src, table = sys.argv[1:]
rows = {}
with open(table) as f:
    for line in f:
        if line.split():
            mode, user, group, path = line.split()
            rows[path] = (int(mode, 8), int(user), int(group))


def quoted(path):
    assert '"' not in path and "\n" not in path, path
    return f'"{path}"'


want, used = {}, set()
paths = ["/", "/lost+found"]
for directory, directories, files in os.walk(src):
    for name in directories + files:
        paths.append("/" + os.path.relpath(os.path.join(directory, name), src))
for path in sorted(paths):
    if path == "/lost+found":
        kind, mode = stat.S_IFDIR, 0o700
    else:
        kind = stat.S_IFMT(os.lstat(src + path).st_mode)
        mode = {stat.S_IFDIR: 0o755, stat.S_IFLNK: 0o777, stat.S_IFREG: 0o644}[kind]
    mode, user, group = (mode, 0, 0)
    for row in (path, os.path.dirname(path) + "/*"):
        if row in rows and (row == path or kind != stat.S_IFDIR):
            mode, user, group = rows[row]
            used.add(row)
            break
    want[path] = (kind | mode, user, group)
if rows.keys() - used:
    sys.exit(f"no such file: {sorted(rows.keys() - used)}")


def run(args, **more):
    return subprocess.run([debugfs, *args, image], capture_output=True, text=True, check=True, **more)


commands = "".join(
    f"sif {quoted(path)} mode 0{mode:o}\nsif {quoted(path)} uid {user}\n"
    f"sif {quoted(path)} gid {group}\n"
    for path, (mode, user, group) in want.items()
)
run(["-w", "-f", "-"], input=commands)

# `ls -l` prints inode, mode, (type), user, group, size, date, time and name.
got, directories = {}, ["/"]
while directories:
    directory = directories.pop()
    for line in run(["-R", f"ls -l {quoted(directory)}"]).stdout.splitlines():
        fields = line.split(None, 8)
        if not fields or fields[0] == "0":  # an entry that is not in use
            continue
        name = fields[8]
        if name == ".." or (name == "." and directory != "/"):
            continue
        path = "/" if name == "." else os.path.join(directory, name)
        got[path] = (int(fields[1], 8), int(fields[3]), int(fields[4]))
        if stat.S_ISDIR(got[path][0]) and name != ".":
            directories.append(path)
wrong = [
    f"{path}: {got.get(path)} instead of {want.get(path)}"
    for path in sorted(want.keys() | got.keys())
    if want.get(path) != got.get(path)
]
if wrong:
    sys.exit("unexpected owners or modes (mode, user, group):\n" + "\n".join(wrong))
PY
}
