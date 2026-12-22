# SPDX-License-Identifier: GPL-3.0-only
import unittest

import window_pacing


def frame(at_ms, interval_ms=10, **more):
    ns = {"t": at_ms, "observed_present_interval": interval_ms, "refresh_interval": 10, "cpu": 1}
    return {**{key: int(value * 1e6) for key, value in ns.items()}, "nodes": 5, "gpu_render_pass": None, **more}


class WindowPacingTests(unittest.TestCase):
    def test_measures_only_the_last_five_seconds_of_input(self):
        frames = [frame(t, cpu=9_000_000) for t in range(0, 1000, 10)]
        frames += [frame(t) for t in range(1000, 6001, 10)]
        frames += [frame(t, cpu=9_000_000) for t in range(6010, 6501, 10)]
        row = window_pacing.summarize(frames)
        self.assertEqual((row["frames"], row["cpu_p50"], row["cpu_p95"]), (501, 1, 1))

    def test_counts_frames_left_on_screen_for_another_refresh(self):
        frames = [frame(t) for t in range(0, 6000, 10)]
        frames[200], frames[300] = frame(2000, 20), frame(3000, 14)
        row = window_pacing.summarize(frames)
        self.assertEqual((row["long"], row["interval_max"], row["refresh_ms"]), (1, 20, 10))

    def test_reports_missing_measurements_as_missing(self):
        frames = [frame(t, observed_present_interval=None) for t in range(0, 6000, 10)]
        row = window_pacing.summarize(frames)
        self.assertEqual((row["gpu_p50"], row["interval_p95"], row["long"]), (None, None, None))
        self.assertIn("error", window_pacing.summarize([]))

    def test_input_stays_in_range_and_scrolling_returns_to_the_top(self):
        self.assertEqual(sum(event["dy"] for event in window_pacing.wheel(x=1, y=1)[:240]), 0)
        self.assertEqual({200, 740}, {round(f(e["y"] for e in window_pacing.hover(1, 200, 740))) for f in (min, max)})


if __name__ == "__main__":
    unittest.main()
