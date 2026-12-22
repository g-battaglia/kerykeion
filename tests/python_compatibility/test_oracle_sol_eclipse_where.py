"""Original raw sol_eclipse_where cases against each admitted SDK."""
import unittest

import raw_eclipse_sdk_support as eclipse_sdk


SEED = 2460409.28
EPOCHS = [2451545.0, 2460310.5, 2459877.9583333335, 2460232.25, SEED, 2461619.9166666665]
CASES = [(jd, flags) for jd in EPOCHS
         for flags in (2, 0, 1, 4, 258, 32770, 33026, 65538, 66, -1, True, 1 << 40)]
CASES += [(None, 2), ('date', 2), (None, None), ('date', None),
          (SEED, None), (SEED, 3.5), (SEED, 'flag'), (SEED, {})]

@unittest.skipUnless(eclipse_sdk.LIB_AVAILABLE, 'requires the admitted LibEphemeris SDK')
class OracleSolarWhereTests(unittest.TestCase):
    def test_complete_location_attributes_and_errors(self):
        eclipse_sdk.compare_lib_instant(self, 'sol_eclipse_where', CASES)


if __name__ == '__main__':
    unittest.main()
