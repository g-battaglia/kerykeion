"""Selected raw solar crossing binding, direction and native UT transport."""

from pathlib import Path
import unittest

import test_oracle_solcross_ut as protocol
from compatibility_paths import SWISS_DIR
from failures import assert_raises_public

backend = protocol.backend


class PublicSolcrossUtTests(unittest.TestCase):
    def tearDown(self):
        if backend.BACKEND_NAME == "swisseph":
            backend.ephe.select_analytical()
        backend.ephe.set_ephe_path(None)


    def test_leb_native_forward_backward_ut_float(self):
        backend.ephe.select_leb(str(protocol.DATA))
        previous = backend.ephe.solcross_ut(90.0, protocol.DAY, backwards='backward')
        next_day = backend.ephe.solcross_ut(90.0, protocol.DAY)
        self.assertIs(type(previous), float)
        self.assertIs(type(next_day), float)
        self.assertLess(previous, protocol.DAY)
        self.assertGreater(next_day, protocol.DAY)
        self.assertAlmostEqual(next_day, backend.ephe.solcross_ut(450.0, protocol.DAY), places=9)

    @unittest.skipUnless(backend.BACKEND_NAME == "swisseph", "requires native Swiss")
    def test_c_native_requested_source_and_errors(self):
        backend.ephe.select_analytical()
        data = Path(SWISS_DIR)
        backend.ephe.set_ephe_path(str(data))
        files = backend.ephe.solcross_ut(90.0, protocol.DAY)
        analytical = backend.ephe.solcross_ut(90.0, protocol.DAY, flags=4)
        self.assertIs(type(files), float)
        self.assertGreater(files, protocol.DAY)
        self.assertGreater(abs(files - analytical), 1e-9)
        from native_reference import assert_swiss_longitude_crossing
        assert_swiss_longitude_crossing(self, 'solcross_ut', data, 90.0, protocol.DAY, 1)


    def test_divergent_search_and_missing_observer_raise_backend_error(self):
        backend.ephe.select_leb(str(protocol.DATA))
        assert_raises_public(backend.Error,
                             lambda: backend.ephe.solcross_ut(90.0, protocol.DAY, flags=10))
        if backend.BACKEND_NAME == "swisseph":
            backend.ephe.select_analytical()
            assert_raises_public(backend.Error,
                                 lambda: backend.ephe.solcross_ut(90.0, protocol.DAY, flags=32770))


if __name__ == '__main__':
    unittest.main()
