"""Exercise exact comparison without building a wheel or CLI.

Usage: python -m unittest discover -s tools/snapshot -p 'test_*.py'
"""

import hashlib
import json
import tempfile
import unittest
from pathlib import Path

from compare import differences, first_difference


class ComparisonTests(unittest.TestCase):
    def test_float_comparison_has_no_tolerance_and_preserves_signed_zero(self):
        self.assertIn("$['angle']", first_difference({"angle": 1.0}, {"angle": 1.0000000000000002}))
        self.assertIsNotNone(first_difference(-0.0, 0.0))
        self.assertIsNotNone(first_difference(1, 1.0))
        self.assertIsNone(first_difference({"angle": [1.0]}, {"angle": [1.0]}))

    def test_mapping_order_and_serialization_are_part_of_the_snapshot(self):
        self.assertEqual(first_difference({"x": 1, "y": 2}, {"y": 2, "x": 1}), "$: key order differs")
        with tempfile.TemporaryDirectory() as work:
            baseline = self.snapshot(Path(work) / "old", b'{"x":1}')
            candidate = self.snapshot(Path(work) / "new", b'{"x": 1}')
            self.assertEqual(list(differences(baseline, candidate)), [("case/model.json", "JSON serialization differs")])

    def test_messages_and_exception_types_have_separate_diff_paths(self):
        with tempfile.TemporaryDirectory() as work:
            baseline = self.snapshot(Path(work) / "old", b"{}", "builtins.ValueError", "first")
            candidate = self.snapshot(Path(work) / "new", b"{}", "builtins.TypeError", "second")
            self.assertEqual([path for path, _ in differences(baseline, candidate)], ["case/exception", "case/message"])

    def test_matching_indexes_do_not_hide_tampered_output(self):
        with tempfile.TemporaryDirectory() as work:
            baseline = self.snapshot(Path(work) / "old", b"{}")
            candidate = self.snapshot(Path(work) / "new", b"{}")
            (candidate / "case/model.json").write_bytes(b"null")
            with self.assertRaisesRegex(ValueError, "does not match index"):
                list(differences(baseline, candidate))

    @staticmethod
    def snapshot(root: Path, payload: bytes, exception=None, message=None):
        directory = root / "case"
        directory.mkdir(parents=True)
        (directory / "model.json").write_bytes(payload)
        digest = hashlib.sha256(payload).hexdigest()
        (root / "index.json").write_text(json.dumps({"case": {"exception": exception, "outputs": {"model.json": digest}}}))
        (root / "messages.json").write_text(json.dumps({} if message is None else {"case": message}))
        return root
