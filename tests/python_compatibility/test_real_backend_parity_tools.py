"""Negative controls for transient exact-output comparison and safe receipts."""

import contextlib
from datetime import datetime, timedelta, timezone
from enum import Enum
import io
import json
from pathlib import Path
import sys
import subprocess
import unittest
from unittest.mock import patch

from pydantic import BaseModel

# Load the same standalone modules used by the isolated performance workers.
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tools/perf"))
import parity
import run as perf

ROOT = Path(__file__).resolve().parents[2]


class RealBackendParityTools(unittest.TestCase):
    def test_controller_and_workers_start_in_isolated_python(self):
        result = subprocess.run([sys.executable, "-I", "-B", parity.__file__, "--help"],
                                capture_output=True, text=True, check=False, timeout=10)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("--source-python", result.stdout)

    def test_public_representation_preserves_types_order_and_signed_zero(self):
        encode = parity.public_value
        self.assertNotEqual(encode([1, 2]), encode((1, 2)))
        self.assertNotEqual(encode({"a": 1, "b": 2}), encode({"b": 2, "a": 1}))
        self.assertNotEqual(encode(1), encode(1.0))
        self.assertNotEqual(encode(True), encode(1))
        self.assertNotEqual(encode(0.0), encode(-0.0))
        self.assertEqual(encode(datetime(2000, 1, 1, tzinfo=timezone.utc)),
                         {"datetime": "2000-01-01T00:00:00+00:00"})
        self.assertEqual(encode(timedelta(days=-1, seconds=2, microseconds=3)),
                         {"timedelta": [-1, 2, 3], "wire": "-PT23H59M57.999997S"})

    def test_model_field_sets_and_enum_classes_are_observable(self):
        class Model(BaseModel):
            value: int = 1
        class Choice(str, Enum):
            VALUE = "value"
        self.assertNotEqual(parity.public_value(Model()), parity.public_value(Model(value=1)))
        self.assertNotEqual(parity.public_value(Choice.VALUE), parity.public_value("value"))
        with self.assertRaisesRegex(TypeError, "undeclared"):
            parity.public_value(object())

    def test_worker_configuration_uses_the_same_script_and_data_selection(self):
        args = perf.parser().parse_args(["--source-root", "/source", "--source-python", "/python",
                                        "--leb-data-dir", "/selected/data", "--leb-tier", "extended"])
        case = perf.load_manifest(perf.MANIFEST)["cases"][0]
        command = parity.child_command(args, case, "source")
        self.assertEqual(command[3], str(Path(parity.__file__).resolve()))
        self.assertIn("--parity-worker-case", command)
        self.assertEqual(command[command.index("--leb-data-dir") + 1], "/selected/data")

    def test_comparison_report_never_carries_a_result_or_svg_golden(self):
        args = perf.parser().parse_args(["--source-root", str(ROOT), "--source-python", "/source",
                                        "--candidate-python", "/candidate", "--case", "subject.modern"])
        sentinel = "private transient output"
        left = {"identity": {}, "value": sentinel}
        right = {"identity": {}, "value": sentinel + " changed"}
        with patch.object(perf, "source_admission"), \
             patch.object(perf, "worker_response", side_effect=[left, right]), \
             contextlib.redirect_stderr(io.StringIO()):
            report = parity.compare(args)
        self.assertFalse(report["passed"])
        self.assertEqual(report["selected_cases"], 1)
        self.assertNotIn(sentinel, json.dumps(report))
        self.assertNotIn("value", report["rows"][0])


if __name__ == "__main__":
    unittest.main()
