"""Public input errors on real subject copies, before any predictive search."""

import math
import unittest

from kerykeion import AstrologicalSubjectFactory
from kerykeion.fixed_stars import FixedStarDiscoveryFactory
from kerykeion.planetary_returns import PlanetaryReturnFactory
from kerykeion.primary_directions import PrimaryDirectionsFactory
from kerykeion.schemas import KerykeionException


class PredictiveInputs(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.place = dict(
            city="Rome", nation="IT", lng=12.4964, lat=41.9028, tz_str="Europe/Rome", online=False
        )
        cls.subject = AstrologicalSubjectFactory.from_birth_data(
            "A", 1990, 6, 15, 12, 0, calculate_nutation=True, **cls.place
        )

    def test_returns_reject_missing_julian_day_before_search(self):
        # The typed v7 constructor rejects this malformed natal immediately;
        # the 6.x factory delays admission until the heliocentric request.
        undated = self.subject.model_copy(update={"julian_day": None})
        with self.assertRaisesRegex(KerykeionException, "Julian Day"):
            PlanetaryReturnFactory(undated, **self.place).next_heliocentric_return("Mars", 2451545.0)
        self.assertIsNone(undated.julian_day)
        self.assertTrue(PlanetaryReturnFactory(self.subject, **self.place).calculate_nutation)

    def test_directions_report_the_invalid_coordinate(self):
        for compute in (PrimaryDirectionsFactory.compute_speculum, PrimaryDirectionsFactory.compute):
            for field, label in (("julian_day", "Julian Day"), ("lat", "latitude"), ("lng", "longitude")):
                for number in (math.nan, math.inf, -math.inf):
                    subject = self.subject.model_copy(update={field: number})
                    with self.subTest(method=compute.__name__, field=field, number=number):
                        with self.assertRaisesRegex(KerykeionException, f"{label} must be finite"):
                            compute(subject)

    def test_directions_preserve_argument_and_geometry_error_order(self):
        subject = self.subject.model_copy(update={"julian_day": math.nan, "lng": None})
        with self.assertRaisesRegex(KerykeionException, "rate_key"):
            PrimaryDirectionsFactory.compute(subject, rate_key="bad")
        with self.assertRaisesRegex(KerykeionException, "missing longitude/latitude"):
            PrimaryDirectionsFactory.compute_speculum(subject)

    def test_discovery_does_not_hide_unrelated_conversion_errors(self):
        error = RuntimeError("could not read instant")

        class UnavailableDay:
            def __float__(self):
                raise error

        subject = self.subject.model_copy(update={"julian_day": UnavailableDay(), "active_points": []})
        with self.assertRaises(RuntimeError) as caught:
            FixedStarDiscoveryFactory.find_prominent_stars(subject)
        self.assertIs(caught.exception, error)

    def test_discovery_validates_the_day_even_without_active_points(self):
        discover = FixedStarDiscoveryFactory.find_prominent_stars
        for number in (10**500, -(10**500), "invalid", math.inf, math.nan):
            subject = self.subject.model_copy(update={"julian_day": number, "active_points": []})
            with self.subTest(number=number):
                with self.assertRaisesRegex(KerykeionException, "orb must be"):
                    discover(subject, orb=-1.0)
                with self.assertRaisesRegex(KerykeionException, "Julian Day must be a finite number"):
                    discover(subject)
