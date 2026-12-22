"""Essential current motion-classifier and callback contract."""

import ast
import importlib
import subprocess
import unittest
from unittest.mock import patch

import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import SOURCE_REPOSITORY


class NativeMotion(unittest.TestCase):
    def test_source_decision_tree_and_sampler_match(self):
        module = importlib.import_module("kerykeion.motion.state")
        text = subprocess.check_output(
            [
                "git",
                "-C",
                str(SOURCE_REPOSITORY),
                "show",
                "f7608a1dee404afc16a440e4bf565eeeec46bcbd:kerykeion/motion/state.py",
            ],
            text=True,
        )
        node = next(
            n
            for n in ast.parse(text).body
            if isinstance(n, ast.FunctionDef) and n.name == "classify_motion_state"
        )
        ns = {**vars(module)}
        exec(
            compile(
                ast.fix_missing_locations(
                    ast.Module(
                        body=[
                            ast.ImportFrom(
                                module="__future__",
                                names=[ast.alias(name="annotations")],
                                level=0,
                            ),
                            node,
                        ],
                        type_ignores=[],
                    )
                ),
                "<source-motion>",
                "exec",
            ),
            ns,
        )
        for name, speed in [
            ("Mercury", None),
            ("Unknown", 1.0),
            ("Mercury", -0.5),
            ("Mercury", 0.05),
            ("Venus", 0.5),
            ("Moon", 14.5),
            ("Moon", 20.0),
        ]:
            for later in (None, -0.1, 0.1):
                actual_calls = []
                expected_calls = []

                def actual(delta):
                    actual_calls.append(delta)
                    return later

                def expected(delta):
                    expected_calls.append(delta)
                    return later

                self.assertEqual(
                    module.classify_motion_state(name, speed, speed_sampler=actual),
                    ns["classify_motion_state"](name, speed, speed_sampler=expected),
                )
                self.assertEqual(actual_calls, expected_calls)
        def sample(speed, enabled):
            offsets = []

            def sampler(offset):
                offsets.append(offset)
                return -0.1

            state = module.classify_motion_state(
                "Mercury", speed, speed_sampler=sampler if enabled else None,
            )
            return state, offsets

        cases = [(-0.5, False), (-0.05, False), (-0.5, True), (-0.05, True)]
        built_in = {case: sample(*case) for case in cases}
        with (patch.object(module, "SLOW_FRACTION", 4.0),
              patch.object(module, "FAST_FRACTION", 5.0),
              patch.object(module, "STATION_TREND_DELTA_DAYS", 2.5)):
            self.assertEqual({case: sample(*case) for case in cases}, built_in)
        with (patch.dict(module.MEAN_DAILY_MOTION_DEGREES, {"Mercury": 2.0}),
              patch.object(module, "STATIONARY_FRACTION", 0.1)):
            for mean in (2.0, 2, True, 20.0, 0.0, -1.0):
                module.MEAN_DAILY_MOTION_DEGREES["Mercury"] = mean
                self.assertEqual({case: sample(*case) for case in cases}, built_in)
            del module.MEAN_DAILY_MOTION_DEGREES["Mercury"]
            self.assertEqual({case: sample(*case) for case in cases}, built_in)

        error = RuntimeError("public sampling failure")

        def fail(offset):
            raise error

        for classify in (module.classify_motion_state, ns["classify_motion_state"]):
            self.assertEqual(classify("Mercury", -0.5, speed_sampler=fail), "retrograde")
            with self.assertRaises(RuntimeError) as caught:
                classify("Mercury", -0.05, speed_sampler=fail)
            self.assertIs(caught.exception, error)
        marker = object()
        with patch.object(module._native, "motion_policy", return_value=marker):
            self.assertIs(module.classify_motion_state(object(), object()), marker)
            with self.assertRaises(TypeError):
                ns["classify_motion_state"]("Mercury", object())


if __name__ == "__main__":
    unittest.main()
