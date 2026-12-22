"""Ordinary TT public argument, lifecycle and error controls on native Swiss."""
import unittest
from kerykeion.ephemeris_backend import backend


class NativePositionsTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_swiss()
        backend.reset_ephemeris_session()

    def tearDown(self):
        backend.ephe.select_swiss()
        backend.reset_ephemeris_session()

    def test_default_flags_and_keyword_layout(self):
        first = backend.ephe.calc(2451545.0, 4)
        second = backend.ephe.calc(tjdet=2451545.0, planet=4, flags=258)
        self.assertTrue(first == second, 'TT default flags changed')
        first = backend.ephe.calc_pctr(2451545.0, 4, 5)
        second = backend.ephe.calc_pctr(tjdet=2451545.0, planet=4, center=5, flags=258)
        self.assertTrue(first == second, 'TT center default flags changed')

    def test_closed_reads_never_reopen_or_change_selection(self):
        backend.ephe.close()
        for method, args in (('calc', (2451545.0, 4)), ('calc_pctr', (2451545.0, 4, 5))):
            with self.subTest(method=method):
                with self.assertRaises(backend.EpheSessionClosedError):
                    getattr(backend.ephe, method)(*args)
                self.assertTrue(backend.ephe.is_closed)
                self.assertEqual(backend.ephe.selected_backend, 'swiss')

    def test_invalid_declared_inputs_refuse_clearly(self):
        for method, args in (('calc', ()), ('calc', (2451545.0, object())),
                             ('calc', (2451545.0, 4, None)),
                             ('calc_pctr', (2451545.0, 4)),
                             ('calc_pctr', (2451545.0, 4, object()))):
            with self.subTest(method=method, count=len(args)):
                with self.assertRaises((TypeError, ValueError, OverflowError)) as caught:
                    getattr(backend.ephe, method)(*args)
                self.assertTrue(str(caught.exception))


if __name__ == '__main__':
    unittest.main()
