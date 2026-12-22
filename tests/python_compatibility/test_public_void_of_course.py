"""Installed public void-of-course Moon checks.

Exercises the public ``VoidOfCourseMoonFactory.from_datetime`` /
``from_iso_range`` ingress through the installed wheel: export surface,
ordinary-moment shape, void-window semantics, Moon-sign agreement with
the landed subject ingress, zodiac/ISO error texts, empty-range
behavior, window ordering and duration math, sidereal execution and
tropical mode-ignoring. No Python astronomy engine is imported;
ephemeris reads drive the shared native per-call ``calc_ut`` operation
on the selected LibEphemeris session.
"""

import importlib.abc
import inspect
import sys
import unittest

from failures import expect_public_failure
from datetime import datetime, timezone


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import (  # noqa: E402
    AstrologicalSubjectFactory,
    VoidOfCourseMoonFactory,
)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import (  # noqa: E402
    VoidOfCourseMoonModel,
    VoidOfCourseWindowsCollectionModel,
)
from kerykeion.void_of_course_moon.factory import (  # noqa: E402
    VoidOfCourseMoonFactory as DirectFactory,
)


SIGN_CODES = ("Ari", "Tau", "Gem", "Can", "Leo", "Vir", "Lib", "Sco", "Sag", "Cap", "Aqu", "Pis")


class PublicVoidOfCourseTests(unittest.TestCase):
    """Public void-of-course ingress preserves the pinned factory contract."""

    def test_export_surface(self):
        import kerykeion
        import kerykeion.void_of_course_moon
        self.assertIs(kerykeion.VoidOfCourseMoonFactory, kerykeion.void_of_course_moon.VoidOfCourseMoonFactory)
        self.assertIs(kerykeion.VoidOfCourseMoonFactory, DirectFactory)
        self.assertEqual(list(kerykeion.void_of_course_moon.__all__), ["VoidOfCourseMoonFactory"])
        self.assertIn("VoidOfCourseMoonFactory", kerykeion.__all__)
        self.assertTrue(inspect.ismethod(VoidOfCourseMoonFactory.from_datetime))
        params = inspect.signature(VoidOfCourseMoonFactory.from_datetime).parameters
        self.assertEqual(list(params)[:5], ["year", "month", "day", "hour", "minute"])
        self.assertEqual(params["minute"].default, 0)
        self.assertNotEqual(params["minute"].kind, inspect.Parameter.KEYWORD_ONLY)
        for name in ("tz_str", "zodiac_type", "sidereal_mode"):
            self.assertEqual(params[name].kind, inspect.Parameter.KEYWORD_ONLY)
        self.assertEqual(params["zodiac_type"].default, "Tropical")
        self.assertIsNone(params["sidereal_mode"].default)
        range_params = inspect.signature(VoidOfCourseMoonFactory.from_iso_range).parameters
        self.assertEqual(list(range_params)[:2], ["start_date", "end_date"])
        self.assertEqual(range_params["zodiac_type"].default, "Tropical")
        self.assertIsNone(range_params["sidereal_mode"].default)

    def test_ordinary_moment_shape(self):
        model = VoidOfCourseMoonFactory.from_datetime(2026, 6, 1, 9, 0, tz_str="Europe/Rome")
        self.assertIsInstance(model, VoidOfCourseMoonModel)
        self.assertIn(model.moon_sign, SIGN_CODES)
        self.assertIn(model.next_sign, SIGN_CODES)
        self.assertEqual(SIGN_CODES[(SIGN_CODES.index(model.moon_sign) + 1) % 12], model.next_sign)
        self.assertEqual(model.ingress, model.void_end)
        self.assertLessEqual(model.void_start, model.void_end)
        for stamp in (model.ingress, model.void_start, model.void_end):
            self.assertEqual(stamp.tzinfo, timezone.utc)
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_void_semantics_are_self_consistent(self):
        from zoneinfo import ZoneInfo
        model = VoidOfCourseMoonFactory.from_datetime(2026, 6, 1, 9, 0, tz_str="Europe/Rome")
        moment = datetime(2026, 6, 1, 9, 0, tzinfo=ZoneInfo("Europe/Rome")).astimezone(timezone.utc)
        # Rome is UTC+2 in June, so the civil moment is 07:00 UTC.
        self.assertEqual((moment.hour, moment.day), (7, 1))
        self.assertEqual(model.is_void_of_course, model.void_start <= moment)
        if model.last_aspect is not None:
            self.assertEqual(model.last_aspect.exact_time, model.void_start)
            self.assertIn(model.last_aspect.planet, ("Sun", "Mercury", "Venus", "Mars", "Jupiter", "Saturn"))
            self.assertIn(model.last_aspect.aspect, ("conjunction", "sextile", "square", "trine", "opposition"))
        if model.next_aspect is not None:
            self.assertGreaterEqual(model.next_aspect.exact_time, model.ingress)

    def test_moon_sign_agrees_with_subject_ingress(self):
        subject = AstrologicalSubjectFactory.from_birth_data(
            "Jane", 2026, 6, 1, 7, 0, lng=0.0, lat=51.5074,
            tz_str="Etc/GMT", online=False,
        )
        model = VoidOfCourseMoonFactory.from_datetime(2026, 6, 1, 7, 0, tz_str="Etc/GMT")
        self.assertEqual(model.moon_sign, subject.moon.sign)

    def test_invalid_timezone(self):
        with self.assertRaises(KerykeionException):
            VoidOfCourseMoonFactory.from_datetime(2026, 6, 1, 9, 0, tz_str="Bad/Zone")

    def test_invalid_zodiac_inputs(self):
        with expect_public_failure(self, KerykeionException):
            VoidOfCourseMoonFactory.from_datetime(2026, 6, 1, 9, 0, tz_str="Etc/GMT", zodiac_type="Weird")
        with expect_public_failure(self, KerykeionException):
            VoidOfCourseMoonFactory.from_datetime(2026, 6, 1, 9, 0, tz_str="Etc/GMT", zodiac_type="Sidereal")
        with expect_public_failure(self, KerykeionException):
            VoidOfCourseMoonFactory.from_datetime(
                2026, 6, 1, 9, 0, tz_str="Etc/GMT", zodiac_type="Sidereal", sidereal_mode="USER")
        with expect_public_failure(self, KerykeionException):
            VoidOfCourseMoonFactory.from_datetime(
                2026, 6, 1, 9, 0, tz_str="Etc/GMT", zodiac_type="Sidereal", sidereal_mode="NOPE")

    def test_invalid_iso_range(self):
        with expect_public_failure(self, KerykeionException):
            VoidOfCourseMoonFactory.from_iso_range("not-a-date", "2026-01-10")

    def test_out_of_coverage_preserves_public_range_error_as_cause(self):
        from kerykeion.ephemeris_backend import ephe

        for label, calculate in (
            ("computation", lambda: VoidOfCourseMoonFactory.from_datetime(1, 1, 1, 12, tz_str="Etc/GMT")),
            ("window scan", lambda: VoidOfCourseMoonFactory.from_iso_range("0001-01-01", "0001-02-15")),
        ):
            with self.subTest(label=label):
                with self.assertRaisesRegex(KerykeionException, "narrow the date range") as caught:
                    calculate()
                self.assertIn(f"Void-of-course {label} failed", str(caught.exception))
                self.assertIsInstance(caught.exception.__cause__, ephe.EphemerisRangeError)
                self.assertIn(str(caught.exception.__cause__), str(caught.exception))

    def test_empty_range_has_no_windows(self):
        collection = VoidOfCourseMoonFactory.from_iso_range("2026-01-10", "2026-01-01")
        self.assertIsInstance(collection, VoidOfCourseWindowsCollectionModel)
        self.assertEqual(collection.windows, [])
        self.assertGreater(collection.end_jd, 0.0)
        self.assertLess(collection.end_jd, collection.start_jd)

    def test_range_windows_are_ordered(self):
        collection = VoidOfCourseMoonFactory.from_iso_range("2026-01-01", "2026-01-15")
        self.assertGreater(len(collection.windows), 2)
        previous_end = None
        for window in collection.windows:
            self.assertIn(window.moon_sign, SIGN_CODES)
            self.assertEqual(SIGN_CODES[(SIGN_CODES.index(window.moon_sign) + 1) % 12], window.next_sign)
            self.assertLess(window.void_start, window.void_end)
            expected = round((window.void_end - window.void_start).total_seconds() / 60.0, 2)
            self.assertEqual(window.duration_minutes, expected)
            if window.last_aspect is not None:
                self.assertEqual(window.last_aspect.exact_time, window.void_start)
            if previous_end is not None:
                self.assertGreaterEqual(window.void_start, previous_end)
            previous_end = window.void_end

    def test_sidereal_runs_and_tropical_ignores_mode(self):
        sidereal = VoidOfCourseMoonFactory.from_datetime(
            2026, 6, 1, 9, 0, tz_str="Europe/Rome",
            zodiac_type="Sidereal", sidereal_mode="LAHIRI")
        self.assertIn(sidereal.moon_sign, SIGN_CODES)
        self.assertLessEqual(sidereal.void_start, sidereal.void_end)
        tropical = VoidOfCourseMoonFactory.from_datetime(2026, 6, 1, 9, 0, tz_str="Europe/Rome")
        tropical_with_mode = VoidOfCourseMoonFactory.from_datetime(
            2026, 6, 1, 9, 0, tz_str="Europe/Rome", sidereal_mode="LAHIRI")
        self.assertEqual(tropical_with_mode, tropical)


if __name__ == "__main__":
    unittest.main()
