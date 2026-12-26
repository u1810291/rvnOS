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

    def test_missing_system_prints_na(self):
        code, out, _ = run(OURS, "no benchmark lines\n")
        self.assertEqual(code, 1)  # the compute checksum is absent on one side
        self.assertIn("n/a", out)


if __name__ == "__main__":
    unittest.main()
