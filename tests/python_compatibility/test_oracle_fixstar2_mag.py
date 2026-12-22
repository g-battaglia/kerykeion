"""Original fixstar2_mag requests against the pinned LibEphemeris SDK."""

import unittest

from fixed_star_matrix_support import compare_magnitudes


QUERIES = ('Spica', 'Sirius', 'Regulus', 'Dog Star', ' S i r i u s ', ',alCMa',
           'wrong,alCMa', 'Sirius,wrong', 'Sirius,', 'Sirius%', '%', 'Spi%',
           'unknown%', 'S%ir', '%%', ',ALCMa', 'alVir', 'Siri', '', '   ',
           ',', '0', '1', '1suffix', '١', '000001', '999999999999999999999',
           '²', '²%', '²,alVir', None, 1, {'bytes': '5370696361'},
           list('Spica'), list('unknown'))


class MagnitudeOracle(unittest.TestCase):
    def test_v2_magnitudes_names_and_errors_exact_even_closed(self):
        compare_magnitudes(self, 'fixstar2_mag', QUERIES)


if __name__ == "__main__":
    unittest.main()
