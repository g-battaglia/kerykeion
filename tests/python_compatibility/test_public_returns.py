"""Installed native return ingress: locations, warnings, seeds and crossings.

Online I/O uses the existing native GeoNames client; the Core return tests
supply its typed transport rather than monkeypatching an imported Python class.
"""

from datetime import datetime, timezone
import importlib.abc
import inspect
import sys
import unittest
import warnings


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory, PlanetaryReturnFactory  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.planetary_returns import factory as returns_mod  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import PlanetReturnModel  # noqa: E402
from kerykeion.utilities.core import datetime_to_julian, julian_to_datetime  # noqa: E402





def natal_subject(**overrides):
    """Finite ordinary offline natal subject."""
    options = dict(
        name="Rome",
        year=1990,
        month=6,
        day=15,
        hour=14,
        minute=30,
        lng=12.5,
        lat=41.9,
        tz_str="Europe/Rome",
        online=False,
    )
    options.update(overrides)
    return AstrologicalSubjectFactory.from_birth_data(**options)


def offline_factory(**overrides):
    """Return factory at the natal city, offline."""
    options = dict(lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)
    options.update(overrides)
    return PlanetaryReturnFactory(natal_subject(), **options)


def lon_delta(a, b):
    """Smallest absolute arc between two longitudes, in degrees."""
    return abs(((a - b + 180.0) % 360.0) - 180.0)


class PublicReturnTests(unittest.TestCase):
    """Public return ingress preserves the pinned factory contract."""

    def test_constructor_offline_gates(self):
        with self.assertRaises(KerykeionException) as ctx:
            PlanetaryReturnFactory(natal_subject(), online=False)
        self.assertIn("offline mode", str(ctx.exception))
        with self.assertRaises(KerykeionException) as ctx:
            PlanetaryReturnFactory(natal_subject(), city="Rome", online=True)
        self.assertIn("nation", str(ctx.exception))
        with self.assertRaises(KerykeionException) as ctx:
            PlanetaryReturnFactory(natal_subject(), nation="IT", online=True)
        self.assertIn("city", str(ctx.exception))

    def test_constructor_signature_defaults(self):
        parameters = inspect.signature(PlanetaryReturnFactory.__init__).parameters
        self.assertTrue(parameters["online"].default is True)
        self.assertTrue(parameters["city"].default is None)
        self.assertTrue(parameters["cache_expire_after_days"].default == 30)
        self.assertTrue(parameters["nakshatra_ayanamsa"].default is not None)
        self.assertEqual(
            parameters["nakshatra_ayanamsa"].kind, inspect.Parameter.KEYWORD_ONLY
        )

    def test_solar_return_from_year_shape_and_target(self):
        factory = offline_factory()
        with warnings.catch_warnings():
            warnings.simplefilter("ignore", DeprecationWarning)
            model = factory.next_return_from_year(2024, "Solar")
        self.assertIsInstance(model, PlanetReturnModel)
        self.assertEqual(model.return_type, "Solar")
        self.assertEqual(model.name, "Rome Solar Return")
        self.assertTrue(2024 <= julian_to_datetime(model.julian_day).year <= 2025)
        self.assertLess(lon_delta(model.sun.abs_pos, factory.subject.sun.abs_pos), 0.05)

    def test_solar_return_from_year_deprecated(self):
        factory = offline_factory()
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always", DeprecationWarning)
            by_year = factory.next_return_from_year(2024, "Solar")
        self.assertTrue(
            any("next_return_from_date instead" in str(w.message) for w in caught)
        )
        by_date = factory.next_return_from_date(2024, 1, 1, return_type="Solar")
        self.assertEqual(by_year.julian_day, by_date.julian_day)

    def test_lunar_return_from_date_target(self):
        factory = offline_factory()
        model = factory.next_return_from_date(2024, 1, 15, return_type="Lunar")
        self.assertIsInstance(model, PlanetReturnModel)
        self.assertEqual(model.return_type, "Lunar")
        self.assertEqual(model.name, "Rome Lunar Return")
        instant = julian_to_datetime(model.julian_day)
        self.assertTrue((instant.year, instant.month) >= (2024, 1))
        self.assertLess(
            lon_delta(model.moon.abs_pos, factory.subject.moon.abs_pos), 0.05
        )

    def test_month_and_year_deprecated_wrapper(self):
        factory = offline_factory()
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always", DeprecationWarning)
            model = factory.next_return_from_month_and_year(2024, 1, "Lunar")
        self.assertTrue(
            any("next_return_from_date instead" in str(w.message) for w in caught)
        )
        self.assertEqual(model.return_type, "Lunar")

    def test_invalid_inputs_raise_library_errors(self):
        factory = offline_factory()
        with self.assertRaises(KerykeionException) as ctx:
            factory.next_return_from_date(2024, 1, 15, return_type="Pluto")
        self.assertIn("Invalid return type", str(ctx.exception))
        with self.assertRaises(KerykeionException) as ctx:
            factory.next_return_from_date(2024, 13, return_type="Solar")
        self.assertIn("Invalid month", str(ctx.exception))
        with self.assertRaises(KerykeionException) as ctx:
            factory.next_return_from_date(2024, 2, 30, return_type="Solar")
        self.assertIn("Invalid day", str(ctx.exception))
        with self.assertRaises(KerykeionException) as ctx:
            factory.next_return_from_date(0, 1, 1, return_type="Solar")
        self.assertIn("Invalid year", str(ctx.exception))
        with self.assertRaises(KerykeionException) as ctx:
            factory.next_return_from_iso_formatted_time("not-a-date", "Solar")
        self.assertIn("Invalid ISO timestamp", str(ctx.exception))

    def test_iso_entry_steps_reported_instants(self):
        factory = offline_factory()
        first = factory.next_return_from_iso_formatted_time(
            "2024-01-15T12:00:00", "Solar"
        )
        self.assertEqual(first.return_type, "Solar")
        # Ordering is decided at the reporting resolution (whole seconds):
        # the model's own civil UTC stamp re-seeds the following return.
        # (Seeding from the float Julian Day instead can land up to one
        # second early through float/integer-second representation error.)
        seed = first.iso_formatted_utc_datetime
        second = factory.next_return_from_iso_formatted_time(seed, "Solar")
        self.assertGreater(second.julian_day, first.julian_day)
        self.assertLess(
            lon_delta(second.sun.abs_pos, factory.subject.sun.abs_pos), 0.05
        )

    def test_backwards_search_refused_explicitly(self):
        """Preserve the Swiss refusal and serve the same direction on Lib."""
        factory = offline_factory()
        searches = (
            (
                "Solar", "sun", datetime(2024, 1, 15, 12, tzinfo=timezone.utc),
                lambda: factory.next_return_from_iso_formatted_time(
                    "2024-01-15T12:00:00", "Solar", backwards=True,
                ),
            ),
            (
                "Lunar", "moon", datetime(2024, 1, 15, tzinfo=timezone.utc),
                lambda: factory.next_return_from_date(
                    2024, 1, 15, return_type="Lunar", backwards=True,
                ),
            ),
        )
        for kind, body, seed, search in searches:
            with self.subTest(kind=kind):
                if backend.ephe.selected_backend == "leb":
                    model = search()
                    self.assertIsInstance(model, PlanetReturnModel)
                    self.assertEqual(model.return_type, kind)
                    self.assertLess(model.julian_day, datetime_to_julian(seed))
                    self.assertLess(
                        lon_delta(getattr(model, body).abs_pos, getattr(factory.subject, body).abs_pos),
                        0.05,
                    )
                else:
                    with self.assertRaises(KerykeionException) as ctx:
                        search()
                    self.assertEqual(
                        f"Backward {kind} return search requires the libephemeris backend.",
                        str(ctx.exception),
                    )



if __name__ == "__main__":
    unittest.main()
