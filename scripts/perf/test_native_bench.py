import importlib.util
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("native_bench", Path(__file__).with_name("native_bench.py"))
bench = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bench)

class NativeBenchTests(unittest.TestCase):
    def test_defaults_and_validation(self):
        args = bench.parse_args([])
        self.assertEqual(args.count, 10)
        self.assertEqual(args.runs, 3)
        self.assertEqual(args.workloads, [])
        with self.assertRaises(SystemExit):
            bench.parse_args(["--count", "101"])

    def test_aggregate_and_empty_capture(self):
        actual = bench.aggregate({"sample": {"frames": [{"cpu": {"total_ms": 1.0}}, {"cpu": {"total_ms": 2.0}}, {"cpu": None}]}, "empty": {"frames": []}})
        self.assertEqual(actual["sample"]["runs"], 3)
        self.assertEqual(actual["sample"]["cpu_frame_ms_p50"], 1.0)
        self.assertIsNone(actual["empty"]["cpu_frame_ms_p95"])

if __name__ == "__main__":
    unittest.main()
