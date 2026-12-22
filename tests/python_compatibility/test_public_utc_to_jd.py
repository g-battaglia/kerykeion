"""Public civil conversions preserve the selected TT/UT1 pair."""

import unittest

from compatibility_paths import real_backend, select_real_backend
from failures import expect_public_failure
from kerykeion.ephemeris_backend import backend
from test_oracle_utc_to_jd import FIELDS


class PublicUtcToJdTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)
        self.addCleanup(backend.ephe.reopen)

    def test_requires_seconds(self):
        with expect_public_failure(self, TypeError):
            backend.ephe.utc_to_jd(*FIELDS[:-1])

    def test_refuses_invalid_date(self):
        with expect_public_failure(self, backend.Error):
            backend.ephe.utc_to_jd(2000, 13, 1, 12, 0, 0.0)

    def test_complete_pair_and_calendar_keyword(self):
        clock = backend.ephe.utc_to_jd
        calendar = "cal" if real_backend() == "swisseph" else "calendar"
        pair = clock(*FIELDS)
        self.assertIs(type(pair), tuple)
        self.assertEqual(tuple(map(type, pair)), (float, float))
        self.assertGreater(pair[0], pair[1])
        self.assertEqual(clock(*FIELDS, **{calendar: 0}), clock(*FIELDS, 0))

    def test_pure_clock_survives_closed_owner(self):
        expected = backend.ephe.utc_to_jd(*FIELDS)
        backend.ephe.close()
        self.assertEqual(backend.ephe.utc_to_jd(*FIELDS), expected)

    def test_actual_tt_is_continuous_through_leap_label(self):
        before = backend.ephe.utc_to_jd(2016, 12, 31, 23, 59, 59.0)
        leap = backend.ephe.utc_to_jd(2016, 12, 31, 23, 59, 60.0)
        after = backend.ephe.utc_to_jd(2017, 1, 1, 0, 0, 0.0)
        for first, second in ((before, leap), (leap, after)):
            self.assertLess(abs(second[0] - first[0] - 1.0 / 86400.0), 1e-9)
            self.assertGreater(second[1], first[1])


if __name__ == "__main__":
    unittest.main()
