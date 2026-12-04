import importlib.util
import json
import runpy
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

spec = importlib.util.spec_from_file_location("native_bench", Path(__file__).with_name("native_bench.py"))
bench = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bench)
converter = runpy.run_path(str(bench.ROOT / "tools/perf/frame_capture.py"))

class NativeBenchTests(unittest.TestCase):
    def test_rejects_unsupported_count_and_defaults_idle(self):
        args = bench.parse_args([])
        self.assertEqual((args.count, args.runs, args.idle_seconds), (10, 3, 60))
        with self.assertRaises(SystemExit): bench.parse_args(["--count", "11"])

    def test_converter_schema_nanoseconds_are_ms_and_phases_are_separate(self):
        with tempfile.TemporaryDirectory() as directory:
            raw = Path(directory) / "raw.json"
            raw.write_text(json.dumps({"schema_version": 4, "metadata": {"build_revision": "abc1234"},
                "frames": [{"t": 1, "cpu": 1_250_000}, {"t": 2, "cpu": 2_500_000}]}), encoding="utf-8")
            normalized = converter["build_capture"](raw, "Metal", bench.ROOT, "native_control_scaling", "release")
        normalized["metadata"]["benchmark"] = {"build_revision": "abc1234", "workload": "ordinary", "count": 10,
            "phase_boundaries_monotonic_ns": {"warmup_end_ns": 1}, "phases": ["warmup", "idle", "active", "post_animation_settling"],
            "idle_seconds": 60, "observed_runtime_seconds": 67}
        normalized["frames"][0]["phase"] = "idle"
        normalized["frames"][1]["phase"] = "active"
        result = bench.aggregate({"r": normalized})["r"]["phases"]
        self.assertEqual(result["idle"]["cpu_frame_ms_p50"], 1.25)
        self.assertEqual(result["active"]["cpu_frame_ms_p50"], 2.5)
        self.assertEqual(result["idle"]["frame_count"], 1)

    def test_capture_validation_rejects_missing_metadata_or_active_phase(self):
        with self.assertRaises(ValueError): bench.validate_capture({"frames": []}, "ordinary", 10)
        valid = {"metadata": {"benchmark": {"build_revision": "abc", "workload": "ordinary", "count": 10}}, "frames": [{"phase": "idle", "cpu": 0}]}
        with self.assertRaises(ValueError): bench.validate_capture(valid, "ordinary", 10)

    def test_fresh_temp_capture_prevents_stale_reuse(self):
        with tempfile.TemporaryDirectory() as directory:
            raw = Path(directory) / "capture.json"
            raw.write_text("stale", encoding="utf-8")
            proc = Mock(returncode=0); proc.poll.return_value = 0
            def make_capture(*args, env, **kwargs):
                Path(env["RUNE_PERF_CAPTURE"]).write_text("fresh", encoding="utf-8"); return proc
            with patch.object(bench.subprocess, "Popen", side_effect=make_capture):
                code, captured, _, _, elapsed = bench.capture_workload(Path("fake"), raw, "ordinary", 10, 60)
            self.assertEqual((code, captured), (0, True))
            self.assertGreaterEqual(elapsed, 0)
            self.assertEqual(raw.read_text(encoding="utf-8"), "fresh")

if __name__ == "__main__": unittest.main()
