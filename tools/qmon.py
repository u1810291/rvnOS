#!/usr/bin/env python3
"""Sends the command read from stdin to a QEMU human-monitor unix socket, waits for the
monitor to go quiet (or QEMU to close the socket, as after `quit`) and exits.

Replaces `echo cmd | nc -U SOCK` in scripts/test-qemu.sh: BSD and GNU/Linux netcat differ in
whether they exit at the end of their input, so a script using nc hung on Linux.

Usage: echo "sendkey a" | tools/qmon.py SOCKET
"""
import socket
import sys
import time

QUIET = 0.3  # seconds without output = the command has been handled
LIMIT = 5.0  # never wait longer than this for one command


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    command = sys.stdin.read().strip()
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(QUIET)
    try:
        s.connect(sys.argv[1])
        s.sendall((command + "\n").encode())
    except OSError as e:
        print(f"qmon: {e}", file=sys.stderr)
        return 1
    deadline = time.monotonic() + LIMIT
    while time.monotonic() < deadline:
        try:
            if not s.recv(4096):
                break  # QEMU closed the socket
        except socket.timeout:
            break
        except OSError:
            break
    s.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
