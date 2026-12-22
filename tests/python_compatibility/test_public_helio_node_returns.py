"""Installed public heliocentric/node return ingress checks.

Exercises the ``PlanetaryReturnFactory`` entries through the
installed wheel: ``next_heliocentric_return`` (plus its
``*_from_iso_formatted_time`` / ``*_from_year`` / ``*_from_date``
wrappers) over the shared ``heliocentric_crossing`` call with natal-frame
configuration and bisection refinement, and ``next_lunar_node_crossing``
(plus wrappers) over the shared ``lunar_node_crossing`` call, both recast
at the return location into the canonical mutable ``PlanetReturnModel``.
No Python astronomy engine is imported; astronomy executes through the
explicit native Swiss backend. Its facade preserves the public Swiss tuple
results, and backward crossing searches retain the Source refusal.
"""

import importlib.abc
import inspect
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from datetime import datetime, timezone  # noqa: E402

from kerykeion import AstrologicalSubjectFactory, PlanetaryReturnFactory  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import PlanetReturnModel  # noqa: E402
from kerykeion.utilities.core import datetime_to_julian  # noqa: E402

MARS_ID = 4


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


def helio_longitude(julian_day, body_id, subject):
    """Heliocentric ecliptic longitude in the natal zodiac frame."""
    position = backend.ephe.calc_ut(
        julian_day,
        body_id,
        zodiac_type=subject.zodiac_type,
        sidereal_mode=subject.sidereal_mode,
        perspective_type="Heliocentric",
    )
    return float(position[0][0])


class PublicHelioNodeReturnTests(unittest.TestCase):
    """Public helio/node return ingress preserves the pinned factory contract."""

    def test_method_signatures_defaults(self):
        parameters = inspect.signature(
            PlanetaryReturnFactory.next_heliocentric_return
        ).parameters
        self.assertEqual(list(parameters)[1:], ["planet_name", "start_jd", "backwards"])
        self.assertTrue(parameters["backwards"].default is False)
        parameters = inspect.signature(
            PlanetaryReturnFactory.next_lunar_node_crossing
        ).parameters
        self.assertEqual(list(parameters)[1:], ["start_jd", "backwards"])
        self.assertTrue(parameters["backwards"].default is False)
        parameters = inspect.signature(
            PlanetaryReturnFactory.next_heliocentric_return_from_date
        ).parameters
        self.assertEqual(parameters["day"].default, 1)
        self.assertTrue(parameters["backwards"].default is False)
        parameters = inspect.signature(
            PlanetaryReturnFactory.next_lunar_node_crossing_from_date
        ).parameters
        self.assertEqual(parameters["day"].default, 1)
        self.assertTrue(parameters["backwards"].default is False)
        for name in (
            "next_heliocentric_return_from_iso_formatted_time",
            "next_heliocentric_return_from_year",
            "next_lunar_node_crossing_from_iso_formatted_time",
            "next_lunar_node_crossing_from_year",
        ):
            self.assertTrue(callable(getattr(PlanetaryReturnFactory, name)), name)

    def test_unknown_planet_refused(self):
        factory = offline_factory()
        with self.assertRaises(KerykeionException) as ctx:
            factory.next_heliocentric_return("Krypton", factory.subject.julian_day)
        self.assertIn(
            "Unknown planet for heliocentric return: Krypton", str(ctx.exception)
        )

    def test_sun_moon_helio_refused(self):
        factory = offline_factory()
        with self.assertRaises(KerykeionException) as ctx:
            factory.next_heliocentric_return("Sun", factory.subject.julian_day)
        self.assertIn("heliocentric origin", str(ctx.exception))
        with self.assertRaises(KerykeionException) as ctx:
            factory.next_heliocentric_return("Moon", factory.subject.julian_day)
        self.assertIn("Earth's orbit", str(ctx.exception))

    def test_invalid_required_julian_day_refused(self):
        # model_copy(update=...) bypasses the declared required-float field.
        # Such a malformed natal must fail clearly at typed admission.
        subject = natal_subject().model_copy(update={"julian_day": None})
        with self.assertRaises((TypeError, KerykeionException)):
            PlanetaryReturnFactory(
                subject, lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False
            )

    def test_heliocentric_mars_from_date_target(self):
        factory = offline_factory()
        model = factory.next_heliocentric_return_from_date("Mars", 2024, 6, 1)
        self.assertIsInstance(model, PlanetReturnModel)
        self.assertEqual(model.return_type, "Heliocentric")
        self.assertEqual(model.name, "Rome Heliocentric Return")
        seed = datetime_to_julian(datetime(2024, 6, 1, tzinfo=timezone.utc))
        self.assertGreaterEqual(model.julian_day, seed)
        self.assertLessEqual(model.julian_day - seed, 720.0)
        natal_lon = helio_longitude(
            factory.subject.julian_day, MARS_ID, factory.subject
        )
        return_lon = helio_longitude(model.julian_day, MARS_ID, factory.subject)
        self.assertLess(lon_delta(return_lon, natal_lon), 0.05)

    def test_heliocentric_year_matches_date(self):
        factory = offline_factory()
        by_year = factory.next_heliocentric_return_from_year("Mars", 2024)
        by_date = factory.next_heliocentric_return_from_date("Mars", 2024, 1, 1)
        self.assertEqual(by_year.julian_day, by_date.julian_day)
        self.assertEqual(by_year.return_type, "Heliocentric")

    def test_heliocentric_iso_steps_reported_instants(self):
        factory = offline_factory()
        first = factory.next_heliocentric_return_from_iso_formatted_time(
            "Mars", "2024-01-15T12:00:00"
        )
        self.assertEqual(first.return_type, "Heliocentric")
        seed = first.iso_formatted_utc_datetime
        second = factory.next_heliocentric_return_from_iso_formatted_time("Mars", seed)
        self.assertGreater(second.julian_day, first.julian_day)
        natal_lon = helio_longitude(
            factory.subject.julian_day, MARS_ID, factory.subject
        )
        return_lon = helio_longitude(second.julian_day, MARS_ID, factory.subject)
        self.assertLess(lon_delta(return_lon, natal_lon), 0.05)

    def test_node_crossing_from_date_shape(self):
        factory = offline_factory()
        model = factory.next_lunar_node_crossing_from_date(2024, 1, 15)
        self.assertIsInstance(model, PlanetReturnModel)
        self.assertEqual(model.return_type, "Lunar_Node_Crossing")
        self.assertEqual(model.name, "Rome Lunar_Node_Crossing Return")
        midnight = datetime_to_julian(datetime(2024, 1, 15, tzinfo=timezone.utc))
        self.assertGreaterEqual(model.julian_day, midnight)
        self.assertLessEqual(model.julian_day - midnight, 28.0)
        moon = backend.ephe.calc_ut(model.julian_day, 1)
        self.assertLess(abs(float(moon[0][1])), 0.5)

    def test_node_year_matches_date_and_iso_steps(self):
        factory = offline_factory()
        by_year = factory.next_lunar_node_crossing_from_year(2024)
        by_date = factory.next_lunar_node_crossing_from_date(2024, 1, 1)
        self.assertEqual(by_year.julian_day, by_date.julian_day)
        first = factory.next_lunar_node_crossing_from_iso_formatted_time(
            "2024-01-15T12:00:00"
        )
        second = factory.next_lunar_node_crossing_from_iso_formatted_time(
            first.iso_formatted_utc_datetime
        )
        self.assertGreater(second.julian_day, first.julian_day)
        moon = backend.ephe.calc_ut(second.julian_day, 1)
        self.assertLess(abs(float(moon[0][1])), 0.5)

    def test_invalid_inputs_and_current_backward_solver_contract(self):
        factory = offline_factory()
        with self.assertRaises(KerykeionException) as ctx:
            factory.next_heliocentric_return_from_date("Mars", 2024, 13)
        self.assertIn("Invalid month", str(ctx.exception))
        with self.assertRaises(KerykeionException) as ctx:
            factory.next_heliocentric_return_from_date("Mars", 2024, 2, 30)
        self.assertIn("Invalid day", str(ctx.exception))
        with self.assertRaises(KerykeionException) as ctx:
            factory.next_heliocentric_return_from_year("Mars", 0)
        self.assertIn("Invalid year", str(ctx.exception))
        with self.assertRaises(KerykeionException) as ctx:
            factory.next_heliocentric_return_from_iso_formatted_time(
                "Mars", "not-a-date"
            )
        self.assertIn("Invalid ISO timestamp", str(ctx.exception))
        with self.assertRaises(KerykeionException) as ctx:
            factory.next_lunar_node_crossing_from_date(2024, 13)
        self.assertIn("Invalid month", str(ctx.exception))
        natal_day = factory.subject.julian_day
        iso = "2024-01-15T12:00:00"
        iso_day = datetime_to_julian(datetime(2024, 1, 15, 12, tzinfo=timezone.utc))
        searches = (
            ("Heliocentric", "heliocentric", natal_day,
             lambda: factory.next_heliocentric_return("Mars", natal_day, backwards=True)),
            ("Heliocentric", "heliocentric", iso_day,
             lambda: factory.next_heliocentric_return_from_iso_formatted_time("Mars", iso, backwards=True)),
            ("Lunar_Node_Crossing", "lunar node crossing", natal_day,
             lambda: factory.next_lunar_node_crossing(natal_day, backwards=True)),
            ("Lunar_Node_Crossing", "lunar node crossing", iso_day,
             lambda: factory.next_lunar_node_crossing_from_iso_formatted_time(iso, backwards=True)),
        )
        for kind, diagnostic, seed, search in searches:
            with self.subTest(kind=kind, seed=seed):
                if backend.ephe.selected_backend == "leb":
                    model = search()
                    self.assertIsInstance(model, PlanetReturnModel)
                    self.assertEqual(model.return_type, kind)
                    self.assertLess(model.julian_day, seed)
                    if kind == "Heliocentric":
                        expected = helio_longitude(natal_day, MARS_ID, factory.subject)
                        actual = helio_longitude(model.julian_day, MARS_ID, factory.subject)
                        self.assertLess(lon_delta(actual, expected), 0.05)
                    else:
                        moon, _ = backend.ephe.calc_ut(model.julian_day, 1)
                        self.assertLess(abs(float(moon[1])), 0.5)
                else:
                    with self.assertRaises(KerykeionException) as ctx:
                        search()
                    self.assertEqual(
                        str(ctx.exception),
                        f"Backward {diagnostic} search requires the libephemeris backend.",
                    )


if __name__ == "__main__":
    unittest.main()
