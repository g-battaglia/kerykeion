"""Test the informational cross-platform digest check.

Usage: python -m unittest discover -s tools/snapshot
"""

import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from compare_platforms import compare_indexes


def row(*, exception=None, exit_code=None, **outputs):
    """Build the same digest shape as a completed snapshot index row."""
    if exit_code is not None:
        outputs["exit.json"] = hashlib.sha256(f"{exit_code}\n".encode()).hexdigest()
    return {"exception": exception, "outputs": outputs}


class PlatformComparisonTests(unittest.TestCase):
    def test_missing_platform_reports_partial_results_before_failing(self):
        script = Path(__file__).with_name("compare_platforms.py")
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            for platform in ("linux-x86_64", "macos-arm64"):
                folder = root / f"matrix-{platform}"
                folder.mkdir()
                (folder / "index-3.12.json").write_text(json.dumps({"natal": row(exit_code=0)}))
            summary = root / "summary.md"
            result = subprocess.run(
                [sys.executable, str(script), str(root), "linux-x86_64", "macos-arm64", "windows-x86_64",
                 "--python", "3.12", "--artifact-prefix", "matrix-", "--summary", str(summary)],
                capture_output=True, text=True, check=False,
            )
            self.assertEqual(result.returncode, 1, result.stderr)
            self.assertEqual(summary.read_text(), result.stdout)
            self.assertIn("macos-arm64 | None | 0", result.stdout)
            self.assertIn("windows-x86_64: missing or empty snapshot index", result.stdout)

    def test_numeric_and_failed_exception_differences_are_informational(self):
        baseline = {"number": row(**{"model.json": "old"}), "error": row(exception="builtins.ValueError")}
        candidate = {"number": row(**{"model.json": "new"}), "error": row(exception="builtins.TypeError")}
        counts, conflicts = compare_indexes(baseline, candidate)
        self.assertEqual(counts, {"model.json": 1, "exception class": 1})
        self.assertEqual(conflicts, [])

    def test_detects_success_on_only_one_platform(self):
        baseline = {"python": row(), "cli": row(exit_code=0)}
        candidate = {"python": row(exception="builtins.ValueError"), "cli": row(exit_code=4)}
        counts, conflicts = compare_indexes(baseline, candidate)
        self.assertEqual(counts, {"exit.json": 1, "exception class": 1})
        self.assertEqual([case for case, _ in conflicts], ["cli", "python"])

    def test_missing_case_and_exit_status_fail(self):
        baseline = {"python": row(), "cli": row(exit_code=0)}
        counts, conflicts = compare_indexes(baseline, {"cli": row()})
        self.assertEqual(counts, {"exit.json": 1})
        self.assertEqual([case for case, _ in conflicts], ["cli", "python"])

    def test_different_nonzero_cli_exits_are_informational(self):
        self.assertEqual(compare_indexes({"cli": row(exit_code=4)}, {"cli": row(exit_code=9)}), ({"exit.json": 1}, []))
