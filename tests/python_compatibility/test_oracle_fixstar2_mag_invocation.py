"""Pinned SDK magnitude invocation differential for fixstar2_mag."""

import unittest

from magnitude_sdk_support import compare_magnitude


class OracleFixstar2MagInvocationTests(unittest.TestCase):
    def test_selected_leb_invocation(self):
        compare_magnitude(self, "libephemeris", "fixstar2_mag")

    def test_selected_swiss_invocation(self):
        compare_magnitude(self, "swisseph", "fixstar2_mag")


if __name__ == "__main__":
    unittest.main()
