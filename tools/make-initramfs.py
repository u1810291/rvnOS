#!/usr/bin/env python3
"""Writes a minimal Linux initramfs (newc cpio) holding one program as /init and a /dev/console
node, so the program's output reaches the kernel console. No root needed (cpio(1) cannot make
device nodes without it).

usage: make-initramfs.py OUT.cpio PROGRAM

Format: Linux Documentation/driver-api/early-userspace/buffer-format.rst ("newc", magic 070701).
"""
import stat
import sys


def entry(name: str, mode: int, data: bytes = b"", rdev=(0, 0), ino: int = 0) -> bytes:
    nm = name.encode() + b"\0"
    fields = [ino, mode, 0, 0, 1, 0, len(data), 0, 0, rdev[0], rdev[1], len(nm), 0]
    head = b"070701" + b"".join(b"%08X" % f for f in fields)
    out = head + nm
    out += b"\0" * (-len(out) % 4)
    out += data
    out += b"\0" * (-len(data) % 4)
    return out


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    out_path, program = sys.argv[1:]
    with open(program, "rb") as f:
        binary = f.read()
    archive = b"".join(
        [
            entry("dev", stat.S_IFDIR | 0o755, ino=1),
            # Character device 5:1 is /dev/console (Documentation/admin-guide/devices.txt).
            entry("dev/console", stat.S_IFCHR | 0o600, rdev=(5, 1), ino=2),
            entry("init", stat.S_IFREG | 0o755, binary, ino=3),
            entry("TRAILER!!!", 0),
        ]
    )
    with open(out_path, "wb") as f:
        f.write(archive)
    print(f"{out_path}: {len(archive)} bytes ({len(binary)} byte program)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
