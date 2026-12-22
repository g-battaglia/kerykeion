"""Original nod_aps numeric requests with complete native vectors."""
import unittest

import nod_aps_sdk_support as sdk


CASES = [(jd, body, method, flags, False, None)
         for jd in (2451545.0, 2460111.0208333335)
         for body in (0, 1, 2, 3) for method in (1, 2) for flags in (2, 258)]
CASES += [(2451545.0, 3, method, 2, False, None)
          for method in (0, 3, 8, 16, 256, 257, 258, -1)]
CASES += [(2451545.0, 3, 1, flags, False, None) for flags in (8194, 8450, 2050, 2306, 4098, 4354)]
CASES += [(2451545.0, body, 1, 258, False, None) for body in (21, 22, 10, -1)]
CASES += [(None, 3, 1, 258, False, None), (2451545.0, 3, None, 258, False, None)]


@unittest.skipUnless(sdk.LIB_AVAILABLE, "requires the admitted SDK")
class OracleNodApsTtTests(unittest.TestCase):

    def test_unbounded_method_integer_transport_matches_source(self):
        methods = (1 << 80, (1 << 80) | 257, -(1 << 80) | 258, -(1 << 80) - 1)
        cases = [(2451545.0, 4, method, 2, False, None) for method in methods]
        sdk.compare_numeric(self, "nod_aps", cases)
    def test_every_native_word_at_unchanged_strict_budget(self):
        sdk.compare_numeric(self, "nod_aps", CASES)


if __name__ == "__main__":
    unittest.main()
