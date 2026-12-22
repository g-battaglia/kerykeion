"""Selected raw node crossing binding, complete native tuples and UT transport."""

import unittest

from compatibility_paths import SWISS_DIR

import test_oracle_nodecross_ut as protocol
from failures import assert_raises_public

backend = protocol.backend


class PublicNodecrossUtTests(unittest.TestCase):
    def tearDown(self):
        if backend.BACKEND_NAME == "swisseph":
            backend.ephe.select_analytical()
        backend.ephe.set_ephe_path(None)


    def test_leb_native_forward_backward_complete_tuples(self):
        backend.ephe.select_leb(str(protocol.DATA))
        next_hit = backend.ephe.mooncross_node_ut(protocol.DAY)
        previous = backend.ephe.mooncross_node_ut(protocol.DAY, backwards='backward')
        for hit in [next_hit, previous]:
            self.assertIs(type(hit), tuple)
            self.assertEqual(len(hit), 3)
            self.assertTrue(all(type(value) is float for value in hit))
        self.assertGreater(next_hit[0], protocol.DAY)
        self.assertLess(previous[0], protocol.DAY)

    @unittest.skipUnless(backend.BACKEND_NAME == "swisseph", "requires native Swiss")
    def test_c_native_requested_source_and_missing_observer(self):
        backend.ephe.select_analytical()
        backend.ephe.set_ephe_path(SWISS_DIR)
        hit = backend.ephe.mooncross_node_ut(protocol.DAY)
        self.assertIs(type(hit), tuple)
        self.assertEqual(len(hit), 3)
        self.assertTrue(all(type(value) is float for value in hit))
        self.assertGreater(hit[0], protocol.DAY)
        backend.ephe.select_analytical()
        assert_raises_public(backend.Error,
                             lambda: backend.ephe.mooncross_node_ut(protocol.DAY, flags=32770))


if __name__ == '__main__':
    unittest.main()
