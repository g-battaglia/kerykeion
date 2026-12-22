"""Installed per-call houses-ring checks, not full Python 1:1 acceptance.

Exercises ``ephe.houses_ring`` through the installed wheel: real analytical
cusps/angles agreeing with the factory subject cast at the same instant,
the polar-fallback record at high latitude, open-session inheritance, and
validation/lifecycle errors. No Python astronomy engine is imported; the
analytical selection is explicitly labeled, not default LibEphemeris
parity. Remaining per-call families (positions, stars, events, tracing,
data discovery, non-LEB modes) stay open.
"""

import argparse
import importlib.abc
import math
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, real_backend  # noqa: E402
from kerykeion import AstrologicalSubjectFactory, _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402

LEB_FILE = str(DEFAULT_LEB_FILE)

HOUSE_FIELDS = (
    "first_house", "second_house", "third_house", "fourth_house",
    "fifth_house", "sixth_house", "seventh_house", "eighth_house",
    "ninth_house", "tenth_house", "eleventh_house", "twelfth_house",
)


def birth_input():
    """Finite ordinary offline case; scalar astronomical outputs stay ephemeral."""
    return dict(name="Contract", year=2023, month=6, day=15, hour=14, minute=30,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicEpheHousesTests(unittest.TestCase):
    """Shared native boundary serves one real per-call house ring."""

    def setUp(self):
        backend.ephe.select_analytical()

    def tearDown(self):
        backend.ephe.select_analytical()

    def test_ring_matches_subject_houses(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        ring = backend.ephe.houses_ring(subject.julian_day, 41.9, 12.5)
        self.assertEqual(len(ring["cusps"]), 12)
        self.assertEqual(len(ring["cusp_speeds"]), 12)
        expected = [getattr(subject, field).abs_pos for field in HOUSE_FIELDS]
        for got, want in zip(ring["cusps"], expected):
            self.assertAlmostEqual(got, want, places=9)
        self.assertAlmostEqual(ring["ascendant"], subject.ascendant.abs_pos, places=9)
        self.assertAlmostEqual(ring["medium_coeli"], subject.medium_coeli.abs_pos, places=9)
        self.assertIsNone(ring["polar_fallback"])
        self.assertEqual(ring["effective_house_system"], "P")
        self.assertEqual(ring["effective_house_system_name"], "Placidus")
        self.assertEqual(ring["source"], "other")
        self.assertFalse(ring["source_is_requested"])
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_polar_fallback_record(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        ring = backend.ephe.houses_ring(
            subject.julian_day, 78.0, 15.0, house_system="P", context="Contract",
        )
        fallback = ring["polar_fallback"]
        self.assertIsNotNone(fallback)
        self.assertEqual(fallback["strategy"], "substitute_system")
        self.assertEqual(fallback["requested_house_system_identifier"], "P")
        self.assertEqual(ring["effective_house_system"], "O")
        self.assertEqual(fallback["latitude"], 78.0)
        self.assertEqual(fallback["used_latitude"], 78.0)
        self.assertEqual(fallback["affects"], ["house_cusps"])
        self.assertTrue(all(math.isfinite(c) for c in ring["cusps"]))
        self.assertTrue(math.isfinite(ring["ascendant"]))
        # The clamped strategy keeps the requested division instead.
        clamped = backend.ephe.houses_ring(
            subject.julian_day, 78.0, 15.0, house_system="P",
            polar_strategy="clamp_latitude",
        )
        self.assertEqual(clamped["effective_house_system"], "P")
        self.assertEqual(clamped["polar_fallback"]["strategy"], "clamp_latitude")
        self.assertIn("angles", clamped["polar_fallback"]["affects"])

    def test_open_session_inheritance(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        tropical = backend.ephe.houses_ring(subject.julian_day, 41.9, 12.5)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            inherited = backend.ephe.houses_ring(subject.julian_day, 41.9, 12.5)
            explicit = backend.ephe.houses_ring(
                subject.julian_day, 41.9, 12.5,
                zodiac_type="Tropical", perspective_type="Apparent Geocentric",
            )
        # The sidereal ring rides the ayanamsa (~24 deg off tropical here).
        self.assertNotAlmostEqual(inherited["cusps"][0], tropical["cusps"][0], places=0)
        for got, want in zip(explicit["cusps"], tropical["cusps"]):
            self.assertAlmostEqual(got, want, places=9)

    def test_invalid_configuration(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        with self.assertRaises(ValueError) as caught:
            backend.ephe.houses_ring(
                subject.julian_day, 41.9, 12.5, polar_strategy="sideways",
            )
        self.assertIn("polar_strategy", str(caught.exception))
        with self.assertRaises(ValueError) as caught:
            backend.ephe.houses_ring(
                subject.julian_day, 41.9, 12.5, zodiac_type="invalid",
            )
        self.assertIn("Unknown zodiac_type", str(caught.exception))
        with self.assertRaises(ValueError) as caught:
            backend.ephe.houses_ring(
                subject.julian_day, 41.9, 12.5, perspective_type="Topocentric",
            )
        self.assertIn("topo=(lng, lat, alt)", str(caught.exception))
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.houses_ring(
                subject.julian_day, 41.9, 12.5, house_system="Z",
            )
        self.assertEqual(caught.exception.args[0], "unknown_value")

    def test_closed_handle_refuses(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.houses_ring(subject.julian_day, 41.9, 12.5)
        backend.ephe.reopen()
        ring = backend.ephe.houses_ring(subject.julian_day, 41.9, 12.5)
        self.assertEqual(len(ring["cusps"]), 12)

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves_rings(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.select_leb(LEB_FILE)
        ring = backend.ephe.houses_ring(subject.julian_day, 41.9, 12.5)
        self.assertEqual(len(ring["cusps"]), 12)
        self.assertEqual(ring["source"], "leb")
        self.assertTrue(ring["source_is_requested"])


class LibPublicEpheHousesTests(PublicEpheHousesTests):
    """The same ordinary ring cases over required native LibEphemeris data."""

    def setUp(self):
        self.assertTrue(Path(LEB_FILE).is_file(), "explicit local LEB image is required")
        backend.ephe.select_leb(LEB_FILE)

    def tearDown(self):
        backend.ephe.select_leb(LEB_FILE)

    def test_ring_matches_subject_houses(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        ring = backend.ephe.houses_ring(subject.julian_day, 41.9, 12.5)
        self.assertEqual(len(ring["cusps"]), 12)
        self.assertEqual(len(ring["cusp_speeds"]), 12)
        expected = [getattr(subject, field).abs_pos for field in HOUSE_FIELDS]
        for got, want in zip(ring["cusps"], expected):
            self.assertAlmostEqual(got, want, places=9)
        self.assertAlmostEqual(ring["ascendant"], subject.ascendant.abs_pos, places=9)
        self.assertAlmostEqual(ring["medium_coeli"], subject.medium_coeli.abs_pos, places=9)
        self.assertIsNone(ring["polar_fallback"])
        self.assertEqual(ring["effective_house_system"], "P")
        self.assertEqual(ring["effective_house_system_name"], "Placidus")
        self.assertEqual(ring["source"], "leb")
        self.assertTrue(ring["source_is_requested"])
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_explicit_leb_selection_serves_rings(self):
        # This deliberately has no skip decorator: unavailable data is a
        # missing qualification input, not an unexecuted passing method.
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.select_leb(LEB_FILE)
        ring = backend.ephe.houses_ring(subject.julian_day, 41.9, 12.5)
        self.assertEqual(len(ring["cusps"]), 12)
        self.assertEqual(ring["source"], "leb")
        self.assertTrue(ring["source_is_requested"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    selected = "LibPublicEpheHousesTests" if real_backend() == "libephemeris" else "PublicEpheHousesTests"
    unittest.main(argv=[sys.argv[0], *rest], defaultTest=selected)
