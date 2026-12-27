#!/usr/bin/env python3
"""Tests for bench-compare.py: python3 tools/test_bench_compare.py"""
import importlib.util
import io
import os
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout

spec = importlib.util.spec_from_file_location(
    "bench_compare", os.path.join(os.path.dirname(__file__), "bench-compare.py")
)
bc = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bc)

OURS = """boot noise
BENCH syscall_null total_ns=2000000 iters=1000 check=0
BENCH compute_int total_ns=50000 iters=10 check=ab
BENCH yield_switch total_ns=3000 iters=3 check=0
BENCH yield_switch total_ns=6000 iters=3 check=0
BENCH boot_to_ready total_ns=1000 iters=1 check=0
BENCH boot_to_first_user total_ns=50000000 iters=1 check=0
"""
LINUX = """[    0.000000] Linux version x
[    1.250000] Run /init as init process
BENCH syscall_null total_ns=4000000 iters=1000 check=0
BENCH compute_int total_ns=60000 iters=10 check=%s
BENCH yield_switch total_ns=3000 iters=3 check=0
"""


def run(ours, linux):
    with tempfile.TemporaryDirectory() as d:
        paths = []
        for name, text in (("o.log", ours), ("l.log", linux)):
            p = os.path.join(d, name)
            with open(p, "w") as f:
                f.write(text)
            paths.append(p)
        out, err = io.StringIO(), io.StringIO()
        with redirect_stdout(out), redirect_stderr(err):
            code = bc.main(["--ours", paths[0], "--linux", paths[1]])
        return code, out.getvalue(), err.getvalue()


class BenchCompare(unittest.TestCase):
    def test_ratio_and_medians(self):
        code, out, _ = run(OURS, LINUX % "ab")
        self.assertEqual(code, 0)
        # 2000000 / 1000 = 2000 ns per call here, 4000 on Linux: ratio 0.50.
        self.assertIn("| 2,000.0 | 4,000.0 | 0.50 | 1/1 |", out)
        # Median of the two yield lines (1000 and 2000 ns) is 1500.
        self.assertIn("1,500.0", out)

    def test_boot_uses_init_timestamp_on_linux(self):
        _, out, _ = run(OURS, LINUX % "ab")
        self.assertIn("| ms | 50.0 | 1,250.0 | 0.04 | 1/1 |", out)

    def test_checksum_mismatch_fails(self):
        code, out, err = run(OURS, LINUX % "cd")
        self.assertEqual(code, 1)
        self.assertIn("CHECKSUM MISMATCH", out)
        self.assertIn("compute_int", err)

    def test_new_rows_are_compared_and_checked(self):
        ours = OURS + (
            "BENCH blk_read_4k total_ns=2560000 iters=256 check=aa\n"
            "BENCH proc_fault_reap total_ns=100000000 iters=100 check=64\n"
        )
        linux = LINUX % "ab" + (
            "BENCH blk_read_4k total_ns=5120000 iters=256 check=%s\n"
            "BENCH proc_fault_reap total_ns=200000000 iters=100 check=64\n"
        )
        code, out, _ = run(ours, linux % "aa")
        self.assertEqual(code, 0)
        self.assertIn("| us/read | 10.0 | 20.0 | 0.50 | 1/1 |", out)
        self.assertIn("| us/process | 1,000.0 | 2,000.0 | 0.50 | 1/1 |", out)
        # Different data read on the two systems: the numbers say nothing.
        code, out, err = run(ours, linux % "bb")
        self.assertEqual(code, 1)
        self.assertIn("blk_read_4k", err)
        # A different number of faults seen is also different work.
        code, _, err = run(ours, (linux % "aa").replace("check=64", "check=63"))
        self.assertEqual(code, 1)
        self.assertIn("proc_fault_reap", err)

    def test_spread_needs_enough_runs_and_separation(self):
        self.assertEqual(bc.spread([1, 2], [5, 6]), "few runs (<10)")
        self.assertEqual(bc.spread(list(range(10)), list(range(20, 30))), "clear")
        self.assertEqual(bc.spread(list(range(10)), list(range(5, 15))), "overlap")
        self.assertEqual(bc.spread([], [1]), "n/a")
        self.assertEqual(bc.span([1000, 3000], 1000), "1.0-3.0")

    def versions(self, base, new):
        with tempfile.TemporaryDirectory() as d:
            paths = {"base": [], "new": []}
            for tag, texts in (("base", base), ("new", new)):
                for i, text in enumerate(texts):
                    paths[tag].append(os.path.join(d, f"{tag}-{i}.log"))
                    with open(paths[tag][-1], "w") as f:
                        f.write(text)
            out, err = io.StringIO(), io.StringIO()
            with redirect_stdout(out), redirect_stderr(err):
                code = bc.main(["--base", *paths["base"], "--new", *paths["new"]])
            return code, out.getvalue(), err.getvalue()

    def test_versions_show_the_change_and_own_scenarios(self):
        slower = OURS.replace("total_ns=2000000", "total_ns=2200000")
        rebind = "BENCH blk_rebind total_ns=64000 iters=32 check=0\n"
        code, out, _ = self.versions([OURS] * 10, [slower + rebind] * 10)
        self.assertEqual(code, 0)
        self.assertIn("| ns/call | 2,000.0 | 2,200.0 | +10.0% | 10/10 |", out)
        # The base version lacks the scenario: shown, not an error.
        self.assertIn("| us/cycle | n/a | 2.0 | n/a | 0/10 |", out)

    def test_versions_that_did_different_work_fail(self):
        code, out, err = self.versions([OURS], [OURS.replace("check=ab", "check=cd")])
        self.assertEqual(code, 1)
        self.assertIn("CHECKSUM MISMATCH", out)
        self.assertIn("compute_int", err)

    def test_verdict(self):
        self.assertEqual(bc.verdict([1, 2], [5, 6]), "few runs (<10)")
        self.assertEqual(bc.verdict(list(range(10)), list(range(20, 30))), "clear")
        # One outlier makes the ranges overlap, but not the middle halves.
        self.assertEqual(bc.verdict([1] * 9 + [50], [10] * 10), "likely")
        self.assertEqual(bc.verdict(list(range(10)), list(range(1, 11))), "within noise")

    def test_own_scenarios_stay_out_of_the_linux_table(self):
        _, out, _ = run(OURS + "BENCH blk_rebind total_ns=1 iters=1 check=0\n", LINUX % "ab")
        self.assertNotIn("bind it again", out)

    def test_missing_system_prints_na(self):
        code, out, _ = run(OURS, "no benchmark lines\n")
        self.assertEqual(code, 1)  # the compute checksum is absent on one side
        self.assertIn("n/a", out)


if __name__ == "__main__":
    unittest.main()
