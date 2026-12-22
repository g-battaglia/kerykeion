"""Pinned SDK invocation differential for fixstar2."""

import unittest

from star_place_sdk_support import compare_places


class OracleFixstar2TtInvocationTests(unittest.TestCase):
    def test_explicit_swiss_catalog_invocation(self):
        compare_places(self, "fixstar2", "swisseph")

    def test_selected_swiss_invocation(self):
        compare_places(self, "fixstar2", "swisseph", catalog=False)

    def test_original_leb_invocation(self):
        compare_places(self, "fixstar2", "libephemeris")


if __name__ == "__main__":
    unittest.main()
