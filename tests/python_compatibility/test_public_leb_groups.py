"""Installed explicit single-tier LEB group selection.

The existing file-only selection/default remains unchanged. --leb-file names
an existing core image; its directory supplies the four required Base groups.
Tests use native sessions only and retain no computed astronomical vectors.
Temporary incomplete directories contain symlinks, never modified data inodes.
"""

import argparse
import importlib.abc
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory, _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402

LEB_FILE = Path(os.environ.get("KERYKEION_LEB_FILE", Path.home() / ".libephemeris/leb/base_core.leb2"))
BIRTH = dict(name="Grouped contract", year=2023, month=6, day=15,
             hour=14, minute=30, lng=12.5, lat=41.9,
             tz_str="Europe/Rome", online=False,
             active_points=["Sun", "Moon", "Chiron"])


class PublicLebGroupsTests(unittest.TestCase):
    """Explicit grouped ownership, unchanged file selection, no partial setup."""

    def setUp(self):
        backend.ephe.select_leb(LEB_FILE)

    def tearDown(self):
        backend.ephe.select_leb(LEB_FILE)

    def test_grouped_selection_serves_required_planets_and_chiron(self):
        backend.ephe.select_leb_directory(LEB_FILE.parent, cache_bytes=0)
        subject = AstrologicalSubjectFactory.from_birth_data(**BIRTH)
        self.assertIsNotNone(subject.sun)
        self.assertIsNotNone(subject.moon)
        self.assertIsNotNone(subject.chiron)
        self.assertEqual(subject.chiron.source, "LEB")
        self.assertEqual(backend.ephe.selected_backend, "leb")
        self.assertEqual(backend.ephe.get_precision_tier(), "base")
        self.assertEqual(backend.ephe.data_identity()["data_path"], str(LEB_FILE.parent))
        self.assertIsNotNone(backend.ephe.get_body_coverage(15, subject.julian_day))
        self.assertEqual(_native.LebSession.from_directory(LEB_FILE.parent, "base", 0).memory_usage()[2], 0)

    def test_single_file_selection_does_not_auto_attach_companions(self):
        backend.ephe.select_leb(LEB_FILE)
        subject = AstrologicalSubjectFactory.from_birth_data(**BIRTH)
        # The core image still permits the pinned SDK's built-in approximate
        # minor-body model. A companion must not supply Chiron in this owner.
        self.assertIsNotNone(subject.chiron)
        self.assertEqual(subject.chiron.source, "Keplerian")
        self.assertEqual(subject.chiron.precision_class, "approximate")
        self.assertIsNone(backend.ephe.get_body_coverage(15, subject.julian_day))
        identity = backend.ephe.data_identity()
        with self.assertRaises(_native.NativeCalculationError):
            backend.ephe.select_leb(LEB_FILE.parent)
        self.assertEqual(backend.ephe.data_identity(), identity)

    def test_grouped_close_reopen_preserves_selection_and_budget(self):
        backend.ephe.select_leb_directory(LEB_FILE.parent, precision_tier="base", cache_bytes=1024)
        identity = backend.ephe.data_identity()
        native = _native.LebSession.from_directory(LEB_FILE.parent, "base", 1024)
        self.assertEqual(native.memory_usage()[2], 4 * 1024)
        backend.ephe.close()
        self.assertTrue(backend.ephe.is_closed)
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.calc_ut(2460310.5, 15)
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.data_identity(), identity)
        native.close()
        native.reopen()
        self.assertEqual(native.memory_usage()[2], 4 * 1024)
        subject = AstrologicalSubjectFactory.from_birth_data(**BIRTH)
        self.assertIsNotNone(subject.chiron)
        self.assertIsNone(backend.ephe.current_config)
        backend.ephe.select_leb(LEB_FILE)
        backend.ephe.close()
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.data_identity()["data_path"], str(LEB_FILE))

    def test_incomplete_or_invalid_group_selection_preserves_live_owner(self):
        backend.ephe.select_leb(LEB_FILE)
        identity = backend.ephe.data_identity()
        with tempfile.TemporaryDirectory() as temporary:
            incomplete = Path(temporary)
            for group in ("core", "asteroids", "exotics"):
                name = f"base_{group}.leb2"
                (incomplete / name).symlink_to(LEB_FILE.parent / name)
            for directory, tier, cache in ((incomplete, "base", None),
                                           (LEB_FILE.parent, "BASE", None),
                                           (LEB_FILE.parent, "base", -1)):
                with self.subTest(tier=tier, negative_cache=cache == -1):
                    with self.assertRaises((ValueError, OverflowError, _native.NativeCalculationError)):
                        backend.ephe.select_leb_directory(directory, tier, cache)
                    self.assertEqual(backend.ephe.data_identity(), identity)
                    self.assertFalse(backend.ephe.is_closed)

    def test_failed_grouped_reopen_stays_closed_until_the_set_is_complete(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            for group in ("core", "asteroids", "exotics", "apogee"):
                name = f"base_{group}.leb2"
                (directory / name).symlink_to(LEB_FILE.parent / name)
            backend.ephe.select_leb_directory(directory, cache_bytes=0)
            backend.ephe.close()
            missing = directory / "base_exotics.leb2"
            missing.unlink()  # Remove only our temporary alias, never a data inode.
            with self.assertRaises(_native.NativeCalculationError):
                backend.ephe.reopen()
            self.assertTrue(backend.ephe.is_closed)
            with self.assertRaises(backend.EpheSessionClosedError):
                backend.ephe.calc_ut(2460310.5, 15)
            missing.symlink_to(LEB_FILE.parent / missing.name)
            backend.ephe.reopen()
            self.assertFalse(backend.ephe.is_closed)
            self.assertIsNotNone(AstrologicalSubjectFactory.from_birth_data(**BIRTH).chiron)
            backend.ephe.close()

    def test_grouped_reselection_refuses_during_subject_execution(self):
        backend.ephe.select_leb(LEB_FILE)
        identity = backend.ephe.data_identity()
        original = backend.ephe.calc_ut
        attempts = []

        def acquire(*args):
            with self.assertRaisesRegex(RuntimeError, "during subject execution"):
                backend.ephe.select_leb_directory(LEB_FILE.parent)
            attempts.append(args[1])
            return original(*args)

        with patch.object(backend.ephe, "calc_ut", side_effect=acquire):
            AstrologicalSubjectFactory.from_birth_data(**BIRTH)
        self.assertIn(0, attempts)
        self.assertEqual(backend.ephe.data_identity(), identity)

    def test_native_grouped_owner_reopens_all_groups(self):
        owner = _native.LebSession.from_directory(LEB_FILE.parent, "base", 0)
        identity = owner.data_identity()
        owner.close()
        owner.reopen()
        self.assertEqual(owner.data_identity(), identity)
        self.assertEqual(owner.memory_usage()[2], 0)
        point = owner.calc_ut(julian_day=2460310.5, body=15)
        self.assertIn("longitude", point)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--leb-file", type=Path, default=LEB_FILE)
    args, remaining = parser.parse_known_args()
    LEB_FILE = args.leb_file.resolve(strict=True)
    unittest.main(argv=[sys.argv[0], *remaining])
