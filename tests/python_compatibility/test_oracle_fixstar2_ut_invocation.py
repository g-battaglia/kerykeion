"""Pinned SDK invocation differential for fixstar2_ut."""

import unittest

from star_place_sdk_support import compare_places


class OracleFixstar2UtInvocationTests(unittest.TestCase):
    def test_explicit_swiss_catalog_invocation(self):
        compare_places(self, "fixstar2_ut", "swisseph")

    def test_selected_swiss_invocation(self):
        compare_places(self, "fixstar2_ut", "swisseph", catalog=False)

    def test_original_leb_invocation(self):
        compare_places(self, "fixstar2_ut", "libephemeris")


if __name__ == "__main__":
    unittest.main()
