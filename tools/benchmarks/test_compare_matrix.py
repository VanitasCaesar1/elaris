# SPDX-License-Identifier: GPL-3.0-only
import json
import unittest

import compare_matrix


def run(update, pixels="aa", passes=1, **more):
    line = {"workload": "hover", "pixels": pixels, "metrics": {"update": update, "passes": passes, **more}}
    return compare_matrix.parse("adapter line\n" + json.dumps(line) + "\n")


class CompareMatrixTests(unittest.TestCase):
    def test_marks_only_changes_larger_than_the_spread_between_runs(self):
        noisy, problems = compare_matrix.compare([run(100), run(110)], [run(104), run(112)])
        self.assertEqual([row[1:] for row in noisy], [("update", 105, 108, 3 / 105, False), ("passes", 1, 1, 0, False)])
        self.assertEqual(problems, [])
        clear, _ = compare_matrix.compare([run(100), run(101)], [run(80, passes=0), run(81, passes=0)])
        self.assertEqual([row[5] for row in clear], [True, True])

    def test_a_count_needs_no_minimum_change(self):
        rows, _ = compare_matrix.compare([run(1000, draws=288, blits=0)], [run(1009, draws=290, blits=1)])
        self.assertEqual({row[1] for row in rows if row[5]}, {"draws", "blits"})

    def test_milliseconds_need_enough_rounds(self):
        def marked(rounds):
            rows, _ = compare_matrix.compare([run(1, gpu_ms=2.0)] * rounds, [run(1, gpu_ms=1.0)] * rounds)
            return [row[5] for row in rows if row[1] == "gpu_ms"]

        self.assertEqual((marked(2), marked(5)), ([False], [True]))

    def test_reports_changed_and_unstable_pixels(self):
        _, problems = compare_matrix.compare([run(1), run(1)], [run(1, "bb"), run(1, "cc")])
        self.assertEqual(problems, ["hover: pixels differ between runs of after", "hover: pixels differ between the builds"])

    def test_reports_a_workload_only_one_build_has(self):
        both = {**run(1), **{"scroll": ("aa", {"update": 1})}}
        self.assertEqual(compare_matrix.compare([run(1)], [both])[1], ["scroll: only in after"])
        self.assertEqual(compare_matrix.compare([both], [run(1)])[1], ["scroll: only in before"])

    def test_alternates_which_build_runs_first(self):
        self.assertEqual(compare_matrix.order(3), [0, 1, 1, 0, 0, 1])


if __name__ == "__main__":
    unittest.main()
