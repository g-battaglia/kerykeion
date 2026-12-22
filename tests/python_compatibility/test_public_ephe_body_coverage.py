"""Installed body-coverage checks, not full Python 1:1 acceptance.

Exercises the ``get_body_coverage`` read end of the provenance harvest on
the shared native boundary through the installed wheel: the analytical
selection publishes no per-body inventory (``AttributeError`` like a
backend without the channel), while the explicit LEB selection serves the
advisory window behind one native body id (Sun 0, Moon 1, ...) as a plain
dict with the producer's verbatim grade and raw stored Julian-Day bounds.
Unknown or inventoried-out ids answer ``None`` — unavailable metadata,
never a fabricated window — and the served Sun window matches the
coverage the subject factory copies onto the natal Sun point. Bad id/instant
types fail with ``ValueError`` before any backend call, and a closed handle
refuses. No Python astronomy engine is imported.
"""

import importlib.abc
import math
import sys
import unittest
from pathlib import Path

from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, real_backend, select_real_backend


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402

LEB_FILE = str(DEFAULT_LEB_FILE)

#: Ordinary civil instant (UT Julian Day) inside the base-image span.
SAMPLE_JD = 2449854.5


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicBodyCoverageTests(unittest.TestCase):
    """Per-body coverage follows the serving selection."""

    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_analytical_has_no_coverage_channel(self):
        if real_backend() == "libephemeris":
            self.assertIsNotNone(backend.ephe.get_body_coverage(0, SAMPLE_JD))
            return
        with self.assertRaises(AttributeError):
            backend.ephe.get_body_coverage(0, SAMPLE_JD)

    def test_non_int_body_id_rejected(self):
        for bad in ("0", 0.0, None, True):
            with self.assertRaises(ValueError):
                backend.ephe.get_body_coverage(bad, SAMPLE_JD)

    def test_non_finite_instant_rejected(self):
        for bad in (math.nan, math.inf, "2449854.5", None, True):
            with self.assertRaises(ValueError):
                backend.ephe.get_body_coverage(0, bad)

    @unittest.skipUnless(leb_available(), "needs explicit LEB file")
    def test_leb_serves_sun_window(self):
        backend.ephe.select_leb(LEB_FILE)
        window = backend.ephe.get_body_coverage(0, SAMPLE_JD)
        self.assertIsInstance(window, dict)
        self.assertEqual(
            set(window),
            {"precision_class", "jd_start", "jd_end", "reviewed"},
        )
        self.assertIsInstance(window["precision_class"], str)
        self.assertLessEqual(window["jd_start"], SAMPLE_JD)
        self.assertGreaterEqual(window["jd_end"], SAMPLE_JD)
        self.assertIsInstance(window["reviewed"], bool)

    @unittest.skipUnless(real_backend() == "libephemeris", "requires the LibEphemeris position API")
    def test_body_errors_distinguish_missing_sources_from_unknown_identifiers(self):
        ephe = backend.ephe
        inventory = ephe.get_leb_inventory()
        for method in (ephe.calc_ut, ephe.calc):
            with self.subTest(method=method.__name__, body=9501):
                # The SDK recognizes this moon but cannot serve it from LEB.
                with self.assertRaises(ephe.Error) as raised:
                    method(SAMPLE_JD, 9501, 258)
                self.assertIs(type(raised.exception), ephe.Error)
                self.assertIn("'jpl_source_access'", str(raised.exception))
                self.assertEqual(raised.exception.args, (str(raised.exception),))

        for method, args, body, message in (
            (ephe.calc_ut, (999999,), 999999, "body 999999 not in LEB file"),
            (ephe.calc, (999999,), 999999, "body 999999 not in LEB file"),
            (ephe.calc, (-1234,), -1234, "body -1234 not in LEB file"),
            (ephe.calc_pctr, (9501, 4), 9501, "unknown body ID: 9501"),
            (ephe.calc_pctr, (4, 999999), 999999, "unknown body ID: 999999"),
        ):
            with self.subTest(method=method.__name__, args=args):
                with self.assertRaises(ephe.Error) as raised:
                    method(SAMPLE_JD, *args)
                error = raised.exception
                self.assertIs(type(error), ephe.UnknownBodyError)
                self.assertIsInstance(error, ephe.DataNotFoundError)
                self.assertEqual(error.body_id, body)
                self.assertEqual(error.args, (message,))
                self.assertEqual(error.message, message)
        self.assertEqual(ephe.get_leb_inventory(), inventory)

    def test_range_errors_preserve_the_producer_day_and_window(self):
        ephe = backend.ephe
        if real_backend() == "swisseph":
            self.assertFalse(hasattr(ephe, "EphemerisRangeError"))
            return

        # Read the selected window, not a fixed date from a particular tier.
        window = ephe.get_body_coverage(0, SAMPLE_JD)
        start, end = window["jd_start"], window["jd_end"]
        for method, args, body in (
            (ephe.calc_ut, (1, 258), 1),
            (ephe.calc, (0, 258), 0),
            (ephe.calc_pctr, (4, 5, 258), 4),
            (ephe.time_equ, (), 0),
        ):
            for day in (start - 1.0, end + 1.0):
                with self.subTest(method=method.__name__, day=day):
                    with self.assertRaises(ephe.Error) as raised:
                        method(day, *args)
                    error = raised.exception
                    self.assertIs(type(error), ephe.EphemerisRangeError)
                    self.assertIsInstance(error, ephe.CalculationError)
                    self.assertEqual(error.args, (error.message,))
                    self.assertEqual((error.requested_jd, error.start_jd, error.end_jd), (day, start, end))
                    self.assertEqual(error.body_id, body)
                    self.assertIn(f"JD {day} outside ephemeris range", str(error))
                    self.assertIsNone(error.ephemeris_file)
                    self.assertIsNone(error.body_name)
                    self.assertIsNone(error.start_date)
                    self.assertIsNone(error.end_date)
        self.assertEqual(ephe.get_body_coverage(0, SAMPLE_JD), window)

    @unittest.skipUnless(leb_available(), "needs explicit LEB file")
    def test_lib_exception_classes_follow_selection_without_opening_a_session(self):
        ephe = backend.ephe
        imported = backend.BACKEND_NAME

        def check_classes(selected):
            self.assertEqual(backend.BACKEND_NAME, imported)
            self.assertEqual(ephe.selected_backend, selected)
            for name in ("EphemerisRangeError", "SPKRequiredError"):
                with self.subTest(selected=selected, name=name, closed=ephe.is_closed):
                    if selected == "leb":
                        self.assertIs(getattr(ephe, name), getattr(backend, name))
                    else:
                        self.assertFalse(hasattr(ephe, name))

        ephe.select_leb(LEB_FILE)
        check_classes("leb")
        ephe.close()
        try:
            check_classes("leb")
            self.assertTrue(ephe.is_closed)
        finally:
            ephe.reopen()
        try:
            ephe.select_analytical()
        except RuntimeError as error:
            self.assertEqual(str(error), "native Swiss backend is unavailable in this build")
            check_classes("leb")
        else:
            check_classes("analytical")
            ephe.select_swiss()
            check_classes("swiss")
            ephe.select_leb(LEB_FILE)
            check_classes("leb")

        day = ephe.get_body_coverage(14, SAMPLE_JD)["jd_start"] - 1.0
        with self.assertRaises(ephe.Error) as raised:
            ephe.fixstar_ut("Spica", day)
        self.assertIs(type(raised.exception), backend.EphemerisRangeError)
        self.assertEqual(raised.exception.body_id, 14)

    @unittest.skipUnless(leb_available(), "needs explicit LEB file")
    def test_unknown_body_id_answers_none(self):
        backend.ephe.select_leb(LEB_FILE)
        self.assertIsNone(backend.ephe.get_body_coverage(999_999_999, SAMPLE_JD))

    @unittest.skipUnless(leb_available(), "needs explicit LEB file")
    def test_reopening_retains_the_selected_window(self):
        backend.ephe.select_leb(LEB_FILE)
        expected = backend.ephe.get_body_coverage(0, SAMPLE_JD)
        backend.ephe.close()
        backend.ephe.reopen()
        self.assertIsNotNone(expected)
        self.assertEqual(backend.ephe.get_body_coverage(0, SAMPLE_JD), expected)

    @unittest.skipUnless(leb_available(), "needs explicit LEB file")
    def test_window_matches_subject_harvest(self):
        from kerykeion.astrological_subject.factory import (
            AstrologicalSubjectFactory,
        )

        backend.ephe.select_leb(LEB_FILE)
        subject = AstrologicalSubjectFactory.from_birth_data(
            "Coverage",
            1990,
            5,
            15,
            12,
            0,
            "London",
            "GB",
            lng=0.0,
            lat=51.5,
            tz_str="Europe/London",
        )
        window = backend.ephe.get_body_coverage(0, subject.julian_day)
        self.assertIsNotNone(window)
        self.assertEqual(subject.sun.precision_class, window["precision_class"])
        self.assertEqual(
            subject.sun.ephemeris_coverage_start_jd, window["jd_start"]
        )
        self.assertEqual(subject.sun.ephemeris_coverage_end_jd, window["jd_end"])
        self.assertEqual(subject.sun.source_reviewed, window["reviewed"])

    @unittest.skipUnless(leb_available(), "needs explicit LEB file")
    def test_closed_handle_refuses_coverage(self):
        backend.ephe.select_leb(LEB_FILE)
        backend.ephe.close()
        try:
            with self.assertRaises(backend.EpheSessionClosedError):
                backend.ephe.get_body_coverage(0, SAMPLE_JD)
        finally:
            backend.ephe.reopen()


if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
