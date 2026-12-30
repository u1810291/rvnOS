#!/usr/bin/env python3
"""Compares the BENCH lines of this kernel's console logs with those of a Linux guest, or of two
versions of this kernel.

usage: bench-compare.py --ours LOG [LOG...] --linux LOG [LOG...]
       bench-compare.py --base LOG [LOG...] --new LOG [LOG...]

Each log is one boot. A scenario's value is the median over every line of that name in all of
that system's logs (the context-switch scenario prints two lines per boot). Lines look like
`BENCH <name> total_ns=<n> iters=<n> check=<hex>` (crates/benchcore). Linux has no such line
for its boot time, so it is read from the kernel log's `[ <seconds> ] Run /init as init
process` line; this kernel's `boot_to_first_user` is the counterpart.

With --base and --new both sides are this kernel, and the scenarios that only it runs are shown
too. The change column is new / base - 1; a scenario one version lacks is n/a.

Prints a Markdown table. The ratio column is ours / Linux (below 1.00 = this kernel took
less time). Exits 1 if a compute scenario's checksum differs between the two systems, since
then the two did different work and the numbers say nothing.

What the numbers mean and do not mean: docs/testing/benchmarks.md.
"""
import re
import statistics
import sys

LINE = re.compile(r"^BENCH (\w+) total_ns=(\d+) iters=(\d+) check=([0-9a-f]+)\s*$")
INIT = re.compile(r"^\[\s*(\d+)\.(\d+)\] Run /init as init process")

# name -> (label, unit divisor in ns, unit, per-iteration?)
SCENARIOS = [
    ("syscall_null", "null system call (getpid)", 1, "ns/call", True),
    ("yield_switch", "yield between two processes, one CPU", 1, "ns/yield", True),
    ("yield_thread", "yield between two threads of a process, one CPU", 1, "ns/yield", True),
    ("compute_int", "integer hash (10M rounds)", 1, "ns/round", True),
    ("compute_fp", "32x32 f64 matrix product", 1000, "us/product", True),
    ("compute_mem", "sieve below 30000", 1000, "us/sieve", True),
    ("syscall_clock", "clock read by system call", 1, "ns/call", True),
    ("sleep_10ms", "sleep 10 ms", 1_000_000, "ms/sleep", True),
    ("proc_spawn_exit", "start a trivial process and wait for it", 1000, "us/process", True),
    ("proc_fault_reap", "start a process that faults, reap it", 1000, "us/process", True),
    ("isolation", "survivor's compute time while 20 faulters die", 1_000_000, "ms", True),
    ("blk_read_4k", "virtio-blk read, 4 KiB", 1000, "us/read", True),
    ("blk_read_1m", "virtio-blk read, 1 MiB", 1000, "us/read", True),
    ("blk_write_4k", "virtio-blk write, 4 KiB", 1000, "us/write", True),
    ("blk_flush", "virtio-blk flush after 256 writes", 1000, "us", True),
    ("boot", "boot to first user program", 1_000_000, "ms", False),
]
# Run by this kernel only: shown when two of its versions are compared, not against Linux.
# The scale_* values are the time per operation of all CPUs together; a boot has only the counts it
# has CPUs for.
SCALE_CPUS = (1, 2, 4, 8)
OURS_ONLY = [
    ("yield_crowded", "yield between two processes beside 200 sleeping threads", 1, "ns/yield", True),
    ("signal_self", "signal to oneself, empty handler and return", 1, "ns/signal", True),
    ("signal_running", "kill to the handler, child computing on another CPU", 1, "ns/signal", True),
    ("signal_asleep", "kill to the handler, child asleep on another CPU", 1, "ns/signal", True),
    ("blk_rebind", "remove the virtio-blk driver and bind it again", 1000, "us/cycle", True),
    ("display_small", "fill and show 8x8 pixels", 1000, "us/fill", True),
    ("display_full", "fill and show the whole screen", 1000, "us/fill", True),
    ("open_nested", "open and close /a/b/c/d/leaf on ext2", 1000, "us/open", True),
    ("spawn_path", "start a program from the ext2 disk and wait for it", 1000, "us/process", True),
    *[(f"scale_compute_{k}", f"100 hash rounds, no system call, {k} CPUs at once", 1, "ns", True) for k in SCALE_CPUS],
    *[(f"scale_getpid_{k}", f"null system call, {k} CPUs at once", 1, "ns", True) for k in SCALE_CPUS],
    *[(f"scale_yield_{k}", f"yield between two processes, {k} CPUs at once", 1, "ns", True) for k in SCALE_CPUS],
    *[(f"scale_futex_{k}", f"turn of two threads through a futex, {k} CPUs at once", 1, "ns", True) for k in SCALE_CPUS],
]
# Scenarios whose output must be identical on both systems (compute results, the data read or
# written, the number of faults seen): otherwise the two did different work.
CHECKED = {
    "compute_int", "compute_fp", "compute_mem",
    "proc_fault_reap", "isolation", "blk_read_4k", "blk_read_1m", "blk_write_4k",
}
# Fewer boots than this per system, and the spread is not evidence (roadmap section 6).
MIN_RUNS = 10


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


def span(xs, div):
    """`min-max` of a system's samples, in the table's unit."""
    if not xs:
        return "n/a"
    return f"{min(xs) / div:,.1f}-{max(xs) / div:,.1f}"


def spread(a, b):
    """Whether the two systems' samples are separated, and whether there are enough of them."""
    if not a or not b:
        return "n/a"
    if len(a) < MIN_RUNS or len(b) < MIN_RUNS:
        return f"few runs (<{MIN_RUNS})"
    return "clear" if max(a) < min(b) or max(b) < min(a) else "overlap"


def split(argv, first, second):
    """The logs after each of two options, in either order."""
    i, j = argv.index(first), argv.index(second)
    return (argv[i + 1 : j] if i < j else argv[i + 1 :]), (argv[j + 1 : i] if j < i else argv[j + 1 :])


def quartiles(xs, div):
    """The middle half of a version's samples, in the table's unit."""
    if len(xs) < 2:
        return "n/a"
    q = statistics.quantiles(xs, n=4, method="inclusive")
    return f"{q[0] / div:,.1f}-{q[2] / div:,.1f}"


def verdict(a, b):
    """Whether two versions differ: by all samples, by the middle halves, or not visibly."""
    if spread(a, b) != "overlap":
        return spread(a, b)
    qa = statistics.quantiles(a, n=4, method="inclusive")
    qb = statistics.quantiles(b, n=4, method="inclusive")
    return "likely" if qa[2] < qb[0] or qb[2] < qa[0] else "within noise"


def versions(base_paths, new_paths):
    base, base_chk = collect(base_paths, linux=False)
    new, new_chk = collect(new_paths, linux=False)
    bad = []
    print("| Scenario | Unit | Base | New | Change | Samples | Base middle half | New middle half | Difference |")
    print("|---|---|---:|---:|---:|---:|---:|---:|---|")
    for name, label, div, unit, _ in SCENARIOS + OURS_ONLY:
        a, b = base.get(name, []), new.get(name, [])
        fa = f"{statistics.median(a) / div:,.1f}" if a else "n/a"
        fb = f"{statistics.median(b) / div:,.1f}" if b else "n/a"
        change = f"{(statistics.median(b) / statistics.median(a) - 1) * 100:+.1f}%" if a and b else "n/a"
        note = ""
        if a and b and base_chk.get(name) != new_chk.get(name):
            note = " (CHECKSUM MISMATCH)"
            bad.append(name)
        print(
            f"| {label}{note} | {unit} | {fa} | {fb} | {change} | {len(a)}/{len(b)} |"
            f" {quartiles(a, div)} | {quartiles(b, div)} | {verdict(a, b)} |"
        )
    if bad:
        print(f"\nChecksum mismatch in {', '.join(bad)}: the versions did different work.", file=sys.stderr)
        return 1
    return 0


def main(argv):
    if "--base" in argv and "--new" in argv:
        return versions(*split(argv, "--base", "--new"))
    if "--ours" not in argv or "--linux" not in argv:
        print(__doc__, file=sys.stderr)
        return 2
    ours_paths, linux_paths = split(argv, "--ours", "--linux")
    ours, ours_chk = collect(ours_paths, linux=False)
    linux, linux_chk = collect(linux_paths, linux=True)

    bad = []
    print("| Scenario | Unit | This kernel | Linux | Ratio (ours / Linux) | Runs (ours/Linux) | Ours min-max | Linux min-max | Spread |")
    print("|---|---|---:|---:|---:|---:|---:|---:|---|")
    for name, label, div, unit, _ in SCENARIOS:
        a, b = ours.get(name), linux.get(name)
        fa = f"{statistics.median(a) / div:,.1f}" if a else "n/a"
        fb = f"{statistics.median(b) / div:,.1f}" if b else "n/a"
        ratio = f"{statistics.median(a) / statistics.median(b):.2f}" if a and b else "n/a"
        note = ""
        if name in CHECKED and ours_chk.get(name) != linux_chk.get(name):
            note = " (CHECKSUM MISMATCH)"
            bad.append(name)
        print(
            f"| {label}{note} | {unit} | {fa} | {fb} | {ratio} | {len(a or [])}/{len(b or [])} |"
            f" {span(a, div)} | {span(b, div)} | {spread(a, b)} |"
        )
    if bad:
        print(f"\nChecksum mismatch in {', '.join(bad)}: the two systems did different work.", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
