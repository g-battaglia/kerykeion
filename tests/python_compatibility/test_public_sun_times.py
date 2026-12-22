"""Installed public SunTimes checks.

Exercises the public ``SunTimesFactory.from_date`` ingress through the
installed wheel: export surface, ordinary-day shape, polar day/night
flags, high-latitude pairing rules, DST-midnight-gap handling,
validation texts and six geometric twilight crossings. Ephemeris
reads drive the shared native per-call ``rise_set``/``calc_ut``
operations on the explicitly selected native Swiss session. No Python astronomy engine is imported.
"""

import importlib.abc
import inspect
import sys
import unittest
from datetime import timezone
from unittest.mock import patch
from zoneinfo import ZoneInfo


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import SunTimesFactory  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import SunTimesModel  # noqa: E402
from kerykeion.sun_times.factory import SunTimesFactory as DirectFactory  # noqa: E402


ROME = dict(latitude=41.9028, longitude=12.4964, tz_str="Europe/Rome")
TROMSO = dict(latitude=69.6492, longitude=18.9553, tz_str="Europe/Oslo")


class PublicSunTimesTests(unittest.TestCase):
    """Public SunTimes ingress preserves the pinned factory contract."""

    def test_export_surface(self):
        import kerykeion
        import kerykeion.sun_times
        self.assertIs(kerykeion.SunTimesFactory, kerykeion.sun_times.SunTimesFactory)
        self.assertIs(kerykeion.SunTimesFactory, DirectFactory)
        self.assertEqual(list(kerykeion.sun_times.__all__), ["SunTimesFactory"])
        self.assertIn("SunTimesFactory", kerykeion.__all__)
        self.assertTrue(inspect.ismethod(SunTimesFactory.from_date))
        params = inspect.signature(SunTimesFactory.from_date).parameters
        self.assertEqual(list(params)[:3], ["year", "month", "day"])
        for name in ("latitude", "longitude", "tz_str"):
            self.assertEqual(params[name].kind, inspect.Parameter.KEYWORD_ONLY)
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_rome_late_may_shape(self):
        model = SunTimesFactory.from_date(2026, 5, 28, **ROME)
        self.assertIsInstance(model, SunTimesModel)
        self.assertEqual(model.date, "2026-05-28")
        self.assertEqual(model.timezone, "Europe/Rome")
        self.assertFalse(model.is_polar_day)
        self.assertFalse(model.is_polar_night)
        self.assertIsNotNone(model.sunrise)
        self.assertIsNotNone(model.sunset)
        self.assertIsNotNone(model.solar_noon)
        self.assertLess(model.sunrise, model.solar_noon)
        self.assertLess(model.solar_noon, model.sunset)
        self.assertEqual(model.day_length, model.sunset - model.sunrise)
        hours = model.day_length.total_seconds() / 3600
        self.assertGreater(hours, 14.0)
        self.assertLess(hours, 15.5)
        for stamp in (model.sunrise, model.sunset, model.solar_noon):
            self.assertEqual(stamp.tzinfo, timezone.utc)

    def test_polar_day_reports_noon(self):
        model = SunTimesFactory.from_date(2026, 6, 21, **TROMSO)
        self.assertTrue(model.is_polar_day)
        self.assertFalse(model.is_polar_night)
        self.assertIsNone(model.sunrise)
        self.assertIsNone(model.sunset)
        self.assertIsNone(model.day_length)
        self.assertIsNotNone(model.solar_noon)

    def test_polar_night(self):
        model = SunTimesFactory.from_date(2026, 12, 21, **TROMSO)
        self.assertTrue(model.is_polar_night)
        self.assertFalse(model.is_polar_day)
        self.assertIsNone(model.sunrise)
        self.assertIsNone(model.sunset)
        self.assertIsNone(model.day_length)

    def test_high_latitude_transition_pairs_sunset_after_sunrise(self):
        model = SunTimesFactory.from_date(2026, 5, 17, **TROMSO)
        self.assertIsNotNone(model.sunrise)
        self.assertIsNotNone(model.sunset)
        self.assertLess(model.sunrise, model.sunset)
        self.assertEqual(model.day_length, model.sunset - model.sunrise)

    def test_sunset_after_local_midnight_is_not_nulled(self):
        model = SunTimesFactory.from_date(
            2026, 5, 19, latitude=69.0, longitude=18.0, tz_str="Europe/Oslo"
        )
        self.assertFalse(model.is_polar_day)
        self.assertFalse(model.is_polar_night)
        self.assertIsNotNone(model.sunrise)
        self.assertIsNotNone(model.sunset)
        self.assertIsNotNone(model.day_length)
        self.assertIsNotNone(model.solar_noon)
        self.assertGreater(model.sunset, model.sunrise)
        self.assertGreater(model.day_length.total_seconds(), 20 * 3600)

    def test_twilight_order_and_polar_independent_absence(self):
        model = SunTimesFactory.from_date(2026, 5, 28, **ROME)
        stamps = (
            model.astronomical_dawn, model.nautical_dawn, model.civil_dawn,
            model.sunrise, model.sunset, model.civil_dusk,
            model.nautical_dusk, model.astronomical_dusk,
        )
        self.assertTrue(all(stamp is not None for stamp in stamps))
        self.assertEqual(list(stamps), sorted(stamps))
        self.assertTrue(all(stamp.tzinfo == timezone.utc for stamp in stamps))
        polar = SunTimesFactory.from_date(2026, 6, 21, **TROMSO)
        for field in ("civil_dawn", "civil_dusk", "nautical_dawn", "nautical_dusk", "astronomical_dawn", "astronomical_dusk"):
            self.assertIsNone(getattr(polar, field), field)
        winter = SunTimesFactory.from_date(2026, 12, 21, **TROMSO)
        self.assertTrue(winter.is_polar_night)
        self.assertIsNotNone(winter.civil_dawn)
        self.assertIsNotNone(winter.civil_dusk)

    def test_twilight_strict_bounds_read_order_and_independent_failure(self):
        from kerykeion.sun_times import factory
        from kerykeion.sun_times import utils as sun_utils
        tz = ZoneInfo("Europe/Rome")
        start = factory.local_midnight_julian_day(2026, 5, 28, tz)
        end = factory.local_midnight_julian_day(2026, 5, 29, tz)
        values = [start + 0.1, end + 0.5, end, end + 0.4, RuntimeError("polar"), start + 0.9]
        def raw_crossing(*args, **kwargs):
            value = values.pop(0)
            if isinstance(value, BaseException):
                raise value
            return 0, (value,)
        with patch.object(backend.ephe, "rise_trans", side_effect=raw_crossing) as crossing:
            with self.assertLogs("kerykeion.sun_times.utils", level="DEBUG") as logs:
                result = factory.compute_twilight_events(2026, 5, 28, 41.9, 12.5, tz)
        self.assertIsNotNone(result.civil_dawn)
        self.assertIsNone(result.civil_dusk)
        self.assertIsNone(result.nautical_dawn)
        self.assertGreater(result.nautical_dusk, factory.julian_day_to_utc(end))
        self.assertIsNone(result.astronomical_dawn)
        self.assertIsNotNone(result.astronomical_dusk)
        self.assertIn("Twilight rise/set unavailable (expected for polar geometry): polar", logs.output[0])
        self.assertEqual(
            [call.args[:3] for call in crossing.call_args_list],
            [(start, backend.ephe.SUN, getattr(backend.ephe, "CALC_RISE", getattr(backend.ephe, "SE_CALC_RISE", 1)) | getattr(backend.ephe, "BIT_CIVIL_TWILIGHT", 1024)),
             (start + 0.5, backend.ephe.SUN, getattr(backend.ephe, "CALC_SET", getattr(backend.ephe, "SE_CALC_SET", 2)) | getattr(backend.ephe, "BIT_CIVIL_TWILIGHT", 1024)),
             (start, backend.ephe.SUN, getattr(backend.ephe, "CALC_RISE", getattr(backend.ephe, "SE_CALC_RISE", 1)) | getattr(backend.ephe, "BIT_NAUTIC_TWILIGHT", 2048)),
             (start + 0.5, backend.ephe.SUN, getattr(backend.ephe, "CALC_SET", getattr(backend.ephe, "SE_CALC_SET", 2)) | getattr(backend.ephe, "BIT_NAUTIC_TWILIGHT", 2048)),
             (start, backend.ephe.SUN, getattr(backend.ephe, "CALC_RISE", getattr(backend.ephe, "SE_CALC_RISE", 1)) | getattr(backend.ephe, "BIT_ASTRO_TWILIGHT", 4096)),
             (start + 0.5, backend.ephe.SUN, getattr(backend.ephe, "CALC_SET", getattr(backend.ephe, "SE_CALC_SET", 2)) | getattr(backend.ephe, "BIT_ASTRO_TWILIGHT", 4096))],
        )

    def test_twilight_preserves_dst_half_day_seeds(self):
        from kerykeion.sun_times import factory
        tz = ZoneInfo("Europe/Rome")
        start = factory.local_midnight_julian_day(2026, 3, 29, tz)
        end = factory.local_midnight_julian_day(2026, 3, 30, tz)
        self.assertAlmostEqual((end - start) * 24.0, 23.0, places=7)
        def search(seed, body, rsmi, geopos, *, atpress, attemp, flags):
            return 0, (seed + 0.01,)
        with patch.object(backend.ephe, "rise_trans", side_effect=search) as crossing:
            result = factory.compute_twilight_events(2026, 3, 29, 41.9, 12.5, tz)
        self.assertEqual(crossing.call_args_list[1].args[0], start + 0.5)
        self.assertIsNotNone(result.civil_dusk)

    def test_coordinate_validation_texts(self):
        with self.assertRaises(KerykeionException) as ctx:
            SunTimesFactory.from_date(2026, 5, 28, latitude=91.0, longitude=0.0, tz_str="Europe/Rome")
        self.assertIn("Latitude 91 is out of range", str(ctx.exception))
        with self.assertRaises(KerykeionException) as ctx:
            SunTimesFactory.from_date(2026, 5, 28, latitude=0.0, longitude=200.0, tz_str="Europe/Rome")
        self.assertIn("Longitude 200 is out of range", str(ctx.exception))
        with self.assertRaises(KerykeionException):
            SunTimesFactory.from_date(2026, 5, 28, **{**ROME, "tz_str": "Bad/Zone"})

    def test_dst_midnight_gap_sao_paulo(self):
        model = SunTimesFactory.from_date(
            2018, 11, 4, latitude=-23.5505, longitude=-46.6333, tz_str="America/Sao_Paulo"
        )
        self.assertIsNotNone(model.sunrise)
        self.assertIsNotNone(model.sunset)
        self.assertLess(model.sunrise, model.solar_noon)
        self.assertLess(model.solar_noon, model.sunset)
        hours = model.day_length.total_seconds() / 3600
        self.assertGreater(hours, 12.0)
        self.assertLess(hours, 14.0)

    def test_invalid_civil_date_refused(self):
        with self.assertRaises(KerykeionException):
            SunTimesFactory.from_date(2026, 2, 30, **ROME)


if __name__ == "__main__":
    unittest.main()
