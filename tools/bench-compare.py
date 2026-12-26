#!/usr/bin/env python3
"""Compares the BENCH lines of this kernel's console logs with those of a Linux guest.

usage: bench-compare.py --ours LOG [LOG...] --linux LOG [LOG...]

Each log is one boot. A scenario's value is the median over every line of that name in all of
that system's logs (the context-switch scenario prints two lines per boot). Lines look like
`BENCH <name> total_ns=<n> iters=<n> check=<hex>` (crates/benchcore). Linux has no such line
for its boot time, so it is read from the kernel log's `[ <seconds> ] Run /init as init
process` line; this kernel's `boot_to_first_user` is the counterpart.

Prints a Markdown table. The ratio column is ours / Linux (below 1.00 = this kernel took
less time). Exits 1 if a compute scenario's checksum differs between the two systems, since
then the two did different work and the numbers say nothing.

What the numbers mean and do not mean: docs/kernel/BENCHMARKS.md.
"""
import re
import statistics
import sys

LINE = re.compile(r"^BENCH (\w+) total_ns=(\d+) iters=(\d+) check=([0-9a-f]+)\s*$")
INIT = re.compile(r"^\[\s*(\d+)\.(\d+)\] Run /init as init process")

# name -> (label, unit divisor in ns, unit, per-iteration?)
SCENARIOS = [
    ("syscall_null", "null system call (getpid)", 1, "ns/call", True),
    ("yield_switch", "context switch (yield, two tasks, one CPU)", 1, "ns/yield", True),
    ("compute_int", "integer hash (10M rounds)", 1, "ns/round", True),
    ("compute_fp", "32x32 f64 matrix product", 1000, "us/product", True),
    ("compute_mem", "sieve below 30000", 1000, "us/sieve", True),
    ("sleep_10ms", "sleep 10 ms", 1_000_000, "ms/sleep", True),
    ("boot", "boot to first user program", 1_000_000, "ms", False),
]
CHECKED = {"compute_int", "compute_fp", "compute_mem"}


def parse(path, linux):
    """Returns {name: [value in ns per iteration]} and {name: set(checksums)}."""
    values, checks = {}, {}
    with open(path, errors="replace") as f:
        for raw in f:
            raw = raw.rstrip("\r\n")
            m = LINE.match(raw)
            if m:
                name, total, iters, check = m.group(1), int(m.group(2)), int(m.group(3)), m.group(4)
                if name == "boot_to_first_user":
                    name = "boot"
                if name == "boot_to_ready":
                    continue
                values.setdefault(name, []).append(total / iters)
                checks.setdefault(name, set()).add(check)
                continue
            m = INIT.match(raw) if linux else None
            if m:
                ns = (int(m.group(1)) * 10**6 + int(m.group(2).ljust(6, "0")[:6])) * 1000
                values.setdefault("boot", []).append(float(ns))
    return values, checks


def collect(paths, linux):
    values, checks = {}, {}
    for p in paths:
        v, c = parse(p, linux)
        for k, xs in v.items():
            values.setdefault(k, []).extend(xs)
        for k, cs in c.items():
            checks.setdefault(k, set()).update(cs)
    return values, checks


def main(argv):
    if "--ours" not in argv or "--linux" not in argv:
        print(__doc__, file=sys.stderr)
        return 2
    i, j = argv.index("--ours"), argv.index("--linux")
    ours_paths = argv[i + 1 : j] if i < j else argv[i + 1 :]
    linux_paths = argv[j + 1 : i] if j < i else argv[j + 1 :]
    ours, ours_chk = collect(ours_paths, linux=False)
    linux, linux_chk = collect(linux_paths, linux=True)

    bad = []
    print("| Scenario | Unit | This kernel | Linux | Ratio (ours / Linux) | Runs (ours/Linux) |")
    print("|---|---|---:|---:|---:|---:|")
    for name, label, div, unit, _ in SCENARIOS:
        a, b = ours.get(name), linux.get(name)
        fa = f"{statistics.median(a) / div:,.1f}" if a else "n/a"
        fb = f"{statistics.median(b) / div:,.1f}" if b else "n/a"
        ratio = f"{statistics.median(a) / statistics.median(b):.2f}" if a and b else "n/a"
        note = ""
        if name in CHECKED and ours_chk.get(name) != linux_chk.get(name):
            note = " (CHECKSUM MISMATCH)"
            bad.append(name)
        print(f"| {label}{note} | {unit} | {fa} | {fb} | {ratio} | {len(a or [])}/{len(b or [])} |")
    if bad:
        print(f"\nChecksum mismatch in {', '.join(bad)}: the two systems did different work.", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
