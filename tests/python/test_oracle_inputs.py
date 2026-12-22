"""Distinguish optional oracle absence from a broken explicit input."""

import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import oracle_inputs


class OracleInputTests(unittest.TestCase):
    def test_unavailable_defaults_skip_with_the_fixture_role(self):
        with (
            tempfile.TemporaryDirectory() as work,
            patch.dict(os.environ, {}, clear=True),
            patch.object(oracle_inputs, "ORACLE", Path(work) / "oracle"),
            patch.object(oracle_inputs, "ROOT", Path(work) / "checkout"),
        ):
            for read, label in (
                (oracle_inputs.oracle_source, "oracle source unavailable"),
                (oracle_inputs.oracle_python, "oracle interpreter unavailable"),
                (oracle_inputs.oracle_repository, "Git repository unavailable"),
            ):
                with self.subTest(read=read.__name__), self.assertRaisesRegex(unittest.SkipTest, label):
                    read()

    def test_configured_missing_inputs_fail(self):
        with tempfile.TemporaryDirectory() as work:
            missing = str(Path(work) / "missing")
            for variable, read in (
                ("KERYKEION_SOURCE_ROOT", oracle_inputs.oracle_source),
                ("KERYKEION_SOURCE_PYTHON", oracle_inputs.oracle_python),
                ("KERYKEION_SOURCE_REPOSITORY", oracle_inputs.oracle_repository),
            ):
                with self.subTest(variable=variable), patch.dict(os.environ, {variable: missing}):
                    with self.assertRaises(FileNotFoundError):
                        read()

    def test_configured_empty_or_wrong_kind_fails(self):
        with tempfile.TemporaryDirectory() as work:
            with patch.dict(os.environ, {"KERYKEION_SOURCE_PYTHON": ""}):
                with self.assertRaisesRegex(ValueError, "must not be empty"):
                    oracle_inputs.oracle_python()
            with patch.dict(os.environ, {"KERYKEION_SOURCE_PYTHON": work}):
                with self.assertRaisesRegex(ValueError, "must be a regular file"):
                    oracle_inputs.oracle_python()
