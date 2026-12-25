#!/usr/bin/env python3
"""Writes the virtio-blk test disk: SECTORS 512-byte sectors where byte j of sector i is
(i * 7 + j) mod 256. The kernel self-test (`virtio-blk-*`) checks reads against this formula
and writes its own pattern to the last sector, which scripts/test-qemu.sh checks afterwards.

Usage: tools/make-test-disk.py PATH [SECTORS]   (default 2048 sectors = 1 MiB)
"""
import sys

path = sys.argv[1]
sectors = int(sys.argv[2]) if len(sys.argv) > 2 else 2048
with open(path, "wb") as f:
    for i in range(sectors):
        f.write(bytes((i * 7 + j) & 0xFF for j in range(512)))
