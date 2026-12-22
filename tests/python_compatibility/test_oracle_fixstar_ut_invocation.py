"""Pinned SDK invocation differential for fixstar_ut."""

import unittest

from star_place_sdk_support import compare_places


class OracleFixstarUtInvocationTests(unittest.TestCase):
    def test_explicit_swiss_catalog_invocation(self):
        compare_places(self, "fixstar_ut", "swisseph")

    def test_selected_swiss_invocation(self):
        compare_places(self, "fixstar_ut", "swisseph", catalog=False)

    def test_original_leb_invocation(self):
        compare_places(self, "fixstar_ut", "libephemeris")


if __name__ == "__main__":
    unittest.main()
