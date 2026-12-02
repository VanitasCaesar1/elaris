import json
import tempfile
import unittest
from pathlib import Path

from frame_capture import build_capture, percentile


class FrameCaptureTests(unittest.TestCase):
    def test_capture_filters_sensitive_fields_and_aggregates_durations(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "frames.jsonl"
            source.write_text(
                json.dumps({"t": 10, "total": 8_000_000, "layout": 2_000_000,
                            "layout_cpu": 750_000,
                            "url": "https://private.invalid", "asked": ["/Users/alice/file.rs:1"]})
                + "\n"
                + json.dumps({"end": True, "frames": 1, "footprint": 123})
                + "\n",
                encoding="utf-8",
            )
            capture = build_capture(source, "Metal", root)

        self.assertEqual(capture["schema_version"], 1)
        self.assertEqual(len(capture["frames"]), 1)
        self.assertNotIn("url", capture["frames"][0])
        self.assertNotIn("asked", capture["frames"][0])
        self.assertEqual(capture["aggregates"]["total_ms"]["mean"], 8.0)
        self.assertEqual(capture["aggregates"]["layout_cpu_ms"]["mean"], 0.75)
        self.assertIsNone(capture["aggregates"]["paint_ms"]["p95"])

    def test_percentile_uses_nearest_rank(self):
        self.assertEqual(percentile([float(n) for n in range(1, 101)], 0.95), 95.0)

    def test_empty_capture_has_explicit_missing_samples(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "empty.jsonl"
            source.write_text("", encoding="utf-8")
            capture = build_capture(source, None, Path(tmp))

        self.assertEqual(capture["frames"], [])
        self.assertEqual(capture["aggregates"]["total_ms"]["sample_count"], 0)
        self.assertIsNone(capture["aggregates"]["total_ms"]["mean"])


if __name__ == "__main__":
    unittest.main()
