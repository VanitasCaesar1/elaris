import importlib.util
import json
import runpy
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

bench_spec = importlib.util.spec_from_file_location("native_bench", Path(__file__).with_name("native_bench.py"))
bench = importlib.util.module_from_spec(bench_spec)
bench_spec.loader.exec_module(bench)

class NativeBenchTests(unittest.TestCase):
    def test_arguments_and_defaults(self):
        args = bench.parse_args([])
        self.assertEqual((args.count, args.runs, args.idle_seconds), (10, 3, 60))
        for invalid in ("11", "0"):
            with self.assertRaises(SystemExit):
                bench.parse_args(["--count", invalid])

    def test_actual_converter_capture_cpu_nanoseconds_and_phases(self):
        converter = runpy.run_path(str(bench.ROOT / "tools/perf/frame_capture.py"))
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "capture.json"
            path.write_text(json.dumps({"schema_version": 4, "metadata": {"build_revision": "abc1234"},
                "frames": [{"t": 1, "cpu": 1_250_000}, {"t": 2, "cpu": 2_500_000}, {"t": 3, "cpu": None}]}), encoding="utf-8")
            capture = converter["build_capture"](path, "Metal", bench.ROOT, "native_control_scaling", "release")
        capture["frames"][0]["phase"] = "idle"
        capture["frames"][1]["phase"] = "active"
        result = bench.aggregate({"run": capture})["run"]
        self.assertEqual(result["phases"]["idle"]["cpu_frame_ms_p50"], 1.25)
        self.assertEqual(result["phases"]["active"]["cpu_frame_ms_p50"], 2.5)
        self.assertIsNone(bench.aggregate({"empty": {"frames": []}})["empty"]["phases"]["idle"]["cpu_frame_ms_p50"])

    def test_fresh_capture_does_not_reuse_existing_file(self):
        with tempfile.TemporaryDirectory() as directory:
            raw = Path(directory) / "capture.raw.json"
            raw.write_text("old capture", encoding="utf-8")
            process = Mock(returncode=0)
            process.poll.return_value = 0
            def write_capture(*args, env, **kwargs):
                Path(env["RUNE_PERF_CAPTURE"]).write_text("new capture", encoding="utf-8")
                return process
            with patch.object(bench.subprocess, "Popen", side_effect=write_capture):
                self.assertEqual(bench.capture_workload(Path("example"), raw, "ordinary", 10, 60), (0, True, []))
            self.assertEqual(raw.read_text(encoding="utf-8"), "new capture")

if __name__ == "__main__":
    unittest.main()
