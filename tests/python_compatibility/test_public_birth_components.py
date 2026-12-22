"""Public birth-time errors must be catchable without knowing about PyO3."""

import unittest

from kerykeion import AstrologicalSubjectFactory
from kerykeion.schemas.exceptions import KerykeionException


class BirthComponentTests(unittest.TestCase):
    def birth(self, **changes):
        data = {
            "name": "Test",
            "year": 2000,
            "month": 1,
            "day": 1,
            "hour": 0,
            "minute": 0,
            "seconds": 0,
            "lat": 51.5,
            "lng": 0.0,
            "tz_str": "Etc/UTC",
            "online": False,
        }
        return AstrologicalSubjectFactory.from_birth_data(**(data | changes))

    def test_non_integer_components_keep_the_public_exception_and_cause(self):
        for field in ("year", "month", "day", "hour", "minute", "seconds"):
            for value in ("blank", "1", 1.25):
                with self.subTest(field=field, value=value):
                    with self.assertRaises(KerykeionException) as raised:
                        self.birth(**{field: value})
                    error = raised.exception
                    self.assertIsInstance(error.__cause__, TypeError)
                    self.assertEqual(
                        str(error),
                        f"Invalid birth date/time component: {error.__cause__}. "
                        "Check year/month/day/hour/minute/seconds are within valid ranges.",
                    )

    def test_invalid_julian_labels_fail_before_the_ephemeris_read(self):
        # Month 257 would become January if narrowed to a byte before validation.
        for year in (-100, 0):
            for field, value in (
                ("month", 257), ("month", -1), ("month", 13), ("day", 0),
                ("day", 32), ("hour", 24), ("minute", 60), ("seconds", 60),
            ):
                with self.subTest(year=year, field=field, value=value):
                    with self.assertRaisesRegex(KerykeionException, "Invalid birth date/time component") as raised:
                        self.birth(year=year, **{field: value})
                    self.assertIn(f"{field}={value}", str(raised.exception))
                    self.assertIsNone(raised.exception.__cause__)

    def test_invalid_gregorian_seconds_preserve_the_conversion_cause(self):
        for seconds in (-1, 60, 256):
            with self.subTest(seconds=seconds):
                with self.assertRaisesRegex(KerykeionException, "Invalid birth date/time component") as raised:
                    self.birth(seconds=seconds)
                self.assertIsInstance(raised.exception.__cause__, ValueError)
                self.assertIn(str(raised.exception.__cause__), str(raised.exception))

    def test_bool_and_zero_keep_integer_semantics(self):
        self.assertEqual(self.birth(month=True, day=True, hour=False).julian_day, self.birth().julian_day)

    def test_coordinates_are_converted_once_before_keyword_only_seconds(self):
        # The native request must follow the public signature, not group seconds
        # with year through minute ahead of the location and calculation options.
        calls = []
        refusal = LookupError("longitude unavailable")

        class Longitude:
            def __float__(self):
                calls.append("lng")
                raise refusal

        class Seconds:
            def __index__(self):
                calls.append("seconds")
                return 0

        with self.assertRaises(LookupError) as raised:
            self.birth(seconds=Seconds(), lng=Longitude())
        self.assertIs(raised.exception, refusal)
        self.assertEqual(calls, ["lng"])

        self.assertEqual(self.birth(seconds=Seconds()).julian_day, self.birth().julian_day)
        self.assertEqual(calls, ["lng", "seconds"])

    def test_other_argument_errors_are_not_reported_as_dates(self):
        with self.assertRaises(TypeError):
            self.birth(lat="not-a-latitude")
