#!/usr/bin/env python3
"""Host-side checks for scripts/test-qemu.sh.

  disk IMAGE                 the kernel's virtio-blk-write test left its tag in the last
                             sector (kernel/src/selftest.rs DISK_WRITE_TAG), rest of the
                             sector (j mod 256) ^ 0xa5
  disk-id IMAGE              the virtio-blk-multi test left this disk's identity (tag and size
                             in sectors) in the second-to-last sector (DISK_ID_TAG)
  screen PPM X,Y=RRGGBB ...  pixels of a QEMU `screendump` (binary PPM, P6)
"""
import sys

TAG = b"K7 virtio-blk write test"


def disk(path):
    data = open(path, "rb").read()
    last = data[-512:]
    want = bytearray((j & 0xFF) ^ 0xA5 for j in range(512))
    want[: len(TAG)] = TAG
    if last != bytes(want):
        sys.exit(f"{path}: last sector does not hold the self-test write")


def disk_id(path):
    data = open(path, "rb").read()
    want = b"D2 disk identity" + (len(data) // 512).to_bytes(8, "little")
    if data[-1024:-512] != want.ljust(512, b"\0"):
        sys.exit(f"{path}: second-to-last sector does not hold this disk's identity")


def screen(path, checks):
    raw = open(path, "rb").read()
    fields, i = [], 0
    while len(fields) < 4:  # magic, width, height, maxval; whitespace-separated
        while raw[i : i + 1].isspace():
            i += 1
        j = i
        while not raw[j : j + 1].isspace():
            j += 1
        fields.append(raw[i:j])
        i = j
    i += 1
    if fields[0] != b"P6":
        sys.exit(f"{path}: not a binary PPM")
    w, h = int(fields[1]), int(fields[2])
    px = raw[i:]
    bad = []
    for c in checks:
        pos, colour = c.split("=")
        x, y = (int(v) for v in pos.split(","))
        if x < 0:
            x += w
        if y < 0:
            y += h
        k = (y * w + x) * 3
        got = px[k : k + 3].hex()
        if got != colour.lower():
            bad.append(f"({x},{y}) is {got}, want {colour}")
    if bad:
        sys.exit(f"{path} ({w}x{h}): " + "; ".join(bad))
    print(f"{w}x{h}")


if sys.argv[1] == "disk":
    disk(sys.argv[2])
elif sys.argv[1] == "disk-id":
    disk_id(sys.argv[2])
elif sys.argv[1] == "screen":
    screen(sys.argv[2], sys.argv[3:])
else:
    sys.exit(__doc__)
