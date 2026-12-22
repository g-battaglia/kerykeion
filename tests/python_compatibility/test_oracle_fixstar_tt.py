"""Original fixstar requests against the pinned LibEphemeris SDK."""

import unittest

from fixed_star_matrix_support import compare_positions


JDS = ()
FLAGS = ()
MODES = ()
QUERIES = ('Spica', 'Sirius', 'Dog Star', 'Siri', ' S i r i u s ', ',alCMa',
           'Sirius,wrong', 'Sirius,', '1', '1suffix', '١', '', '   ',
           'Spica%', ',ALCMa', 'alVir', ',', '0', '999999999999999999999',
           '²', None, 1, {'bytes': '5370696361'}, list('Spica'), list('unknown'))


class RawStarV1TtProtocolOracle(unittest.TestCase):
    def test_v1_tt_query_values_and_complete_error_protocol(self):
        compare_positions(self, 'fixstar', JDS, FLAGS, MODES, QUERIES)


if __name__ == "__main__":
    unittest.main()
