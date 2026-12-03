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

        self.assertEqual(capture["schema_version"], 2)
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

    def test_reads_legacy_capture_and_preserves_explicit_unavailable_values(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "legacy.json"
            source.write_text(json.dumps({
                "schema_version": 1,
                "metadata": {"private": "ignored"},
                "frames": [{"window_id": 2, "frame_id": 8, "cpu": None,
                            "layout_cpu": None, "url": "https://private.invalid"}],
            }), encoding="utf-8")
            capture = build_capture(source, None, root)

        self.assertEqual(capture["schema_version"], 2)
        self.assertIsNone(capture["frames"][0]["cpu"])
        self.assertIsNone(capture["frames"][0]["layout_cpu"])
        self.assertNotIn("url", capture["frames"][0])
        self.assertNotIn("private", json.dumps(capture))
        self.assertIsNone(capture["window_invalidation_statistics"]["2"]["total_requests"])

    def test_reads_schema_two_and_filters_nested_diagnostic_values(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "new.json"
            source.write_text(json.dumps({
                "schema_version": 2,
                "frames": [{"window_id": 2, "frame_id": 9, "t": 1000, "request_to_processing": None,
                            "animation_update": 1200,
                            "invalidation_requests": 2, "coalesced_requests": 1,
                            "layout_requests": 0, "paint_requests": 2,
                            "external_surface_requests": 0, "active_animation_tracks": 1,
                            "animation_source_association": "single_active_source",
                            "animation_sources": [
                                {"id": 2, "name": "tabs", "tracks_started": 1, "active_tracks": 1,
                                 "animation_redraw_requests_associated": 1, "tab_title": "private"},
                                {"id": 99, "name": "https://private.invalid", "active_tracks": 4},
                            ],
                            "invalidation_causes": [
                                {"reason": "pointer_input", "requests": 2},
                                {"reason": "alice-private-tab-title", "requests": 1},
                            ],
                            "presentation_classification": "late_within_refresh",
                            "title": "private tab"},
                           {"window_id": 2, "frame_id": 10, "t": 1_000_001_000,
                            "invalidation_requests": 1, "coalesced_requests": 0,
                            "layout_requests": 0, "paint_requests": 1,
                            "external_surface_requests": 0, "active_animation_tracks": 0,
                            "invalidation_causes": [{"reason": "animation", "requests": 1}]}],
            }), encoding="utf-8")
            capture = build_capture(source, None, root)

        frame = capture["frames"][0]
        self.assertIsNone(frame["request_to_processing"])
        self.assertEqual(frame["animation_update"], 1200)
        self.assertEqual(frame["animation_sources"], [{
            "id": 2, "name": "tabs", "tracks_started": 1, "active_tracks": 1,
            "animation_redraw_requests_associated": 1,
        }])
        self.assertEqual(frame["invalidation_causes"], [{"reason": "pointer_input", "requests": 2}])
        self.assertEqual(frame["presentation_classification"], "late_within_refresh")
        self.assertNotIn("private", json.dumps(capture))
        stats = capture["window_invalidation_statistics"]["2"]
        self.assertEqual(stats["total_requests"], 3)
        self.assertEqual(stats["redraw_requests_per_second"], 3.0)
        self.assertEqual(stats["frames_with_active_tracks"], 1)
        self.assertEqual(stats["frames_without_active_tracks"], 1)
        pointer = next(cause for cause in stats["causes"] if cause["reason"] == "pointer_input")
        self.assertEqual(pointer["requests"], 2)
        self.assertEqual(pointer["requests_per_second"], 2.0)

    def test_malformed_animation_sources_are_dropped_without_leaking_values(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "malformed.json"
            source.write_text(json.dumps({
                "schema_version": 2,
                "frames": [
                    {"window_id": 1, "frame_id": 1,
                     "animation_sources": {"url": "https://private.invalid"}},
                    {"window_id": 1, "frame_id": 2, "animation_sources": None},
                    {"window_id": 1, "frame_id": 3,
                     "animation_sources": [
                         {"id": [2], "name": "private-list"},
                         {"id": {"private.invalid": 2}, "name": "private-dict"},
                         {"id": True, "name": "private-bool"},
                     ]},
                ],
            }), encoding="utf-8")
            capture = build_capture(source, None, root)

        self.assertNotIn("animation_sources", capture["frames"][0])
        self.assertIsNone(capture["frames"][1]["animation_sources"])
        self.assertEqual(capture["frames"][2]["animation_sources"], [])
        self.assertNotIn("private.invalid", json.dumps(capture))
        self.assertNotIn("private-list", json.dumps(capture))
        self.assertNotIn("private-dict", json.dumps(capture))
        self.assertNotIn("private-bool", json.dumps(capture))


if __name__ == "__main__":
    unittest.main()
