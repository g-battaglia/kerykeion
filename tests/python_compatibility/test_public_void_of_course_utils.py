"""Installed public void-of-course-utils checks, not full Python 1:1 acceptance.

Exercises the importable ``kerykeion.void_of_course_moon.utils`` scan
engine through the installed wheel: module presence (absent before this
slice), single-implementation identity with the factory's engine,
backend-free fast paths (ISO date-only probing, Julian validation and
the empty-range short circuit) and end-to-end agreement between direct
engine calls and ``VoidOfCourseMoonFactory`` over the shared per-call
boundary. No Python astronomy engine is imported; the analytical
selection is explicitly labeled, not default LibEphemeris parity.
"""

import argparse
import importlib
import importlib.abc
import inspect
import sys
from datetime import datetime, timezone
from pathlib import Path
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
import kerykeion  # noqa: E402
from kerykeion import VoidOfCourseMoonFactory  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, select_real_backend
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.literals import SIGN_CODES  # noqa: E402
from kerykeion.utilities import datetime_to_julian  # noqa: E402
from kerykeion.void_of_course_moon import utils as voc_utils  # noqa: E402
from kerykeion.void_of_course_moon import factory as voc_factory  # noqa: E402
from kerykeion.void_of_course_moon.utils import (  # noqa: E402
    compute_void_of_course,
    compute_void_windows,
)

LEB_FILE = str(DEFAULT_LEB_FILE)
BASE_IFLAG = backend.ephe.FLG_SWIEPH | backend.ephe.FLG_SPEED


def leb_available():
    return Path(LEB_FILE).is_file()


def rome_moment_utc():
    """The 2026-06-01 09:00 Europe/Rome probe as an aware UTC datetime."""
    return voc_factory.localize_datetime(
        2026, 6, 1, 9, 0, tz=voc_factory.resolve_timezone("Europe/Rome")
    ).astimezone(timezone.utc)


class PublicVoidOfCourseUtilsTests(unittest.TestCase):
    """The utils void-of-course engine as an importable, shared implementation."""

    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_utils_module_surface(self):
        module = importlib.import_module("kerykeion.void_of_course_moon.utils")
        self.assertIs(module, voc_utils)
        for name in ("VOC_BODIES", "PTOLEMAIC_ASPECTS", "AspectEvent",
                     "VoidOfCourseResult", "VoidWindow",
                     "compute_void_of_course", "compute_void_windows"):
            self.assertTrue(hasattr(module, name), name)
        self.assertTrue(callable(compute_void_of_course))
        self.assertTrue(callable(compute_void_windows))
        for function, names in (
            (compute_void_of_course, ("moment_utc", "iflag")),
            (compute_void_windows, ("start_jd", "end_jd", "iflag")),
        ):
            parameters = inspect.signature(function).parameters
            self.assertEqual(tuple(parameters), names)
            for parameter in parameters.values():
                self.assertEqual(parameter.kind, inspect.Parameter.POSITIONAL_OR_KEYWORD)
                self.assertIs(parameter.default, inspect.Parameter.empty)

    def test_single_shared_implementation(self):
        # The factory must consume the utils engine, not a vendored fork:
        # both module attributes are the same object.
        for name in ("AspectEvent", "compute_void_of_course", "compute_void_windows"):
            self.assertIs(getattr(voc_factory, name), getattr(voc_utils, name), name)
        # Civil helpers are the pin-identical homes, re-exported for readers.
        from kerykeion.sun_times import utils as sun_utils  # noqa: E402
        from kerykeion.predictive import utils as predictive_utils  # noqa: E402
        self.assertIs(voc_factory.resolve_timezone, sun_utils.resolve_timezone)
        self.assertIs(voc_factory.localize_datetime, sun_utils.localize_datetime)
        self.assertIs(voc_utils.julian_day_to_utc, sun_utils.julian_day_to_utc)
        self.assertIs(voc_factory.is_iso_date_only, predictive_utils.is_iso_date_only)

    def test_engine_constants_match_pin(self):
        # Pinned kerykeion/void_of_course_moon/utils.py at 6.0.3: six
        # traditional aspecting bodies, five Ptolemaic aspects, Newton
        # convergence at 1e-5 degrees within 6 iterations, mean lunar
        # motion as the non-zero guard.
        self.assertEqual(voc_utils.VOC_BODIES,
                         ("Sun", "Mercury", "Venus", "Mars", "Jupiter", "Saturn"))
        self.assertEqual(voc_utils.PTOLEMAIC_ASPECTS,
                         (("conjunction", 0.0), ("sextile", 60.0), ("square", 90.0),
                          ("trine", 120.0), ("opposition", 180.0)))

    def test_backend_free_fast_paths_need_no_backend(self):
        # ISO date-only probing and Julian validation refuse before any
        # ephemeris read; an inverted range scans nothing.
        self.assertTrue(voc_factory.is_iso_date_only("2026-06-01"))
        self.assertFalse(voc_factory.is_iso_date_only("2026-06-01T09:00:00"))
        self.assertFalse(voc_factory.is_iso_date_only("not-a-date"))
        with self.assertRaises(KerykeionException):
            voc_utils.julian_day_to_utc(float("nan"))
        self.assertEqual(compute_void_windows(2.0, 1.0, BASE_IFLAG), [])
        self.assertEqual(compute_void_windows(1.0, 1.0, BASE_IFLAG), [])

    def test_engine_agrees_with_factory(self):
        moment_utc = rome_moment_utc()
        with backend.ephemeris_session() as iflag:
            direct = compute_void_of_course(moment_utc, iflag)
        model = VoidOfCourseMoonFactory.from_datetime(2026, 6, 1, 9, 0, tz_str="Europe/Rome")
        # Same state through both entry points: one engine, no fork.
        self.assertEqual(model.is_void_of_course, direct.is_void_of_course)
        self.assertEqual(model.moon_sign, SIGN_CODES[direct.moon_sign_index])
        self.assertEqual(model.next_sign, SIGN_CODES[direct.next_sign_index])
        self.assertEqual(model.ingress, direct.ingress)
        self.assertEqual(model.void_start, direct.void_start)
        self.assertEqual(model.void_end, direct.void_end)
        for model_aspect, direct_aspect in (
            (model.last_aspect, direct.last_aspect),
            (model.next_aspect, direct.next_aspect),
        ):
            if direct_aspect is None:
                self.assertIsNone(model_aspect)
            else:
                self.assertIsNotNone(model_aspect)
                assert model_aspect is not None
                self.assertEqual(model_aspect.planet, direct_aspect.planet)
                self.assertEqual(model_aspect.aspect, direct_aspect.aspect)
                self.assertEqual(model_aspect.exact_time, direct_aspect.exact_time)

        start_jd = datetime_to_julian(datetime(2026, 6, 1))
        end_jd = datetime_to_julian(datetime(2026, 6, 8, 23, 59, 59, 999999))
        with backend.ephemeris_session() as iflag:
            direct_windows = compute_void_windows(start_jd, end_jd, iflag)
        collection = VoidOfCourseMoonFactory.from_iso_range("2026-06-01", "2026-06-08")
        self.assertEqual(len(collection.windows), len(direct_windows))
        self.assertGreater(len(collection.windows), 2)
        for model_window, direct_window in zip(collection.windows, direct_windows):
            self.assertEqual(model_window.moon_sign, SIGN_CODES[direct_window.moon_sign_index])
            self.assertEqual(model_window.next_sign, SIGN_CODES[direct_window.next_sign_index])
            self.assertEqual(model_window.void_start, direct_window.void_start)
            self.assertEqual(model_window.void_end, direct_window.void_end)

    @unittest.skipUnless(leb_available(), "explicit LEB file required")
    def test_engine_serves_explicit_leb(self):
        backend.ephe.select_leb(LEB_FILE)
        try:
            moment_utc = rome_moment_utc()
            with backend.ephemeris_session() as iflag:
                direct = compute_void_of_course(moment_utc, iflag)
            self.assertIsNotNone(direct.ingress)
            model = VoidOfCourseMoonFactory.from_datetime(2026, 6, 1, 9, 0, tz_str="Europe/Rome")
            self.assertEqual(model.ingress, direct.ingress)
            self.assertEqual(model.void_start, direct.void_start)
        finally:
            select_real_backend(backend.ephe, analytical=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
