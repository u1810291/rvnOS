#!/usr/bin/env python3
"""Analyses the TMR-001 sleep sweep (docs/testing/test-plan.md) printed by `benchsleep=N`.

usage: sleep-analyze.py [--delta-ms X] [--strict-model] LOG [LOG...]

Two sleep implementations are understood, selected by the `sleep=` token of the tick line:
`tick` (no token; sleeps counted in ticks) and `deadline` (absolute counter deadlines).

Reads `BENCH2 tick hz=.. freq=..` and `BENCH2 sleep_sweep ms=.. variant=b2b|phase n=.. us=..`
lines (every sample, in microseconds). For each sleep length it reports the distribution and
checks three things against the kernel's tick-based sleep (kernel/src/sched.rs::sleep_ms):

  HARD      every sample >= the requested length (the contract: "at least ms").
  MODEL     with P the tick period and k = max(1, ceil(ms / P)), a sleep should last
            (k*P, k*P + P] (derived from the source; see section 2 of the plan). Samples at or
            below k*P deviate from the model; samples above k*P + P + delta are reported with
            their excess. Without --delta-ms the upper edge is reported, not judged, because the
            tolerance has to come from a measured wake-up latency (TMR-002), not from a guess.
  In `deadline` mode the model is [ms, ms + delta]: a sleep lasts at least `ms` and, apart
            from interrupt and scheduling latency, no longer; delta defaults to one tick when
            reported and to 1 ms with --strict-model (a deterministic run measures about 2 us).

  CONTRACT  the comment in sched.rs says the wake-up "lands within one tick after ms": samples
            above ms + P are counted (informational).

Exit status 1 only if HARD fails or a case is missing/short; the model and the contract are
reported, not enforced, unless --strict-model is given (use it only on a deterministic run, for
example QEMU `-icount`, where host timing cannot move a sample): then any sample outside
the model window also fails (delta defaults to 0 for `tick`, 1 ms for `deadline`).
"""
import math
import re
import sys

TICK = re.compile(r"^BENCH2 tick hz=(\d+) freq=(\d+)(?: sleep=(\w+))?")
SWEEP = re.compile(r"^BENCH2 sleep_sweep ms=(\d+) variant=(b2b|phase) n=(\d+) us=([\d,]+)\s*$")
EXPECTED_MS = [0, 1, 2, 5, 9, 10, 11, 15, 19, 20, 21, 50, 99, 100]  # benchcore::SLEEP_SWEEP_MS


def parse(paths):
    hz, mode, cases = None, "tick", {}
    for p in paths:
        with open(p, errors="replace") as f:
            for raw in f:
                raw = raw.rstrip("\r\n")
                m = TICK.match(raw)
                if m:
                    hz = int(m.group(1))
                    mode = m.group(3) or "tick"
                    continue
                m = SWEEP.match(raw)
                if m:
                    ms, variant = int(m.group(1)), m.group(2)
                    xs = [int(v) for v in m.group(4).split(",")]
                    if len(xs) == int(m.group(3)):
                        cases.setdefault((ms, variant), []).extend(xs)
    return hz, mode, cases


def pct(sorted_xs, q):
    return sorted_xs[min(len(sorted_xs) - 1, int(q * len(sorted_xs)))]


def main(argv):
    delta = None
    strict = "--strict-model" in argv
    argv = [a for a in argv if a != "--strict-model"]
    if "--delta-ms" in argv:
        i = argv.index("--delta-ms")
        delta = float(argv[i + 1])
        argv = argv[:i] + argv[i + 2 :]
    if not argv:
        print(__doc__, file=sys.stderr)
        return 2
    hz, mode, cases = parse(argv)
    if hz is None:
        print("no `BENCH2 tick` line: not a sleep-sweep log", file=sys.stderr)
        return 1
    period = 1000.0 / hz  # ms
    if strict and delta is None:
        delta = 1.0 if mode == "deadline" else 0.0
    missing = [(ms, v) for ms in EXPECTED_MS for v in ("b2b", "phase") if (ms, v) not in cases]

    print(f"Tick: {hz} Hz, period {period:g} ms; sleep implementation: {mode}. "
          "Sample counts are per case; times in ms.\n")
    print("| sleep_ms | variant | n | min | p50 | p99 | max | model window | <= window start | > window end (max excess) | > ms + 1 tick | < ms |")
    print("|---:|---|---:|---:|---:|---:|---:|---|---:|---|---:|---:|")
    hard_bad, hard_short = 0, 0.0
    model_low = model_high = contract = 0
    for ms in EXPECTED_MS:
        if mode == "deadline":
            lo, hi = float(ms), ms + (delta if delta is not None else period)
        else:
            k = max(1, math.ceil(ms / period))
            lo, hi = k * period, k * period + period
        for v in ("b2b", "phase"):
            xs = cases.get((ms, v))
            if not xs:
                continue
            s = sorted(x / 1000.0 for x in xs)
            below = sum(1 for x in s if x < ms)
            at_or_below_lo = sum(1 for x in s if (x < lo if mode == "deadline" else x <= lo))
            above = [x - hi for x in s if x > hi + (0.0 if mode == "deadline" else (delta or 0.0))]
            late = sum(1 for x in s if x > ms + period)
            hard_bad += below
            if below:
                hard_short = max(hard_short, max(ms - x for x in s if x < ms))
            model_low += at_or_below_lo
            model_high += len(above)
            contract += late
            excess = f"{len(above)} ({max(above):.2f})" if above else "0"
            window = f"[{lo:g}, {hi:g}]" if mode == "deadline" else f"({lo:g}, {hi:g}]"
            print(f"| {ms} | {v} | {len(s)} | {s[0]:.2f} | {pct(s, .5):.2f} | {pct(s, .99):.2f} | {s[-1]:.2f} "
                  f"| {window} | {at_or_below_lo} | {excess} | {late} | {below} |")

    print()
    short = [(ms, v) for (ms, v), xs in cases.items() if len(xs) < 1]
    ok = True
    if missing or short:
        print(f"MISSING: cases not in the log: {missing}")
        ok = False
    if hard_bad:
        print(f"HARD: FAIL - {hard_bad} sample(s) shorter than the requested sleep; worst shortfall {hard_short:.3f} ms")
        ok = False
    else:
        print("HARD: PASS - no sample shorter than the requested sleep")
    print(f"MODEL lower edge: {model_low} sample(s) at or below k*P (the model says none)")
    if strict:
        if model_low or model_high:
            print(f"MODEL (strict, delta {delta} ms): FAIL - {model_low} below and {model_high} above the window")
            ok = False
        else:
            print(f"MODEL (strict, delta {delta} ms): PASS - every sample inside the model window")
    if delta is None:
        print(f"MODEL upper edge: {model_high} sample(s) above the window, reported not judged (no --delta-ms)")
    else:
        print(f"MODEL upper edge (delta {delta} ms): {model_high} sample(s) above")
    print(f"CONTRACT ('within one tick after ms'): {contract} sample(s) later than ms + {period:g} ms")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
