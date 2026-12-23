# SPDX-License-Identifier: GPL-3.0-only
import contextlib
import io
import json
import os
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

import window_pacing

MS = 1_000_000


def frame(at_ms, interval_ms=10, **more):
    ns = {"t": at_ms, "observed_present_interval": interval_ms, "refresh_interval": 10, "cpu": 1}
    return {**{key: int(value * MS) for key, value in ns.items()}, "nodes": 5, "gpu_render_pass": None, **more}


def shown(at_ms, behind_ms=0, **more):
    """A frame drawn for 14 ms after it started, that was on screen `behind_ms` later than that."""
    return frame(at_ms, presented=int((at_ms + 14 + behind_ms) * MS), presentation_offset_ns=int(behind_ms * MS), request_to_processing=5 * MS, **more)


class WindowPacingTests(unittest.TestCase):
    def test_measures_only_the_last_five_seconds_of_input(self):
        frames = [frame(t, cpu=9 * MS) for t in range(0, 1000, 10)]
        frames += [frame(t) for t in range(1000, 6001, 10)]
        frames += [frame(t, cpu=9 * MS) for t in range(6010, 6501, 10)]
        row = window_pacing.summarize(frames)
        self.assertEqual((row["frames"], row["seconds"], row["cpu_p50"], row["cpu_p95"], row["cpu_max"]), (501, 5, 1, 1, 1))

    def test_counts_frames_left_on_screen_for_another_refresh(self):
        frames = [frame(t) for t in range(0, 6000, 10)]
        frames[200], frames[300] = frame(2000, 20), frame(3000, 14)
        row = window_pacing.summarize(frames)
        self.assertEqual((row["long"], row["interval_max"], row["refresh_ms"]), (1, 20, 10))

    def test_tells_how_long_frames_take_to_the_screen_and_how_many_come_a_refresh_late(self):
        # A window that falls a refresh behind and stays there for a second, and once for a frame.
        behind = lambda t: 10 if 2000 <= t < 3000 or t == 4000 else 0.2
        row = window_pacing.summarize([shown(t, behind(t)) for t in range(0, 6000, 10)])
        self.assertEqual((row["screen_p50"], row["screen_p95"], row["response_p50"]), (14.2, 24, 19.2))
        self.assertAlmostEqual(row["late"], 101 / 501)
        self.assertEqual(row["late_seconds"], 1)

    def test_tells_how_much_of_the_window_a_frame_draws_and_why_all_of_it(self):
        part = {"window_pixels": [200, 100], "scale": 2.0, "redraw_pixels": 500, "whole": None}
        frames = [frame(t, **part) for t in range(0, 6000, 10)]
        for i in range(200, 210):
            frames[i] |= {"redraw_pixels": None, "whole": "layer"}
        row = window_pacing.summarize(frames)
        self.assertEqual((row["window"], row["scale"], row["drawn_p50"], row["whole"]), ([200, 100], 2.0, 0.025, {"layer": 10}))

    def test_reports_missing_measurements_as_missing(self):
        row = window_pacing.summarize([frame(t, observed_present_interval=None) for t in range(0, 6000, 10)])
        for field in ("gpu_p50", "interval_p95", "long", "screen_p50", "late", "late_seconds", "window"):
            self.assertIsNone(row[field], field)
        self.assertIn("does not say", row["note"])
        self.assertNotIn("drawn_p50", row)
        self.assertIn("error", window_pacing.summarize([]))

    def test_refuses_a_run_whose_window_stopped_drawing(self):
        self.assertIn("covered", window_pacing.summarize([frame(t) for t in range(0, 3000, 10)])["error"])
        # At 240 Hz the app's history is shorter than five seconds.
        fast = [frame(t * 1000 / 240) for t in range(window_pacing.HISTORY)]
        self.assertNotIn("error", window_pacing.summarize(fast))

    def test_counts_what_an_idle_window_draws_once_it_settled(self):
        start = [frame(t) for t in range(0, 900, 10)]
        self.assertEqual(window_pacing.summarize_idle(start), {"idle_frames": 0})
        blinks = [frame(t) for t in range(1000, 40_000, 500)]
        self.assertEqual(window_pacing.summarize_idle(start + blinks), {"idle_frames": 59})
        busy = [frame(t) for t in range(0, 40_000, 10)][-window_pacing.HISTORY:]
        self.assertEqual(window_pacing.summarize_idle(busy), {"idle_frames": window_pacing.HISTORY})

    def test_input_stays_in_range_and_scrolling_returns_to_the_top(self):
        self.assertEqual(sum(event["dy"] for event in window_pacing.wheel(x=1, y=1)[:240]), 0)
        self.assertEqual({200, 740}, {round(f(e["y"] for e in window_pacing.hover(1, 200, 740))) for f in (min, max)})

    def test_reads_the_cpu_time_of_a_running_process(self):
        before = window_pacing.cpu_seconds(os.getpid())
        until = time.process_time() + 0.05
        while time.process_time() < until:
            pass
        self.assertTrue(0.03 <= window_pacing.cpu_seconds(os.getpid()) - before < 1)

    def test_works_the_table_out_of_saved_captures(self):
        with tempfile.TemporaryDirectory() as folder:
            out, results = Path(folder), []
            for run, behind in enumerate((0, 10, 0)):
                capture = {"metadata": {"build_revision": "abc"}, "frames": [shown(t, behind) for t in range(0, 6000, 10)]}
                (out / f"tabs-scroll-main-{run}").mkdir()
                (out / f"tabs-scroll-main-{run}/capture.json").write_text(json.dumps(capture))
                results.append({"scene": "tabs-scroll", "build": "main", "run": run, "process_cpu": 0.12})
            (out / "results.json").write_text(json.dumps(results))
            printed = io.StringIO()
            with mock.patch("sys.argv", ["window_pacing.py", folder, "--again"]), contextlib.redirect_stdout(printed):
                with self.assertRaises(SystemExit) as end:
                    window_pacing.main()
            self.assertFalse(end.exception.code)
            row = next(line for line in printed.getvalue().splitlines() if line.startswith("| tabs-scroll"))
            self.assertEqual(row.split(" | ")[1:7], ["main", "1.00", "1.00", "–", "14.0 (14.0–24.0)", "0% (0%–100%)"])
            self.assertIn("12.0%", row)
            self.assertEqual(json.loads((out / "results.json").read_text())[1]["revision"], "abc")


if __name__ == "__main__":
    unittest.main()
