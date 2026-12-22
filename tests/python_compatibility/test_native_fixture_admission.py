"""Negative controls for the installed compatibility runner's ABI admission."""

import hashlib
import os
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from tools import run_python_tests as runner


class NativeFixtureAdmissionTests(unittest.TestCase):
    def fixture(self, root):
        """Create a wheel-shaped package with synthetic, non-executable bytes."""
        prefix = root / "prefix"
        package = prefix / "python" / "kerykeion"
        package.mkdir(parents=True)
        init = package / "__init__.py"
        init.write_text("# synthetic package origin\n")
        native = package / "_native.abi3.so"
        native.write_bytes(b"synthetic ABI bytes, never loaded")
        modules = {
            "kerykeion": SimpleNamespace(__file__=str(init)),
            "kerykeion._native": SimpleNamespace(__file__=str(native)),
        }
        return prefix, native, modules

    def admit(self, prefix, modules, expected=None):
        native = Path(modules["kerykeion._native"].__file__)
        digest = hashlib.sha256(native.read_bytes()).hexdigest() if expected is None else expected
        environment = {
            "KERYKEION_TEST_INSTALLED_PREFIX": str(prefix),
            "KERYKEION_TEST_NATIVE_SHA256": digest,
        }
        with (
            patch.dict(os.environ, environment, clear=True),
            patch.object(runner.sys, "prefix", str(prefix)),
            patch.object(runner.importlib, "import_module", side_effect=modules.__getitem__),
        ):
            return runner.installed_native()

    def test_owned_prefix_python_layout_is_not_mistaken_for_a_checkout(self):
        with tempfile.TemporaryDirectory() as directory:
            prefix, native, modules = self.fixture(Path(directory))
            admitted, identity = self.admit(prefix, modules)
            self.assertIs(admitted, modules["kerykeion._native"])
            self.assertEqual(identity, {
                "prefix": str(prefix.resolve()),
                "path": str(native.resolve()),
                "sha256": hashlib.sha256(native.read_bytes()).hexdigest(),
            })

    def test_changed_native_hash_foreign_origins_and_split_package_are_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            prefix, _, modules = self.fixture(root)
            with self.assertRaises(ValueError):
                self.admit(prefix, modules, "0" * 64)
            foreign = root / "outside"
            foreign.mkdir()
            foreign_init = foreign / "__init__.py"
            foreign_init.write_text("# external origin\n")
            foreign_native = foreign / "_native.abi3.so"
            foreign_native.write_bytes(b"foreign bytes")
            split = prefix / "split"
            split.mkdir()
            split_init = split / "__init__.py"
            split_init.write_text("# separated from its native module\n")
            for package_file, native_file in (
                (foreign_init, modules["kerykeion._native"].__file__),
                (split_init, modules["kerykeion._native"].__file__),
                (foreign_init, foreign_native),
            ):
                with self.subTest(package=package_file, native=native_file), self.assertRaises(ValueError):
                    self.admit(prefix, {
                        "kerykeion": SimpleNamespace(__file__=str(package_file)),
                        "kerykeion._native": SimpleNamespace(__file__=str(native_file)),
                    })

    def test_partial_override_invalid_hash_relative_and_wrong_prefix_refuse(self):
        cases = [
            {"KERYKEION_TEST_NATIVE_SHA256": "0" * 64},
            {"KERYKEION_TEST_INSTALLED_PREFIX": "/absolute"},
        ]
        for prefix, digest in (
            ("relative", "0" * 64),
            ("/absolute", "A" * 64),
            ("/absolute", "short"),
            (str(Path(runner.sys.prefix) / "different"), "0" * 64),
        ):
            cases.append({
                "KERYKEION_TEST_INSTALLED_PREFIX": prefix,
                "KERYKEION_TEST_NATIVE_SHA256": digest,
            })
        for environment in cases:
            with (
                self.subTest(environment=environment),
                patch.dict(os.environ, environment, clear=True),
                patch.object(runner.importlib, "import_module") as loader,
            ):
                with self.assertRaises(ValueError):
                    runner.installed_native()
                loader.assert_not_called()


if __name__ == "__main__":
    unittest.main()
