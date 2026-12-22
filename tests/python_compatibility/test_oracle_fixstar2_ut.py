"""Original fixstar2_ut requests against the pinned LibEphemeris SDK."""

import unittest

from fixed_star_matrix_support import compare_positions


JDS = (2451545.0, 2460111.0208333335)
FLAGS = (0, 1, 2, 3, 4, 6, 7, 130, 258, 2050, 2306, 65538, 65794,
         67586, 67842, 18, 10, 16386, 16394, 32770, 32778, 49162,
         4098, 8194, 2 | 256 | 2048 | 8192, 34, 66, 514, 1026)
MODES = ((0, 0, 0), (1, 0, 0), (18, 0, 0), (19, 0, 0), (20, 0, 0),
         (255, 2451545.0, 24.0), (1279, 2451545.0, 24.0),
         (257, 0, 0), (513, 0, 0))
QUERIES = ('Spica', 'Sirius', 'Dog Star', 'Siri', ' S i r i u s ', ',alCMa',
           'Sirius,wrong', 'Sirius,', '1', '1suffix', '١', '', '   ',
           'Spica%', ',ALCMa', 'alVir', ',', '0', '999999999999999999999',
           '²', None, 1, {'bytes': '5370696361'}, list('Spica'), list('unknown'))


class RawStarV2Oracle(unittest.TestCase):
    def test_full_words_names_flags_modes_and_query_protocol(self):
        compare_positions(self, 'fixstar2_ut', JDS, FLAGS, MODES, QUERIES)


if __name__ == "__main__":
    unittest.main()
