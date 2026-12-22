"""Raw lunar TT binding and direct native TT transport; no UT getter is allowed."""

import unittest

from compatibility_paths import SWISS_DIR

import test_oracle_mooncross_tt as protocol

backend = protocol.backend


class PublicMooncrossTtTests(unittest.TestCase):
    def tearDown(self):
        if hasattr(backend._native, "MoshierSession"):
            backend.ephe.select_analytical()
        backend.ephe.set_ephe_path(None)


    def test_both_native_forward_tt_values(self):
        for engine in ['libephemeris', 'swisseph']:
            if engine == 'libephemeris':
                backend.ephe.select_leb(str(protocol.DATA))
            else:
                backend.ephe.select_analytical()
                backend.ephe.set_ephe_path(SWISS_DIR)
            with self.subTest(engine=engine):
                value = backend.ephe.mooncross(90.0, protocol.DAY)
                self.assertIs(type(value), float)
                self.assertGreater(value, protocol.DAY)


if __name__ == '__main__':
    unittest.main()
