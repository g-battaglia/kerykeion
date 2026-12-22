"""Real native convenience-event boundaries, independent of private executors."""
import inspect
import unittest
from kerykeion.ephemeris_backend import backend


class OptionalEventServicesTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_swiss()

    def tearDown(self):
        backend.ephe.select_swiss()
        backend.reset_ephemeris_session()

    def test_declared_public_parameters(self):
        signatures = {
            'solar_eclipse': ('julian_day',), 'lunar_eclipse': ('julian_day',),
            'solar_eclipse_local': ('julian_day', 'latitude', 'longitude'),
            'lunar_eclipse_local': ('julian_day', 'latitude', 'longitude'),
            'lunar_eclipse_magnitudes': ('julian_day',),
            'occultation_global': ('julian_day', 'body'),
            'occultation_local': ('julian_day', 'body', 'latitude', 'longitude'),
            'solar_eclipse_saros': ('julian_day',), 'lunar_eclipse_saros': ('julian_day',),
            'solar_eclipse_gamma': ('julian_day',),
            'solar_eclipse_duration_minutes': ('julian_day',),
            'get_saros_number': ('jd_eclipse', 'eclipse_type'),
            'calc_solar_eclipse_duration': ('jd_max', 'flags'),
            'sol_eclipse_max_time': ('jd_approx', 'lat', 'lon', 'altitude', 'search_range', 'flags'),
        }
        for name, expected in signatures.items():
            with self.subTest(operation=name):
                signature = inspect.signature(getattr(type(backend.ephe), name))
                self.assertEqual(tuple(signature.parameters), ('self', *expected))
        self.assertEqual(inspect.signature(type(backend.ephe).get_saros_number).parameters['eclipse_type'].default, 'solar')
        self.assertEqual(inspect.signature(type(backend.ephe).calc_solar_eclipse_duration).parameters['flags'].default, 2)
        self.assertEqual(inspect.signature(type(backend.ephe).sol_eclipse_max_time).parameters['search_range'].default, 0.125)

    def test_swiss_does_not_invent_optional_leb_channels(self):
        for closed in (False, True):
            if closed:
                backend.ephe.close()
            for name, arguments in (
                ('get_saros_number', (2451545.0,)),
                ('calc_solar_eclipse_duration', (2451545.0,)),
                ('sol_eclipse_max_time', (2451545.0,)),
            ):
                with self.subTest(operation=name, closed=closed):
                    with self.assertRaises(AttributeError) as caught:
                        getattr(backend.ephe, name)(*arguments)
                    self.assertIn(name, str(caught.exception))
                    self.assertEqual(backend.ephe.is_closed, closed)

    def test_maximum_flags_remain_an_inert_declared_argument(self):
        for flags in (None, 'inert', object(), 32770):
            with self.subTest(type=type(flags).__name__):
                with self.assertRaises(AttributeError):
                    backend.ephe.sol_eclipse_max_time(2451545.0, flags=flags)

    def test_closed_convenience_reads_never_open_another_owner(self):
        backend.ephe.close()
        operations = (
            ('solar_eclipse', (2451545.0,)), ('lunar_eclipse', (2451545.0,)),
            ('solar_eclipse_local', (2451545.0, 41.9, 12.5)),
            ('lunar_eclipse_local', (2451545.0, 41.9, 12.5)),
            ('lunar_eclipse_magnitudes', (2451545.0,)),
            ('occultation_global', (2451545.0, 3)),
            ('occultation_local', (2451545.0, 3, 41.9, 12.5)),
            ('solar_eclipse_saros', (2451545.0,)), ('lunar_eclipse_saros', (2451545.0,)),
            ('solar_eclipse_gamma', (2451545.0,)),
            ('solar_eclipse_duration_minutes', (2451545.0,)),
        )
        for name, arguments in operations:
            with self.subTest(operation=name):
                with self.assertRaises(backend.EpheSessionClosedError):
                    getattr(backend.ephe, name)(*arguments)
                self.assertTrue(backend.ephe.is_closed)
                self.assertEqual(backend.ephe.selected_backend, 'swiss')

    def test_global_event_projection_and_chart_frame_independence(self):
        for name in ('solar_eclipse', 'lunar_eclipse'):
            with self.subTest(operation=name):
                result = getattr(backend.ephe, name)(2451545.0)
                self.assertIs(type(result), dict)
                self.assertEqual(set(result), {'time_maximum_jd', 'kind'})
                self.assertIs(type(result['time_maximum_jd']), float)
                self.assertGreater(result['time_maximum_jd'], 2451545.0)
                self.assertIs(type(result['kind']), str)
                with backend.ephemeris_session(zodiac_type='Sidereal', sidereal_mode='LAHIRI'):
                    framed = getattr(backend.ephe, name)(2451545.0)
                self.assertTrue(result == framed, 'a chart frame changed an explicit global event')


if __name__ == '__main__':
    unittest.main()
