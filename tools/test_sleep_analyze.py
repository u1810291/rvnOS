#!/usr/bin/env python3
"""Tests for sleep-analyze.py: python3 tools/test_sleep_analyze.py"""
import importlib.util
import io
import os
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout

spec = importlib.util.spec_from_file_location(
    "sleep_analyze", os.path.join(os.path.dirname(__file__), "sleep-analyze.py")
)
sa = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sa)

MS = [0, 1, 2, 5, 9, 10, 11, 15, 19, 20, 21, 50, 99, 100]


def log(override=None, drop=None, deadline=False):
    """A sweep that follows the model exactly, with 3 samples per case."""
    lines = ["BENCH2 tick hz=100 freq=62500000" + (" sleep=deadline" if deadline else "")]
    for ms in MS:
        k = max(1, -(-ms // 10))
        lo, hi = k * 10000, k * 10000 + 10000
        for v in ("b2b", "phase"):
            if drop == (ms, v):
                continue
            xs = [lo + 100, (lo + hi) // 2, hi]
            if deadline:
                xs = [ms * 1000, ms * 1000 + 2, ms * 1000 + 500]
            if override and (ms, v) in override:
                xs = override[(ms, v)]
            lines.append(f"BENCH2 sleep_sweep ms={ms} variant={v} n={len(xs)} us={','.join(map(str, xs))}")
    return "\n".join(lines) + "\n"


def run(text, *flags):
    with tempfile.TemporaryDirectory() as d:
        p = os.path.join(d, "x.log")
        with open(p, "w") as f:
            f.write(text)
        out, err = io.StringIO(), io.StringIO()
        with redirect_stdout(out), redirect_stderr(err):
            code = sa.main([*flags, p])
        return code, out.getvalue()


class SleepAnalyze(unittest.TestCase):
    def test_model_conforming_log_passes_strictly(self):
        code, out = run(log(), "--strict-model")
        self.assertEqual(code, 0)
        self.assertIn("HARD: PASS", out)
        self.assertIn("MODEL (strict", out)
        self.assertIn("PASS - every sample inside", out)

    def test_early_return_fails_hard(self):
        code, out = run(log({(20, "phase"): [19647, 25000, 30000]}))
        self.assertEqual(code, 1)
        self.assertIn("HARD: FAIL - 1 sample", out)
        self.assertIn("0.353 ms", out)

    def test_late_sample_only_fails_in_strict_mode(self):
        late = log({(50, "b2b"): [50100, 55000, 61500]})
        self.assertEqual(run(late)[0], 0)
        self.assertEqual(run(late, "--strict-model")[0], 1)
        self.assertEqual(run(late, "--strict-model", "--delta-ms", "2")[0], 0)

    def test_missing_case_fails(self):
        code, out = run(log(drop=(5, "b2b")))
        self.assertEqual(code, 1)
        self.assertIn("MISSING", out)

    def test_contract_counts_samples_later_than_ms_plus_tick(self):
        _, out = run(log())
        # sleep_ms(0): every sample is above 0 + 10 ms in the model window (10, 20].
        self.assertIn("CONTRACT", out)
        self.assertNotIn("CONTRACT ('within one tick after ms'): 0 ", out)

    def test_deadline_model_passes_strictly_and_flags_late_wakeups(self):
        code, out = run(log(deadline=True), "--strict-model")
        self.assertEqual(code, 0)
        self.assertIn("sleep implementation: deadline", out)
        # 3 ms late is far beyond interrupt latency.
        late = log({(20, "b2b"): [20002, 20003, 23000]}, deadline=True)
        self.assertEqual(run(late)[0], 0)
        self.assertEqual(run(late, "--strict-model")[0], 1)

    def test_deadline_model_still_fails_an_early_return(self):
        code, out = run(log({(10, "phase"): [9900, 10002, 10003]}, deadline=True))
        self.assertEqual(code, 1)
        self.assertIn("HARD: FAIL", out)

    def test_old_logs_without_the_token_use_the_tick_model(self):
        _, out = run(log())
        self.assertIn("sleep implementation: tick", out)

    def test_non_sweep_log_is_rejected(self):
        code, _ = run("nothing here\n")
        self.assertEqual(code, 1)


if __name__ == "__main__":
    unittest.main()
