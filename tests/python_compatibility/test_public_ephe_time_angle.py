"""Installed per-call time-angle checks, not full Python 1:1 acceptance.

Exercises ``ephe.sidereal_time`` and ``ephe.true_obliquity`` through the
installed wheel: the ``sidtime``-equivalent Greenwich sidereal read and
the ``calc_ut(jd, ECL_NUT)`` word-0 true-obliquity read, both
configuration-free like the pinned source calls (no zodiac/perspective
arguments, the open session block steers nothing). No Python astronomy
engine is imported; the analytical selection is explicitly labeled, not
default LibEphemeris parity. Remaining per-call families (event
searches, tracing, data discovery, non-LEB modes) stay open.
"""

import argparse
import importlib.abc
import math
from pathlib import Path
import sys
import unittest

from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, real_backend, select_real_backend


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory, _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402

LEB_FILE = str(DEFAULT_LEB_FILE)


def birth_input():
    """Finite ordinary offline case; scalar astronomical outputs stay ephemeral."""
    return dict(name="Contract", year=2023, month=6, day=15, hour=14, minute=30,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicEpheTimeAngleTests(unittest.TestCase):
    """Shared native boundary serves two real per-call time-angle reads."""

    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_source_sidtime_alias_longitude_wrap_and_patchability(self):
        backend.ephe.select_leb(LEB_FILE)
        jd = 2460111.0208333335
        hours = backend.ephe.sidereal_time(jd)
        keyword = "jd" if real_backend() == "libephemeris" else "tjdut"
        self.assertEqual(backend.ephe.sidtime(**{keyword: jd}), hours)
        for longitude in (12.5, -75.0, 360.0):
            self.assertEqual(backend.ephe.sidtime(jd, longitude), (hours + longitude / 15.0) % 24.0)
        self.assertEqual(backend.ephe.sidtime(jd, 30.0), (hours + 2.0) % 24.0)

    def test_source_sidtime_custom_angles_and_closed_owner_propagation(self):
        backend.ephe.select_leb(LEB_FILE)
        jd = 2460111.0208333335
        for eps, nut in ((23.4, 0.0), (23.4, None), (None, 0.0)):
            hours = backend.ephe.sidtime(jd, obliquity=eps, nutation=nut)
            self.assertTrue(math.isfinite(hours) and 0.0 <= hours < 24.0)
        with self.assertRaises(_native.NativeCalculationError):
            backend.ephe.sidtime(jd, obliquity=float("nan"))
        backend.ephe.close()
        for kwargs in ({}, {"obliquity": 23.4, "nutation": 0.0}):
            with self.assertRaises(backend.EpheSessionClosedError):
                backend.ephe.sidtime(jd, **kwargs)
        backend.ephe.reopen()

    def test_source_sidtime0_delegates_and_keeps_explicit_angles(self):
        backend.ephe.select_leb(LEB_FILE)
        jd = 2460111.0208333335
        self.assertEqual(backend.ephe.sidtime0(jd, 23.4, 0.0),
                         backend.ephe.sidtime(jd, 0.0, 23.4, 0.0))
        self.assertEqual(backend.ephe.sidtime0(jd, 23.4, 1.0),
                         backend.ephe.sidtime(jd, 0.0, 23.4, 1.0))
        self.assertNotEqual(backend.ephe.sidtime0(jd, 23.4, 0.0),
                            backend.ephe.sidtime0(jd, 23.4, 1.0))

    def test_source_deltat_uses_selected_native_model_and_day_units(self):
        jd = 2460111.0208333335
        if real_backend() == "libephemeris":
            backend.ephe.select_leb(LEB_FILE)
            owner = _native.LebSession(LEB_FILE)
        else:
            owner = _native.MoshierSession()
        days = backend.ephe.deltat(tjdut=jd)
        self.assertEqual(days, owner.deltat(jd))
        self.assertTrue(0.0 < days < 1.0)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            self.assertEqual(backend.ephe.deltat(jd), days)
        backend.ephe.select_leb(LEB_FILE)
        self.assertTrue(math.isfinite(backend.ephe.deltat(jd)))

    def test_source_deltat_invalid_date_and_closed_owner(self):
        with self.assertRaises(_native.NativeCalculationError):
            backend.ephe.deltat(float("nan"))
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.deltat(2451545.0)
        backend.ephe.reopen()

    def test_analytical_serves_bounded_sidereal_time(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        hours = backend.ephe.sidereal_time(subject.julian_day)
        self.assertTrue(math.isfinite(hours))
        self.assertGreaterEqual(hours, 0.0)
        self.assertLess(hours, 24.0)
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_analytical_serves_bounded_true_obliquity(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        obliquity = backend.ephe.true_obliquity(subject.julian_day)
        self.assertTrue(math.isfinite(obliquity))
        self.assertGreater(obliquity, 22.0)
        self.assertLess(obliquity, 25.0)

    def test_invalid_configuration(self):
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.sidereal_time(float("nan"))
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.true_obliquity(float("inf"))
        self.assertEqual(caught.exception.args[0], "invalid_configuration")

    def test_closed_handle_refuses(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.sidereal_time(subject.julian_day)
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.true_obliquity(subject.julian_day)
        backend.ephe.reopen()
        self.assertTrue(math.isfinite(backend.ephe.sidereal_time(subject.julian_day)))
        self.assertTrue(math.isfinite(backend.ephe.true_obliquity(subject.julian_day)))

    def test_session_block_does_not_steer_time_angle(self):
        # Both reads are configuration-free (pinned swe_sidtime/ECL_NUT take
        # no session flags); an open sidereal session contributes nothing.
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        plain_time = backend.ephe.sidereal_time(subject.julian_day)
        plain_obl = backend.ephe.true_obliquity(subject.julian_day)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            inherited_time = backend.ephe.sidereal_time(subject.julian_day)
            inherited_obl = backend.ephe.true_obliquity(subject.julian_day)
        self.assertAlmostEqual(inherited_time, plain_time, places=9)
        self.assertAlmostEqual(inherited_obl, plain_obl, places=9)

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves_both(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.select_leb(LEB_FILE)
        hours = backend.ephe.sidereal_time(subject.julian_day)
        obliquity = backend.ephe.true_obliquity(subject.julian_day)
        self.assertTrue(math.isfinite(hours))
        self.assertGreaterEqual(hours, 0.0)
        self.assertLess(hours, 24.0)
        self.assertTrue(math.isfinite(obliquity))
        self.assertGreater(obliquity, 22.0)
        self.assertLess(obliquity, 25.0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
