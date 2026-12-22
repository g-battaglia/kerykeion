"""Selected raw heliocentric crossing binding and native TT result transport."""

import unittest

from compatibility_paths import SWISS_DIR

import test_oracle_helio_cross_ut as protocol

backend = protocol.backend


class PublicHelioCrossTtTests(unittest.TestCase):
    def tearDown(self):
        if hasattr(backend._native, "MoshierSession"):
            backend.ephe.select_analytical()
        backend.ephe.set_ephe_path(None)


    def test_native_tt_forward_backward_on_both_selections(self):
        for engine in ['libephemeris', 'swisseph']:
            if engine == 'libephemeris':
                backend.ephe.select_leb(str(protocol.DATA))
            else:
                backend.ephe.select_analytical()
                backend.ephe.set_ephe_path(SWISS_DIR)
            with self.subTest(engine=engine):
                next_hit = backend.ephe.helio_cross(2, 90.0, protocol.DAY)
                previous = backend.ephe.helio_cross(2, 90.0, protocol.DAY, backwards=True)
                self.assertIs(type(next_hit), float)
                self.assertIs(type(previous), float)
                self.assertLess(previous, protocol.DAY)
                self.assertGreater(next_hit, protocol.DAY)


if __name__ == '__main__':
    unittest.main()
