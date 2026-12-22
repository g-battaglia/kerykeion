"""Installed public heliacal-factory checks, not full Python 1:1 acceptance.

Exercises ``HeliacalFactory.next_heliacal_rising`` / ``search_events``
through the installed wheel: source-exact signatures/defaults,
validation order and error texts, count guards, planet canonicalization,
inner/outer event-type restriction, interleaved chronological merge over
the shared per-call heliacal operation, per-call agreement,
closed-handle lifecycle and explicit LEB serving. No Python astronomy
engine is imported; the analytical selection is explicitly labeled, not
default LibEphemeris parity. Remaining families (tracing, data
discovery, non-LEB modes) stay open.
"""

import argparse
import importlib.abc
import inspect
import math
import re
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
import kerykeion  # noqa: E402
from kerykeion import HeliacalFactory  # noqa: E402
from kerykeion.heliacal import (  # noqa: E402
    EVENING_FIRST,
    HELIACAL_RISING,
    HELIACAL_SETTING,
    MORNING_LAST,
    HeliacalEventModel,
    HeliacalFactory as DirectFactory,
)
from kerykeion.ephemeris_backend import backend  # noqa: E402
from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, real_backend, select_real_backend  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402

LEB_FILE = str(DEFAULT_LEB_FILE)

# 2024-01-01 00:00 UT: a Venus heliacal rising stands ahead over Rome;
# the same anchor proves Some on the sealed LEB side.
JD_2024 = 2460310.5
VENUS = "Venus"
ROME_LAT = 41.9
ROME_LNG = 12.5
ROME_GEOPOS = (ROME_LNG, ROME_LAT, 0.0)

# Source EVENT_TYPE_LABELS values, lowercase unlike the occultation set.
HELIACAL_EVENTS = {"heliacal_rising", "heliacal_setting", "evening_first", "morning_last"}
DATE_STAMP = re.compile(r"^-?\d{4,}-\d{2}-\d{2}$")


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicHeliacalFactoryTests(unittest.TestCase):
    """Public heliacal ingress searches through the shared native boundary."""

    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_export_surface_signatures_and_constants(self):
        self.assertIs(kerykeion.HeliacalFactory, HeliacalFactory)
        self.assertIs(DirectFactory, HeliacalFactory)
        self.assertIn("HeliacalFactory", kerykeion.__all__)
        self.assertEqual((HELIACAL_RISING, HELIACAL_SETTING, EVENING_FIRST, MORNING_LAST), (1, 2, 3, 4))
        params = inspect.signature(HeliacalFactory().next_heliacal_rising).parameters
        self.assertEqual(
            list(params),
            ["julian_day", "planet_name_or_star", "geopos", "atmo", "observer",
             "lat", "lng", "altitude"],
        )
        for name in ("geopos", "atmo", "observer", "lat", "lng", "altitude"):
            self.assertIsNone(params[name].default)
        self.assertIs(params["lat"].kind, inspect.Parameter.KEYWORD_ONLY)
        params = inspect.signature(HeliacalFactory().search_events).parameters
        self.assertEqual(params["count"].default, 5)
        self.assertIsNone(params["planets"].default)
        self.assertIsNone(params["event_types"].default)
        # The lazy schemas home now resolves to the landed model.
        import kerykeion.schemas as schemas

        self.assertIs(schemas.HeliacalEventModel, HeliacalEventModel)

    def test_next_rising_shape(self):
        factory = HeliacalFactory()
        event = factory.next_heliacal_rising(JD_2024, VENUS, geopos=ROME_GEOPOS)
        self.assertIsInstance(event, HeliacalEventModel)
        self.assertEqual(event.event_type, "heliacal_rising")
        self.assertEqual(event.planet_name, VENUS)
        self.assertTrue(math.isfinite(event.julian_day))
        self.assertGreater(event.julian_day, JD_2024)
        self.assertLessEqual(event.julian_day - JD_2024, 800.0)
        self.assertRegex(event.datestamp, DATE_STAMP)

    def test_next_rising_agrees_with_per_call(self):
        factory = HeliacalFactory()
        event = factory.next_heliacal_rising(
            JD_2024, VENUS, lat=ROME_LAT, lng=ROME_LNG
        )
        hit = backend.ephe.heliacal(JD_2024, VENUS, HELIACAL_RISING, ROME_LAT, ROME_LNG)
        self.assertIsNotNone(hit)
        assert hit is not None
        from kerykeion.heliacal.factory import DEFAULT_ATMO, DEFAULT_OBSERVER
        # The factory installs its own data context; reproduce that context
        # before the independent raw read rather than comparing another path.
        with backend.ephemeris_session(ephe_path=None):
            raw = backend.ephe.heliacal_ut(JD_2024, ROME_GEOPOS, DEFAULT_ATMO,
                                          DEFAULT_OBSERVER, 'Venus', HELIACAL_RISING, 0)
        self.assertAlmostEqual(event.julian_day, raw[0], places=9)
        # The analytical Swiss owner uses the SDK's Moshier source flag.
        native_flags = 4 if real_backend() == "swisseph" else 0
        native = backend.ephe.heliacal_ut(JD_2024, ROME_GEOPOS, DEFAULT_ATMO,
                                         DEFAULT_OBSERVER, VENUS, HELIACAL_RISING, native_flags)
        self.assertEqual(set(hit), {"julian_day", "event"})
        self.assertLessEqual(abs(hit['julian_day'] - native[0]), 1e-9)
        self.assertEqual(event.event_type, hit["event"])
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_geopos_and_keyword_forms_agree(self):
        factory = HeliacalFactory()
        via_geopos = factory.next_heliacal_rising(JD_2024, VENUS, geopos=ROME_GEOPOS)
        via_keywords = factory.next_heliacal_rising(
            JD_2024, VENUS, lat=ROME_LAT, lng=ROME_LNG
        )
        self.assertEqual(via_geopos.julian_day, via_keywords.julian_day)
        with_altitude = factory.next_heliacal_rising(
            JD_2024, VENUS, lat=ROME_LAT, lng=ROME_LNG, altitude=50.0
        )
        self.assertTrue(math.isfinite(with_altitude.julian_day))

    def test_validation_order_and_texts(self):
        factory = HeliacalFactory()
        with self.assertRaises(ValueError):
            factory.next_heliacal_rising(float("nan"), VENUS, geopos=ROME_GEOPOS)
        with self.assertRaises(KerykeionException) as caught:
            factory.next_heliacal_rising(
                JD_2024, VENUS, geopos=ROME_GEOPOS, atmo=(1.0, 2.0, 3.0)
            )
        self.assertIn("atmo must contain exactly 4", str(caught.exception))
        with self.assertRaises(KerykeionException):
            factory.next_heliacal_rising(
                JD_2024, VENUS, geopos=ROME_GEOPOS, observer=(1.0,) * 5
            )
        with self.assertRaises(KerykeionException) as caught:
            factory.next_heliacal_rising(
                JD_2024, VENUS, geopos=ROME_GEOPOS, lat=ROME_LAT
            )
        self.assertIn("not both", str(caught.exception))
        with self.assertRaises(KerykeionException) as caught:
            factory.next_heliacal_rising(JD_2024, VENUS)
        self.assertIn("Observer position required", str(caught.exception))
        with self.assertRaises(KerykeionException):
            factory.next_heliacal_rising(JD_2024, VENUS, geopos=(ROME_LNG, 91.0, 0.0))
        with self.assertRaises(KerykeionException):
            factory.next_heliacal_rising(JD_2024, VENUS, geopos=(200.0, ROME_LAT, 0.0))

    def test_no_event_raises_actionable_error(self):
        factory = HeliacalFactory()
        with self.assertRaises(KerykeionException) as caught:
            factory.next_heliacal_rising(JD_2024, "NoSuchStar", geopos=ROME_GEOPOS)
        self.assertIn("No heliacal rising found for 'NoSuchStar'", str(caught.exception))
        self.assertIn("JD 2460310.50000", str(caught.exception))

    def test_search_events_shape_and_order(self):
        factory = HeliacalFactory()
        events = factory.search_events(
            JD_2024, geopos=ROME_GEOPOS, count=2, planets=["Venus"]
        )
        self.assertEqual(len(events), 2)
        for event in events:
            self.assertIsInstance(event, HeliacalEventModel)
            self.assertEqual(event.planet_name, "Venus")
            self.assertIn(event.event_type, HELIACAL_EVENTS)
            self.assertTrue(math.isfinite(event.julian_day))
            self.assertGreater(event.julian_day, JD_2024)
            self.assertRegex(event.datestamp, DATE_STAMP)
        jds = [event.julian_day for event in events]
        self.assertEqual(jds, sorted(jds))

    def test_search_events_canonicalizes_and_restricts(self):
        factory = HeliacalFactory()
        events = factory.search_events(
            JD_2024, geopos=ROME_GEOPOS, count=1, planets=["venus"]
        )
        self.assertEqual(events[0].planet_name, "Venus")
        # Outer planets support only rising/setting: no combos, no calls.
        self.assertEqual(
            factory.search_events(
                JD_2024,
                geopos=ROME_GEOPOS,
                count=5,
                planets=["Saturn"],
                event_types=[EVENING_FIRST, MORNING_LAST],
            ),
            [],
        )
        with self.assertRaises(KerykeionException) as caught:
            factory.search_events(JD_2024, geopos=ROME_GEOPOS, planets=["NoSuchPlanet"])
        self.assertIn("Unknown planet", str(caught.exception))
        with self.assertRaises(KerykeionException):
            factory.search_events(JD_2024, geopos=ROME_GEOPOS, event_types=[9])
        with self.assertRaises(KerykeionException):
            factory.search_events(JD_2024, geopos=ROME_GEOPOS, event_types="12")
        with self.assertRaises(ValueError):
            factory.search_events(JD_2024, geopos=ROME_GEOPOS, count=-1)
        with self.assertRaises(ValueError):
            factory.search_events(JD_2024, geopos=ROME_GEOPOS, count=201)
        self.assertEqual(factory.search_events(JD_2024, geopos=ROME_GEOPOS, count=0), [])

    def test_search_events_custom_atmo_observer_serve(self):
        factory = HeliacalFactory()
        events = factory.search_events(
            JD_2024,
            lat=ROME_LAT,
            lng=ROME_LNG,
            count=1,
            planets=["Venus"],
            event_types=[HELIACAL_RISING],
            atmo=(1013.25, 15.0, 40.0, 0.2),
            observer=(36.0, 1.0, 0.0, 0.0, 0.0, 0.0),
        )
        self.assertEqual(len(events), 1)
        self.assertEqual(events[0].event_type, "heliacal_rising")

    def test_closed_handle_refuses(self):
        factory = HeliacalFactory()
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            factory.next_heliacal_rising(JD_2024, VENUS, geopos=ROME_GEOPOS)
        with self.assertRaises(backend.EpheSessionClosedError):
            factory.search_events(JD_2024, geopos=ROME_GEOPOS, count=1)
        backend.ephe.reopen()
        event = factory.next_heliacal_rising(JD_2024, VENUS, geopos=ROME_GEOPOS)
        self.assertTrue(math.isfinite(event.julian_day))

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves(self):
        backend.ephe.select_leb(LEB_FILE)
        factory = HeliacalFactory()
        event = factory.next_heliacal_rising(JD_2024, VENUS, geopos=ROME_GEOPOS)
        self.assertEqual(event.event_type, "heliacal_rising")
        self.assertTrue(math.isfinite(event.julian_day))
        events = factory.search_events(
            JD_2024, geopos=ROME_GEOPOS, count=1, planets=["Venus"]
        )
        self.assertEqual(len(events), 1)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
