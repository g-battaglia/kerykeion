"""Public UT1 inverse conversion on the selected backend."""

import unittest
import warnings

from compatibility_paths import real_backend, select_real_backend
from failures import expect_public_failure
from kerykeion.ephemeris_backend import backend
from test_oracle_jdut1_to_utc import DAY


class PublicJdut1ToUtcTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)
        self.addCleanup(backend.ephe.reopen)

    def test_calendar_keyword_preserves_complete_tuple(self):
        clock = backend.ephe.jdut1_to_utc
        calendar = "cal" if real_backend() == "swisseph" else "calendar"
        self.assertEqual(clock(DAY, **{calendar: 0}), clock(DAY, 0))

    def test_requires_day_and_accepts_only_known_calendars(self):
        clock = backend.ephe.jdut1_to_utc
        with expect_public_failure(self, TypeError):
            clock()
        with expect_public_failure(self, ValueError):
            clock(DAY, 99)

    def test_closed_clock_returns_all_six_fields(self):
        expected = backend.ephe.jdut1_to_utc(DAY)
        backend.ephe.close()
        value = backend.ephe.jdut1_to_utc(DAY)
        self.assertEqual(value, expected)
        self.assertIs(type(value), tuple)
        self.assertEqual(tuple(map(type, value)), (int, int, int, int, int, float))

    def test_none_is_refused_without_warnings(self):
        with warnings.catch_warnings(record=True) as emitted:
            warnings.simplefilter("always")
            with expect_public_failure(self, TypeError):
                backend.ephe.jdut1_to_utc(None)
        self.assertEqual(emitted, [])


if __name__ == "__main__":
    unittest.main()
