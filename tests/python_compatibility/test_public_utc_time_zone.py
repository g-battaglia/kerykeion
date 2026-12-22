"""Public UTC offset conversion by the selected backend."""

import unittest

from compatibility_paths import real_backend, select_real_backend
from failures import expect_public_failure
from kerykeion.ephemeris_backend import backend
from test_oracle_utc_time_zone import FIELDS


class PublicUtcTimeZoneTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)
        self.addCleanup(backend.ephe.reopen)

    def test_requires_numeric_offset(self):
        clock = backend.ephe.utc_time_zone
        with expect_public_failure(self, TypeError):
            clock(*FIELDS[:-1])
        with expect_public_failure(self, TypeError):
            clock(*FIELDS[:-1], None)

    def test_offset_keyword_preserves_the_complete_civil_value(self):
        clock = backend.ephe.utc_time_zone
        keyword = "offset" if real_backend() == "swisseph" else "timezone_offset"
        shifted = clock(*FIELDS[:-1], **{keyword: FIELDS[-1]})
        self.assertEqual(shifted, clock(*FIELDS))
        self.assertIs(type(shifted), tuple)
        self.assertEqual(tuple(map(type, shifted)), (int, int, int, int, int, float))
        self.assertEqual(shifted, (2000, 1, 1, 9, 0, 0.0))

    def test_offset_inverse_and_closed_clock(self):
        original = (2000, 1, 1, 0, 0, 0.125)
        backend.ephe.close()
        shifted = backend.ephe.utc_time_zone(*original, 5.5)
        restored = backend.ephe.utc_time_zone(*shifted, -5.5)
        self.assertEqual(restored[:5], original[:5])
        self.assertLess(abs(restored[5] - original[5]), 1e-9)

    def test_real_leap_seconds_keep_source_clock_label(self):
        shifted = backend.ephe.utc_time_zone(2016, 12, 31, 23, 59, 60.5, 3.0)
        self.assertEqual(shifted[3:5], (20, 59))
        self.assertLess(abs(shifted[5] - 60.5), 1e-9)


if __name__ == "__main__":
    unittest.main()
