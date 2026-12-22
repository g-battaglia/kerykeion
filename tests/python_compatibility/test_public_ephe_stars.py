"""Installed per-call fixed-star checks, not full Python 1:1 acceptance.

Exercises ``ephe.star`` through the installed wheel: explicit analytical
refusal without a star catalog (never zeroed), validation/closed-handle
errors, open-session inheritance and explicit LEB serving of a catalog
star. No Python astronomy engine is imported; the analytical selection is
explicitly labeled, not default LibEphemeris parity. Remaining per-call
families (events, tracing, data discovery, non-LEB modes) stay open.
"""

import argparse
import importlib.abc
import os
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

LEB_FILE = os.environ.get("KERYKEION_LEB_FILE", str(Path.home() / ".libephemeris/leb/base_core.leb2"))


def birth_input():
    """Finite ordinary offline case; scalar astronomical outputs stay ephemeral."""
    return dict(name="Contract", year=2023, month=6, day=15, hour=14, minute=30,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicEpheStarsTests(unittest.TestCase):
    """Shared native boundary serves one real per-call fixed-star position."""

    def setUp(self):
        backend.ephe.select_analytical()

    def tearDown(self):
        backend.ephe.select_analytical()

    def test_analytical_without_catalog_refuses_explicitly(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.star(subject.julian_day, "Sirius")
        self.assertEqual(caught.exception.args[0], "backend_failure")
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_blank_name_rejected_before_backend(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        for blank in ("", "   "):
            with self.assertRaises(ValueError) as caught:
                backend.ephe.star(subject.julian_day, blank)
            self.assertIn("non-empty", str(caught.exception))

    def test_invalid_configuration(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        with self.assertRaises(ValueError) as caught:
            backend.ephe.star(subject.julian_day, "Sirius", zodiac_type="invalid")
        self.assertIn("Unknown zodiac_type", str(caught.exception))
        with self.assertRaises(ValueError) as caught:
            backend.ephe.star(subject.julian_day, "Sirius", perspective_type="invalid")
        self.assertIn("Unknown perspective_type", str(caught.exception))
        with self.assertRaises(ValueError) as caught:
            backend.ephe.star(
                subject.julian_day, "Sirius",
                zodiac_type="Sidereal", sidereal_mode="USER",
            )
        self.assertIn("USER", str(caught.exception))

    def test_closed_handle_refuses(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.star(subject.julian_day, "Sirius")
        backend.ephe.reopen()
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.star(subject.julian_day, "Sirius")
        self.assertEqual(caught.exception.args[0], "backend_failure")

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves_star(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.select_leb(LEB_FILE)
        star = backend.ephe.star(subject.julian_day, "Sirius")
        self.assertTrue(star["name"])
        for key in ("longitude", "latitude", "speed", "declination"):
            self.assertTrue(math.isfinite(star[key]), key)
        magnitude = star["magnitude"]
        self.assertTrue(magnitude is None or math.isfinite(magnitude))
        self.assertEqual(star["source"], "leb")
        self.assertTrue(star["source_is_requested"])
        self.assertTrue(star["precision_class"])

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_leb_inheritance_and_unknown_star(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.select_leb(LEB_FILE)
        tropical = backend.ephe.star(subject.julian_day, "Sirius")
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            inherited = backend.ephe.star(subject.julian_day, "Sirius")
            explicit = backend.ephe.star(
                subject.julian_day, "Sirius",
                zodiac_type="Tropical", perspective_type="Apparent Geocentric",
            )
        # The sidereal longitude rides the ayanamsa (~24 deg off tropical here).
        self.assertNotAlmostEqual(inherited["longitude"], tropical["longitude"], places=0)
        self.assertAlmostEqual(explicit["longitude"], tropical["longitude"], places=9)
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.star(subject.julian_day, "NoSuchStarXYZ")
        self.assertEqual(caught.exception.args[0], "backend_failure")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
