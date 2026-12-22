"""Explicit source-precedence/cumulative LEB setup through an installed wheel.

--leb-file supplies an existing core image; Base/Medium files stay untouched.
Finite requirements: tier/path precedence, source default Medium, cumulative
versus single-tier selection, pinned mode, atomic failures and frozen environment
across close/reopen. Each test begins with an explicit native LEB file.
"""

import argparse
import importlib.abc
import inspect
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """No Python executor is permitted on the native side."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory, _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE  # noqa: E402
from failures import expect_public_failure  # noqa: E402

LEB_FILE = DEFAULT_LEB_FILE
ENV_KEYS = ("LIBEPHEMERIS_PRECISION", "LIBEPHEMERIS_DATA_DIR", "KERYKEION_LEB_CONFIG")
BIRTH = dict(name="Setup contract", year=2023, month=6, day=15,
             hour=14, minute=30, lng=12.5, lat=41.9,
             tz_str="Europe/Rome", online=False,
             active_points=["Sun", "Moon", "Chiron"])


class PublicOwnerDeclarations(unittest.TestCase):
    def test_lifecycle_signatures_and_documented_resource_contract(self):
        expected = (
            ("select_swiss", "()", "reopen lazily"),
            ("select_analytical", "()", "clears any closed state"),
            ("select_leb", "(path, cache_bytes=None)", "failure leaves the previous selection untouched"),
            ("select_leb_directory", "(directory, precision_tier='base', cache_bytes=None)",
             "Cache bytes apply per image"),
            ("select_leb_setup", "(directory=None, precision_tier=None, toml_file=None, cache_bytes=None, *, cumulative=True)",
             "reopen reuses it without recapturing environment"),
            ("close", "()", "later use fails until"),
            ("reopen", "()", "failed binds stay closed"),
        )
        for name, signature, phrase in expected:
            with self.subTest(name=name):
                method = getattr(backend.ephe, name)
                self.assertEqual(str(inspect.signature(method)), signature)
                self.assertIn(phrase, method.__doc__)


class PublicLebSetupTests(unittest.TestCase):
    """Existing adapter resolution, same native executor and checked lifecycle."""

    def setUp(self):
        backend.ephe.select_leb(LEB_FILE)
        self.environment = patch.dict(os.environ)
        self.environment.start()
        self.addCleanup(self.environment.stop)
        for key in ENV_KEYS:
            os.environ.pop(key, None)

    def tearDown(self):
        backend.ephe.select_leb(LEB_FILE)

    def test_programmatic_tier_and_directory_win_env_and_toml(self):
        with tempfile.TemporaryDirectory() as temporary:
            toml = Path(temporary) / "config.toml"
            toml.write_text('precision = "medium"\n')
            os.environ["LIBEPHEMERIS_PRECISION"] = "extended"
            os.environ["LIBEPHEMERIS_DATA_DIR"] = str(Path(temporary) / "missing")
            backend.ephe.select_leb_setup(LEB_FILE.parent, "base", toml, 0)
            self.assertEqual(backend.ephe.get_precision_tier(), "base")
            self.assertEqual(backend.ephe.data_identity()["data_path"], str(LEB_FILE.parent))
            self.assertIsNotNone(AstrologicalSubjectFactory.from_birth_data(**BIRTH).chiron)

    def test_normalized_environment_tier_and_data_root_win_toml(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "leb").symlink_to(LEB_FILE.parent, target_is_directory=True)
            toml = root / "config.toml"
            toml.write_text('precision = "medium"\n')
            os.environ["LIBEPHEMERIS_PRECISION"] = "  BaSe  "
            os.environ["LIBEPHEMERIS_DATA_DIR"] = str(root)
            os.environ["KERYKEION_LEB_CONFIG"] = str(toml)
            backend.ephe.select_leb_setup(cache_bytes=0)
            self.assertEqual(backend.ephe.get_precision_tier(), "base")
            self.assertEqual(backend.ephe.data_identity()["data_path"], str(root / "leb"))
            self.assertIsNotNone(AstrologicalSubjectFactory.from_birth_data(**BIRTH).chiron)

    def test_explicit_bad_directory_refuses_but_missing_env_path_falls_through(self):
        backend.ephe.select_leb_setup(LEB_FILE.parent, "base", cache_bytes=0)
        identity = backend.ephe.data_identity()
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / ".libephemeris").mkdir()
            (root / ".libephemeris/leb").symlink_to(LEB_FILE.parent, target_is_directory=True)
            os.environ["LIBEPHEMERIS_DATA_DIR"] = str(root / "missing-env")
            os.environ["HOME"] = str(root)
            empty = root / "existing-but-empty"
            empty.mkdir()
            for invalid in (root / "absent-explicit", empty):
                with self.subTest(missing_directory=not invalid.is_dir()):
                    with self.assertRaises(_native.NativeCalculationError):
                        backend.ephe.select_leb_setup(invalid, "base", cache_bytes=0)
                    self.assertEqual(backend.ephe.data_identity(), identity)
            backend.ephe.select_leb_setup(precision_tier="base", cache_bytes=0)
            self.assertEqual(backend.ephe.data_identity()["data_path"], str(root / ".libephemeris/leb"))

    def test_invalid_environment_tier_falls_through_to_toml(self):
        with tempfile.TemporaryDirectory() as temporary:
            toml = Path(temporary) / "config.toml"
            toml.write_text("precision = ' BASE ' # exact supported source key\n")
            os.environ["LIBEPHEMERIS_PRECISION"] = "unknown"
            backend.ephe.select_leb_setup(LEB_FILE.parent, toml_file=toml, cache_bytes=0)
            self.assertEqual(backend.ephe.get_precision_tier(), "base")

    def test_default_medium_is_cumulative_but_single_tier_is_explicit(self):
        backend.ephe.select_leb_setup(LEB_FILE.parent, cache_bytes=1024)
        self.assertEqual(backend.ephe.get_precision_tier(), "medium")
        cumulative_files = backend.ephe.get_leb_inventory()["files"]
        self.assertEqual(len(cumulative_files), 8)
        cumulative = AstrologicalSubjectFactory.from_birth_data(**BIRTH)
        backend.ephe.select_leb_directory(LEB_FILE.parent, "base", 0)
        base = AstrologicalSubjectFactory.from_birth_data(**BIRTH)
        for name in ("sun", "moon", "chiron"):
            self.assertTrue(getattr(cumulative, name).abs_pos == getattr(base, name).abs_pos,
                            f"{name}: source Base-first priority differs")
        backend.ephe.select_leb_setup(LEB_FILE.parent, "medium", cache_bytes=1024, cumulative=False)
        self.assertEqual(backend.ephe.get_precision_tier(), "medium")
        single_files = backend.ephe.get_leb_inventory()["files"]
        self.assertEqual(len(single_files), 4)
        self.assertEqual(
            [path for path in cumulative_files if Path(path).name.startswith("medium_")],
            single_files,
        )

    def test_home_default_path_and_analytical_default_remain_explicit(self):
        self.assertEqual(backend.ephe.data_identity()["data_path"], str(LEB_FILE))
        with tempfile.TemporaryDirectory() as temporary:
            home = Path(temporary)
            (home / ".libephemeris").mkdir()
            (home / ".libephemeris" / "leb").symlink_to(LEB_FILE.parent, target_is_directory=True)
            os.environ["HOME"] = str(home)
            os.environ["LIBEPHEMERIS_PRECISION"] = "base"
            backend.ephe.select_leb_setup(cache_bytes=0)
            self.assertEqual(backend.ephe.data_identity()["data_path"], str(home / ".libephemeris/leb"))
        backend.ephe.select_leb(LEB_FILE)
        self.assertEqual(backend.ephe.data_identity()["data_path"], str(LEB_FILE))

    def test_reopen_preserves_environment_snapshot_and_import_pinned_mode(self):
        os.environ["LIBEPHEMERIS_PRECISION"] = "base"
        os.environ["KERYKEION_LEB_MODE"] = "horizons"  # Source mode is pinned at import, not here.
        backend.ephe.select_leb_setup(LEB_FILE.parent, cache_bytes=0)
        identity = backend.ephe.data_identity()
        self.assertEqual(backend.ephe.get_calc_mode(), "leb")
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.get_leb_inventory()
        os.environ["LIBEPHEMERIS_PRECISION"] = "extended"
        os.environ["LIBEPHEMERIS_DATA_DIR"] = "/missing/source/root"
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.data_identity(), identity)
        self.assertEqual(backend.ephe.get_precision_tier(), "base")
        self.assertEqual(backend.ephe.get_calc_mode(), "leb")
        self.assertIsNotNone(AstrologicalSubjectFactory.from_birth_data(**BIRTH).chiron)

    def test_invalid_explicit_tier_or_config_keeps_previous_owner(self):
        backend.ephe.select_leb(LEB_FILE)
        identity = backend.ephe.data_identity()
        with tempfile.TemporaryDirectory() as temporary:
            missing = Path(temporary) / "missing.toml"
            for tier, toml in (("BASE", None), ("base", missing)):
                with self.subTest(tier=tier, missing_config=toml is not None):
                    with self.assertRaises(_native.NativeCalculationError):
                        backend.ephe.select_leb_setup(LEB_FILE.parent, tier, toml, 0)
                    self.assertEqual(backend.ephe.data_identity(), identity)
                    self.assertFalse(backend.ephe.is_closed)

    def test_failed_reopen_config_stays_closed_without_fallback(self):
        with tempfile.TemporaryDirectory() as temporary:
            config = Path(temporary) / "config.toml"
            config.write_text('precision = "base"\n')
            backend.ephe.select_leb_setup(LEB_FILE.parent, toml_file=config, cache_bytes=0)
            backend.ephe.close()
            config.unlink()  # Only a test TOML file, never an ephemeris asset.
            with self.assertRaises(_native.NativeCalculationError):
                backend.ephe.reopen()
            self.assertTrue(backend.ephe.is_closed)
            with self.assertRaises(backend.EpheSessionClosedError):
                backend.ephe.get_leb_inventory()
            config.write_text('precision = "base"\n')
            backend.ephe.reopen()
            self.assertIsNotNone(AstrologicalSubjectFactory.from_birth_data(**BIRTH).chiron)

    def test_callback_reselection_refuses_before_setup_acquisition(self):
        identity = backend.ephe.data_identity()
        original = backend.ephe.calc_ut
        attempts = []

        def acquire(*args):
            # A missing setup path would fail if acquisition were attempted.
            with expect_public_failure(self, RuntimeError):
                backend.ephe.select_leb_setup(LEB_FILE, "base")
            attempts.append(args[1])
            return original(*args)

        with patch.object(backend.ephe, "calc_ut", side_effect=acquire):
            AstrologicalSubjectFactory.from_birth_data(**BIRTH)
        self.assertIn(0, attempts)
        self.assertEqual(backend.ephe.data_identity(), identity)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--leb-file", type=Path, default=LEB_FILE)
    args, remaining = parser.parse_known_args()
    LEB_FILE = args.leb_file.resolve(strict=True)
    unittest.main(argv=[sys.argv[0], *remaining])
