import importlib.util
import json
import runpy
import tempfile
import unittest
from unittest.mock import Mock, patch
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

    def test_aggregate_uses_converter_nanoseconds(self):
        converter = runpy.run_path(str(bench.ROOT / "tools/perf/frame_capture.py"))
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "capture.json"
            path.write_text(json.dumps({"schema_version": 4, "frames": [
                {"cpu": 1_000_000}, {"cpu": 2_000_000}, {"cpu": None},
            ]}), encoding="utf-8")
            frames = converter["load_frames"](path)

        result = bench.aggregate({"sample": {"frames": frames}, "empty": {"frames": []}})
        self.assertEqual(result["sample"]["runs"], 3)
        self.assertEqual(result["sample"]["cpu_frame_ms_p50"], 1.0)
        self.assertEqual(result["sample"]["cpu_frame_ms_p95"], 2.0)
        self.assertEqual(result["sample"]["cpu_frame_ms_p99"], 2.0)
        self.assertIsNone(result["empty"]["cpu_frame_ms_p95"])

    def test_run_does_not_reuse_stale_capture(self):
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory)
            raw = output / "ordinary-10-run1.raw.json"
            raw.write_text("old capture", encoding="utf-8")
            process = Mock(returncode=0)
            process.poll.return_value = 0
            with patch.object(bench.subprocess, "run") as run, patch.object(
                bench.subprocess, "Popen", return_value=process,
            ) as popen:
                result = bench.main(["ordinary", "--runs", "1", "--output", str(output)])

            self.assertEqual(result, 1)
            run.assert_called_once()  # build only, never normalize the stale file
            destination = Path(popen.call_args.kwargs["env"]["RUNE_PERF_CAPTURE"])
            self.assertNotEqual(destination, raw)
            self.assertEqual(raw.read_text(encoding="utf-8"), "old capture")
            report = json.loads((output / "summary.json").read_text(encoding="utf-8"))
            self.assertEqual(report["results"], {})
            self.assertIn("capture missing", report["failures"][0])

    def test_fresh_capture_replaces_old_artifact(self):
        with tempfile.TemporaryDirectory() as directory:
            raw = Path(directory) / "capture.raw.json"
            raw.write_text("old capture", encoding="utf-8")
            process = Mock(returncode=0)
            process.poll.return_value = 0

            def write_capture(*args, env, **kwargs):
                Path(env["RUNE_PERF_CAPTURE"]).write_text("new capture", encoding="utf-8")
                return process

            with patch.object(bench.subprocess, "Popen", side_effect=write_capture):
                self.assertEqual(bench.capture_workload(Path("example"), raw, "ordinary", 10), (0, True, []))
            self.assertEqual(raw.read_text(encoding="utf-8"), "new capture")


if __name__ == "__main__":
    unittest.main()
