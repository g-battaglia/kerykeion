"""Original nod_aps_ut numeric requests with complete native vectors."""
import unittest

import nod_aps_sdk_support as sdk


CASES = [(jd, body, method, 258, False, None)
         for jd in (2451545.0, 2460111.0208333335)
         for body in range(10) for method in (1, 2)]
CASES += [(2451545.0, 4, method, 2, False, None)
          for method in (0, 3, 4, 5, 6, 7, 8, 16, 99, 256, 257, 258, 1024, -1, -2, -256)]
CASES += [(2451545.0, body, 1, flags, False, None)
          for body in (0, 1, 4, 6, 9)
          for flags in (2, 66, 322, 18, 514, 1026, 10, 16386, 16394, 34,
                        2050, 2306, 2082, 4098, 4354, 8194, 8450)]
CASES += [(2451545.0, body, 1, flags, False, None)
          for body in (10, 11, 12, 13, 14, -1, 21, 22, 999999) for flags in (2, 258)]
CASES += [(2451545.0, body, 2, 258, True, None)
          for body in (15, 16, 17, 18, 19, 20, 10001)]
CASES += [(2451545.0, body, 1, flags, False, mode)
          for body in (1, 4) for flags in (65538, 65794, 67586)
          for mode in ('LAHIRI', 'USER', 'J2000')]
CASES += [(2451545.0, body, 1, 32770, False, 'TOP') for body in (0, 1, 4)]


@unittest.skipUnless(sdk.LIB_AVAILABLE, "requires the admitted SDK")
class OracleNodApsUtTests(unittest.TestCase):

    def test_unbounded_method_integer_transport_matches_source(self):
        methods = (1 << 80, (1 << 80) | 257, -(1 << 80) | 258, -(1 << 80) - 1)
        cases = [(2451545.0, 4, method, 2, False, None) for method in methods]
        sdk.compare_numeric(self, "nod_aps_ut", cases)
    def test_every_native_word_at_unchanged_strict_budget(self):
        sdk.compare_numeric(self, "nod_aps_ut", CASES)


if __name__ == "__main__":
    unittest.main()
