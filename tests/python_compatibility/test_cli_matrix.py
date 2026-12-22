"""Controls for output admission and the broad offline CLI benchmark matrix."""
from __future__ import annotations

import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("cli_matrix", ROOT / "tools/perf/cli_matrix.py")
MATRIX = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MATRIX)


class CliMatrixControls(unittest.TestCase):
    def test_cases_are_unique_and_cover_all_calculation_families(self):
        rows = MATRIX.cases()
        self.assertGreaterEqual(len(rows), 70)
        self.assertEqual(len(rows), len({row["id"] for row in rows}))
        self.assertEqual({row["family"] for row in rows},
                         {"natal", "rendering", "charts", "analysis", "techniques",
                          "sky", "series", "discovery", "dispatch"})
        self.assertTrue(all("--online" not in row["argv"] for row in rows))
        self.assertTrue(all(row["format"] in {"json", "text", "xml", "svg"} for row in rows))

    def test_v1_difference_is_explicit_and_confined_to_scoring(self):
        changed = [row for row in MATRIX.cases() if row["candidate_extra"]]
        self.assertEqual([row["id"] for row in changed],
                         ["synastry.json", "synastry.svg", "relationship.v1"])
        for row in changed:
            self.assertEqual(row["candidate_extra"], ["--score-version", "v1"])
            self.assertNotIn("--score-version", row["argv"])

    def test_synthetic_profile_roundtrip_and_commands(self):
        with tempfile.TemporaryDirectory() as directory:
            profiles = MATRIX.profile_files(Path(directory))
            for name, path in profiles.items():
                document = json.loads(Path(path).read_text())
                self.assertEqual(document["input"], MATRIX.PROFILES[name])
                self.assertFalse(document["input"]["online"])
            args = MATRIX.parser().parse_args(["--source-python", "/python",
                                                "--source-root", "/source",
                                                "--candidate-cli", "/rust"])
            for row in MATRIX.cases():
                pair = MATRIX.commands(args, row, profiles)
                source_argv = json.loads(pair["source"][-1])
                self.assertEqual(pair["candidate"][1:], source_argv + row["candidate_extra"])
                self.assertNotIn("{first}", source_argv)
                self.assertNotIn("{second}", source_argv)

    def test_json_comparison_preserves_types_order_and_signed_zero(self):
        for left, right in [(1, 1.0), (False, 0), (0.0, -0.0),
                            ({"a": 1, "b": 2}, {"b": 2, "a": 1}),
                            ([1], [1, 2]), ({"x": None}, {})]:
            with self.subTest(left=left, right=right):
                self.assertIsNotNone(MATRIX.first_difference(left, right))
        self.assertIsNone(MATRIX.first_difference({"a": [1.0, None, True]}, {"a": [1.0, None, True]}))

    def test_json_whitespace_is_not_a_value_change(self):
        left = subprocess.CompletedProcess([], 0, b'{"a":1}', b'')
        right = subprocess.CompletedProcess([], 0, b'{\n  "a": 1\n}', b'')
        self.assertIsNone(MATRIX.output_difference(left, right, "json"))
        self.assertEqual(MATRIX.output_difference(left, right, "text"), "stdout")

    def test_failures_and_diagnostics_never_pass(self):
        good = subprocess.CompletedProcess([], 0, b'{}', b'')
        for result, reason in [(subprocess.CompletedProcess([], 1, b'{}', b''), "exit"),
                               (subprocess.CompletedProcess([], 0, b'{}', b'warning'), "stderr"),
                               (subprocess.CompletedProcess([], 0, b'not json', b''), "invalid_json")]:
            self.assertEqual(MATRIX.output_difference(good, result, "json"), reason)

    def test_only_exact_leading_swiss_import_notice_is_out_of_scope(self):
        notice = MATRIX.SOURCE_SWISS_IMPORT_NOTICE
        good = subprocess.CompletedProcess([], 0, b'{}', b'')
        source = subprocess.CompletedProcess([], 0, b'{}', notice)
        self.assertIsNone(MATRIX.output_difference(source, good, "json", "swisseph"))
        self.assertEqual(MATRIX.output_difference(source, good, "json", "libephemeris"), "stderr")
        for diagnostic in (notice + b'warning', b'warning' + notice, notice + notice,
                           notice.replace(b'pyswisseph', b'other-engine')):
            source.stderr = diagnostic
            self.assertEqual(MATRIX.output_difference(source, good, "json", "swisseph"), "stderr")

    def test_return_and_dignity_rows_use_valid_cli_contract(self):
        for row in MATRIX.cases():
            self.assertNotIn("--return-type", row["argv"])
            if row["id"].startswith(("solar_return.", "lunar_return.")):
                self.assertIn("--type", row["argv"])
            if row["id"] == "transits.dignities":
                self.assertIn("--include-subjects", row["argv"])
                self.assertIn("--calculate-dignities", row["argv"])

    def test_identity_changes_when_workload_changes(self):
        original = MATRIX.matrix_digest()
        with patch.object(MATRIX, "cases", return_value=[{"id": "different"}]):
            self.assertNotEqual(original, MATRIX.matrix_digest())

    def test_existing_receipt_cannot_be_overwritten(self):
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "receipt.json"
            output.write_text("preserve me")
            args = MATRIX.parser().parse_args(["--output", str(output)])
            with self.assertRaisesRegex(ValueError, "replace"):
                MATRIX.run(args)
            self.assertEqual(output.read_text(), "preserve me")

    def test_timing_requires_correctness_and_idle_admission(self):
        with tempfile.TemporaryDirectory() as directory:
            args = MATRIX.parser().parse_args(["--phase", "timing", "--output", str(Path(directory) / "new.json")])
            with self.assertRaisesRegex(ValueError, "preflight"):
                MATRIX.run(args)

    def test_failed_preflight_cannot_start_timing_workers(self):
        row = MATRIX.cases()[0]
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            preflight = root / "preflight.json"
            preflight.write_text(json.dumps({"identity": {}, "phase": "preflight", "complete": True,
                                            "rows": [{"case": row["id"], "passed": False}]}))
            args = MATRIX.parser().parse_args([
                "--phase", "timing", "--idle-confirmed", "--preflight", str(preflight),
                "--output", str(root / "timing.json"), "--backend", "libephemeris",
                "--source-python", "/python", "--source-root", "/source",
                "--candidate-cli", "/rust", "--case", row["id"],
            ])
            with patch.object(MATRIX, "admit", return_value={}), \
                 patch.object(MATRIX.perf, "source_admission"), \
                 patch.object(MATRIX.perf, "admit_binary"), \
                 patch.object(MATRIX.perf, "parse_child") as child:
                self.assertEqual(MATRIX.run(args), 1)
                child.assert_not_called()
            report = json.loads(args.output.read_text())
            self.assertTrue(report["complete"])
            self.assertFalse(report["passed"])
            self.assertEqual(report["rows"][0]["status"], "not_measured_failed_preflight")

    def test_incomplete_preflight_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            preflight = root / "preflight.json"
            preflight.write_text(json.dumps({"identity": {}, "phase": "preflight", "complete": False}))
            args = MATRIX.parser().parse_args([
                "--phase", "timing", "--idle-confirmed", "--preflight", str(preflight),
                "--output", str(root / "timing.json"),
            ])
            with patch.object(MATRIX, "admit", return_value={}), self.assertRaisesRegex(ValueError, "incomplete"):
                MATRIX.run(args)
            self.assertFalse(args.output.exists())

    def test_probe_timeout_is_not_success(self):
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaises(subprocess.TimeoutExpired):
                MATRIX.invoke([sys.executable, "-c", "import time; time.sleep(10)"],
                              dict(MATRIX.os.environ), directory, 0.05)


if __name__ == "__main__":
    unittest.main()
