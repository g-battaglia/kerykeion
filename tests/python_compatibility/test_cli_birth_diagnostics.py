"""Public factory-call diagnostics, including the legacy missing-civil owner.

Use the actual installed CLI and immutable matched Source. The omitted month
uses the constructor's current-month rule; only diagnostics and exit roles are
compared. Calculated payloads remain in memory and are not stored or asserted as
fixed vectors. This does not claim complete CLI output or numerical coverage.
"""
import os
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest

from compatibility_paths import SOURCE_PYTHON, SOURCE_ROOT, real_backend
from tools.perf import cli_matrix


class CliBirthDiagnosticTests(unittest.TestCase):
    def assert_factory_diagnostics(self, *, complete=False, factory="birth"):
        """Compare the complete LibEphemeris warning stream on both installations."""
        binary = Path(os.environ.get("KERYKEION_TEST_CLI_BINARY", Path(sys.prefix) / "bin/kerykeion"))
        expected = os.environ["KERYKEION_TEST_CLI_SHA256"]
        self.assertEqual(cli_matrix.perf.digest(binary), expected)
        methods = {
            "birth": "from_birth_data",
            "iso": "from_iso_utc_time",
            "current": "from_current_time",
        }
        argv = [
            "call", "AstrologicalSubjectFactory." + methods[factory], "-f", "json",
            "--param", "name=Birth-diagnostic",
            "--param", "lat=87.5", "--param", "lng=0", "--param", "tz_str=UTC",
            "--param", "online=false", "--param", 'active_points=["Sun"]',
            "--param", "calculate_lunar_phase=false",
        ]
        if factory == "birth":
            argv.extend(["--param", "year=2000", "--param", "day=1",
                         "--param", "hour=12", "--param", "minute=0"])
            if complete:
                argv.extend(["--param", "month=6"])
        elif factory == "iso":
            argv.extend(["--param", "iso_utc_time=2000-06-01T12:00:00Z"])
        commands = cli_matrix.commands(
            SimpleNamespace(source_python=SOURCE_PYTHON, source_root=SOURCE_ROOT, candidate_cli=binary),
            {"argv": argv, "candidate_extra": []}, {},
        )
        environment = cli_matrix.perf.isolated_environment(
            backend=real_backend(),
            leb_data_dir=Path(os.environ.get("LIBEPHEMERIS_DATA_DIR", Path.home() / ".libephemeris")),
            leb_tier="extended",
        )
        with tempfile.TemporaryDirectory(prefix="birth-diagnostic-contract-") as directory:
            reference = cli_matrix.invoke(commands["source"], environment, directory, 120)
            actual = cli_matrix.invoke(commands["candidate"], environment, directory, 120)
        diagnostics = reference.stderr
        self.assertEqual(reference.returncode, 0, "reference factory call failed")
        self.assertEqual(actual.returncode, 0, "actual installed factory call failed")
        self.assertTrue(diagnostics, "reference diagnostic precondition was not exercised")
        self.assertTrue(actual.stderr == diagnostics, "complete public diagnostic bytes differ")
        self.assertEqual(cli_matrix.perf.digest(binary), expected)

    def test_complete_civil_factory_preserves_producer_and_render_diagnostics(self):
        self.assert_factory_diagnostics(complete=True)

    def test_partial_civil_factory_preserves_producer_and_render_diagnostics(self):
        self.assert_factory_diagnostics(complete=False)

    def test_iso_factory_preserves_producer_and_render_diagnostics(self):
        self.assert_factory_diagnostics(factory="iso")

    def test_current_factory_preserves_producer_and_render_diagnostics(self):
        self.assert_factory_diagnostics(factory="current")


if __name__ == "__main__":
    unittest.main()
