"""Installed per-call phenomena checks, not full Python 1:1 acceptance.

Exercises ``ephe.phenomena`` through the installed wheel: the
``pheno_ut``-equivalent single-instant read of phase angle, illuminated
fraction, elongation, apparent diameter and apparent magnitude. No Python
astronomy engine is imported; the analytical selection is explicitly
labeled, not default LibEphemeris parity. Remaining per-call families
(event searches, tracing, data discovery, non-LEB modes) stay open.
"""

import argparse
import importlib.abc
import math
from pathlib import Path
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory, _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, select_real_backend  # noqa: E402

LEB_FILE = str(DEFAULT_LEB_FILE)


def birth_input():
    """Finite ordinary offline case; scalar astronomical outputs stay ephemeral."""
    return dict(name="Contract", year=2023, month=6, day=15, hour=14, minute=30,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicEphePhenomenaTests(unittest.TestCase):
    """Shared native boundary serves one real per-call phenomena read."""

    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_analytical_serves_venus_with_bounded_fields(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        pheno = backend.ephe.phenomena(subject.julian_day, 3)
        self.assertEqual(pheno["body"], 3)
        self.assertEqual(pheno["point"], "Venus")
        for key in ("phase_angle", "phase", "elongation",
                    "apparent_diameter", "apparent_magnitude"):
            self.assertTrue(math.isfinite(pheno[key]), key)
        self.assertGreaterEqual(pheno["phase"], 0.0)
        self.assertLessEqual(pheno["phase"], 1.0)
        self.assertGreaterEqual(pheno["elongation"], 0.0)
        self.assertLessEqual(pheno["elongation"], 180.0)
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_invalid_configuration(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.phenomena(float("nan"), 3)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.phenomena(subject.julian_day, 9999)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        self.assertIn("unknown body id", str(caught.exception))

    def test_closed_handle_refuses(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.phenomena(subject.julian_day, 3)
        backend.ephe.reopen()
        pheno = backend.ephe.phenomena(subject.julian_day, 3)
        self.assertTrue(math.isfinite(pheno["elongation"]))

    def test_session_block_does_not_steer_frame(self):
        # Phenomena are geocentric apparent quantities in the default frame;
        # an open sidereal session contributes nothing to this operation.
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        plain = backend.ephe.phenomena(subject.julian_day, 3)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            inherited = backend.ephe.phenomena(subject.julian_day, 3)
        self.assertAlmostEqual(inherited["elongation"], plain["elongation"], places=9)
        self.assertAlmostEqual(inherited["phase"], plain["phase"], places=9)

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves_mars(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.select_leb(LEB_FILE)
        pheno = backend.ephe.phenomena(subject.julian_day, 4)
        self.assertEqual(pheno["body"], 4)
        self.assertEqual(pheno["point"], "Mars")
        for key in ("phase_angle", "phase", "elongation",
                    "apparent_diameter", "apparent_magnitude"):
            self.assertTrue(math.isfinite(pheno[key]), key)
        self.assertGreaterEqual(pheno["phase"], 0.0)
        self.assertLessEqual(pheno["phase"], 1.0)

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_leb_unknown_body_refuses(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.select_leb(LEB_FILE)
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.phenomena(subject.julian_day, 9999)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
