"""Installed public planetary-hours checks.

Exercises the public ``PlanetaryHoursFactory.from_datetime`` ingress
through the installed wheel: export surface, ordinary-day shape,
weekday rulership, pre-sunrise previous-day membership, Chaldean hour
contiguity, polar refusal and validation texts. Ephemeris reads drive
the shared sun-events helper (per-call ``rise_set`` plus transit) on
the native Swiss session. No Python astronomy engine is imported.
"""

import importlib.abc
import inspect
import sys
import unittest
from datetime import timezone


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import PlanetaryHoursFactory  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import PlanetaryHoursModel  # noqa: E402
from kerykeion.planetary_hours.factory import (  # noqa: E402
    PlanetaryHoursFactory as DirectFactory,
)


ROME = dict(latitude=41.9028, longitude=12.4964, tz_str="Europe/Rome")
TROMSO = dict(latitude=69.6492, longitude=18.9553, tz_str="Europe/Oslo")
_POLAR_MESSAGE = (
    "Planetary hours are undefined when the Sun does not rise and set (polar day/night) at this location and date."
)


class PublicPlanetaryHoursTests(unittest.TestCase):
    """Public planetary-hours ingress preserves the pinned factory contract."""

    def test_export_surface(self):
        import kerykeion
        import kerykeion.planetary_hours
        self.assertIs(kerykeion.PlanetaryHoursFactory, kerykeion.planetary_hours.PlanetaryHoursFactory)
        self.assertIs(kerykeion.PlanetaryHoursFactory, DirectFactory)
        self.assertEqual(list(kerykeion.planetary_hours.__all__), ["PlanetaryHoursFactory"])
        self.assertIn("PlanetaryHoursFactory", kerykeion.__all__)
        self.assertTrue(inspect.ismethod(PlanetaryHoursFactory.from_datetime))
        params = inspect.signature(PlanetaryHoursFactory.from_datetime).parameters
        self.assertEqual(list(params)[:5], ["year", "month", "day", "hour", "minute"])
        self.assertEqual(params["minute"].default, 0)
        self.assertNotEqual(params["minute"].kind, inspect.Parameter.KEYWORD_ONLY)
        for name in ("latitude", "longitude", "tz_str"):
            self.assertEqual(params[name].kind, inspect.Parameter.KEYWORD_ONLY)
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_ordinary_day_shape(self):
        model = PlanetaryHoursFactory.from_datetime(2026, 5, 28, 11, 30, **ROME)
        self.assertIsInstance(model, PlanetaryHoursModel)
        # 2026-05-28 is a Thursday, ruled by Jupiter.
        self.assertEqual(model.date, "2026-05-28")
        self.assertEqual(model.day_ruler, "Jupiter")
        self.assertEqual(len(model.hours), 24)
        self.assertLess(model.sunrise, model.sunset)
        self.assertLess(model.sunset, model.next_sunrise)
        self.assertEqual(model.hours[0].start, model.sunrise)
        self.assertEqual(model.hours[-1].end, model.next_sunrise)
        for stamp in (model.sunrise, model.sunset, model.next_sunrise):
            self.assertEqual(stamp.tzinfo, timezone.utc)

    def test_current_hour_selection(self):
        model = PlanetaryHoursFactory.from_datetime(2026, 5, 28, 11, 30, **ROME)
        current = model.hours[model.current_index - 1]
        self.assertEqual(current.ruler, model.current_ruler)
        self.assertEqual(model.current_index, current.index)
        from zoneinfo import ZoneInfo
        moment = (
            __import__("datetime").datetime(2026, 5, 28, 11, 30, tzinfo=ZoneInfo("Europe/Rome"))
            .astimezone(timezone.utc)
        )
        self.assertLessEqual(current.start, moment)
        self.assertGreater(current.end, moment)

    def test_day_night_halves_and_contiguity(self):
        model = PlanetaryHoursFactory.from_datetime(2026, 5, 28, 11, 30, **ROME)
        day_hours = model.hours[:12]
        night_hours = model.hours[12:]
        self.assertTrue(all(h.is_diurnal for h in day_hours))
        self.assertTrue(all(not h.is_diurnal for h in night_hours))
        self.assertEqual([h.index for h in model.hours], list(range(1, 25)))
        for first, second in zip(model.hours, model.hours[1:]):
            self.assertEqual(first.end, second.start)
        self.assertEqual(model.hours[11].end, model.sunset)
        order = ("Saturn", "Jupiter", "Mars", "Sun", "Venus", "Mercury", "Moon")
        start = order.index(model.day_ruler)
        for i, hour in enumerate(model.hours):
            self.assertEqual(hour.ruler, order[(start + i) % len(order)])

    def test_before_sunrise_belongs_to_previous_day(self):
        model = PlanetaryHoursFactory.from_datetime(2026, 5, 28, 4, 0, **ROME)
        # 04:00 local precedes the ~05:39 local sunrise, so the moment is
        # still in the previous planetary day (Wednesday, ruled by Mercury).
        self.assertEqual(model.date, "2026-05-27")
        self.assertEqual(model.day_ruler, "Mercury")

    def test_polar_day_refused(self):
        with self.assertRaises(KerykeionException) as ctx:
            PlanetaryHoursFactory.from_datetime(2026, 6, 21, 12, 0, **TROMSO)
        self.assertEqual(str(ctx.exception), _POLAR_MESSAGE)

    def test_coordinate_validation_texts(self):
        with self.assertRaises(KerykeionException) as ctx:
            PlanetaryHoursFactory.from_datetime(
                2026, 5, 28, 12, latitude=91.0, longitude=0.0, tz_str="Europe/Rome"
            )
        self.assertIn("Latitude 91 is out of range", str(ctx.exception))
        with self.assertRaises(KerykeionException) as ctx:
            PlanetaryHoursFactory.from_datetime(
                2026, 5, 28, 12, latitude=0.0, longitude=200.0, tz_str="Europe/Rome"
            )
        self.assertIn("Longitude 200 is out of range", str(ctx.exception))
        with self.assertRaises(KerykeionException):
            PlanetaryHoursFactory.from_datetime(2026, 5, 28, 12, **{**ROME, "tz_str": "Bad/Zone"})

    def test_range_edge_refused(self):
        with self.assertRaises(KerykeionException):
            PlanetaryHoursFactory.from_datetime(
                9999, 12, 31, 23, 0, latitude=0.0, longitude=0.0, tz_str="Etc/GMT"
            )


if __name__ == "__main__":
    unittest.main()
