"""Native coverage and documented motion sampling callbacks."""

import importlib
from pathlib import Path
import sys
import unittest

from kerykeion import _native

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tools/perf"))
from python_calls import NativeCallCounter

motion = importlib.import_module("kerykeion.motion.state")


class TypedMotionBoundary(unittest.TestCase):
    def test_builtin_classification_has_native_coverage_and_no_python_work(self):
        with NativeCallCounter(_native) as counter:
            result = counter.call(motion.classify_motion_state, "Mercury", -0.5)
        self.assertEqual(result, "retrograde")
        report = counter.result()
        self.assertTrue(report["coverage_passed"])
        self.assertEqual(report["violation_count"], 0, report["violations"])

    def test_only_the_documented_callback_runs_and_its_error_propagates(self):
        def sample(offset):
            return -0.1

        with NativeCallCounter(_native, extension_callbacks=(sample,)) as counter:
            result = counter.call(
                motion.classify_motion_state, "Mercury", 0.05, speed_sampler=sample
            )
        self.assertEqual(result, "stationary_retrograde")
        self.assertEqual(counter.result()["violation_count"], 0)
        error = RuntimeError("sampling failed")

        def fail(offset):
            raise error

        with self.assertRaises(RuntimeError) as caught:
            motion.classify_motion_state("Mercury", 0.05, speed_sampler=fail)
        self.assertIs(caught.exception, error)
        self.assertEqual(
            motion.classify_motion_state("Mercury", -0.5, speed_sampler=fail),
            "retrograde",
        )


if __name__ == "__main__":
    unittest.main()
