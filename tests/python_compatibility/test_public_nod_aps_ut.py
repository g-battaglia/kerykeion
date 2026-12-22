"""Source UT node/apse method order and complete four six-word tuples."""

import importlib.abc
import inspect
import math
from compatibility_paths import LEB_FILE as DATA
import struct
import sys
import unittest
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError(f'forbidden Python engine import: {fullname}')
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion import PlanetaryNodesFactory  # noqa: E402
from kerykeion.schemas.models import AstrologicalSubjectModel  # noqa: E402



class PublicNodApsUtTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(str(DATA))

    def tearDown(self):
        backend.ephe.reopen()

    def test_source_signature_defaults_and_all_twenty_four_words(self):
        sig = inspect.signature(backend.ephe.nod_aps_ut)
        self.assertEqual(list(sig.parameters), ['tjdut', 'planet', 'method', 'flags'])
        self.assertEqual(sig.parameters['method'].default, 1)
        self.assertEqual(sig.parameters['flags'].default, 258)
        result = backend.ephe.nod_aps_ut(2451545, 4)
        self.assertIs(type(result), tuple)
        self.assertEqual(len(result), 4)
        for row in result:
            self.assertIs(type(row), tuple)
            self.assertEqual(len(row), 6)
            self.assertTrue(all(type(word) is float for word in row))

    def test_method_before_flags_and_actual_native_error_are_retained(self):
        owner = _native.LebSession(DATA)
        self.assertEqual(backend.ephe.nod_aps_ut(2451545, 4, 257, 2),
                         owner.nod_aps_ut(julian_day=2451545, body=4, method=257, flags=2))
        with self.assertRaises(backend.Error) as caught:
            backend.ephe.nod_aps_ut(2451545, 10)
        self.assertEqual(str(caught.exception), 'nod_aps: nodes/apsides for body id 10 are not implemented.')
        # The low-level owner still exposes a domain failure, not a facade error.
        with self.assertRaises(_native.NativeCalculationError) as raw:
            owner.nod_aps_ut(julian_day=2451545, body=10)
        self.assertEqual(raw.exception.args[0], 'backend_failure')

    def test_selected_source_and_closed_lifecycle(self):
        identity = backend.ephe.data_identity()
        result = backend.ephe.nod_aps_ut(2451545, 4)
        self.assertEqual(backend.ephe.data_identity(), identity)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.nod_aps_ut(2451545, 4)
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.nod_aps_ut(2451545, 4), result)

    def test_factory_consumes_patchable_raw_method_in_source_order(self):
        marker = tuple((float(lon), 0.0, 1.0, 0.0, 0.0, 0.0)
                       for lon in (10, 190, 30, 210))
        with patch.object(backend.ephe, 'nod_aps_ut', create=True, return_value=marker) as raw:
            value = PlanetaryNodesFactory.from_julian_day(2451545, planets=['Mars'])
        raw.assert_called_once_with(2451545, 4, 1, 258)
        self.assertEqual(value.nodes[0].ascending_node.abs_pos, 10.0)

    def test_real_speed_channels_nan_sentinels_and_body_errors(self):
        plain = backend.ephe.nod_aps_ut(2451545, 4, 1, 2)
        moving = backend.ephe.nod_aps_ut(2451545, 4)
        self.assertTrue(all(row[3:] == (0.0, 0.0, 0.0) for row in plain))
        self.assertTrue(any(any(word != 0.0 for word in row[3:]) for row in moving))
        self.assertEqual(tuple(row[:3] for row in plain), tuple(row[:3] for row in moving))
        for flags in (2, 258):
            undefined = backend.ephe.nod_aps_ut(2451545, 21, 1, flags)
            self.assertTrue(all(all(math.isnan(word) for word in row[:3]) for row in undefined))
            if flags == 2:
                self.assertTrue(all(row[3:] == (0.0, 0.0, 0.0) for row in undefined))
            else:
                self.assertTrue(all(all(math.isnan(word) for word in row[3:]) for row in undefined))
        for body in (-1, 10, 11, 12, 13):
            with self.subTest(body=body), self.assertRaises(backend.ephe.Error) as caught:
                backend.ephe.nod_aps_ut(2451545, body)
            self.assertIs(type(caught.exception), backend.Error)
        for clock in (backend.ephe.nod_aps_ut, backend.ephe.nod_aps):
            with self.subTest(operation=clock.__name__), self.assertRaises(backend.ephe.UnknownBodyError) as caught:
                clock(2451545, 999999)
            self.assertEqual(caught.exception.body_id, 999999)
            self.assertEqual(str(caught.exception), 'unknown body ID: 999999')

    def test_factory_reads_extended_ayanamsa_and_masks_sidereal_once(self):
        marker = tuple((float(lon), 0.0, 1.0, 0.0, 0.0, 0.0)
                       for lon in (10, 190, 30, 210))
        subject = AstrologicalSubjectModel.model_construct(
            julian_day=2451545, iso_formatted_utc_datetime='', zodiac_type='Sidereal', sidereal_mode='LAHIRI',
            custom_ayanamsa_t0=None, custom_ayanamsa_ayan_t0=None,
        )
        calls = []
        def ayanamsa(*args):
            calls.append('ayanamsa')
            return 65794, 25.0
        def nodes(*args):
            calls.append('nodes')
            return marker
        with patch.object(backend.ephe, 'nod_aps_ut', side_effect=nodes) as raw:
            with patch.object(backend.ephe, 'get_ayanamsa_ex_ut', side_effect=ayanamsa) as aya:
                value = PlanetaryNodesFactory.from_subject(subject, planets=['Mars'])
        self.assertEqual(calls, ['ayanamsa', 'nodes'])
        aya.assert_called_once_with(2451545, 65794)
        raw.assert_called_once_with(2451545, 4, 1, 258)
        self.assertEqual(value.nodes[0].ascending_node.abs_pos, 345.0)

    def test_active_mode_user_and_observer_reach_native_owner(self):
        owner = _native.LebSession(DATA)
        expected = owner.nod_aps_ut(julian_day=2451545, body=4, method=258, flags=98306, topo=(12.5, 41.9, 100),
                                    sidereal_mode='USER', custom_ayanamsa_t0=2451545,
                                    custom_ayanamsa_ayan_t0=24.7)
        with backend.ephemeris_session(zodiac_type='Sidereal', sidereal_mode='USER',
                custom_ayanamsa_t0=2451545, custom_ayanamsa_ayan_t0=24.7,
                perspective_type='Topocentric', topo=(12.5, 41.9, 100)):
            actual = backend.ephe.nod_aps_ut(2451545, 4, 258, 98306)
        self.assertEqual([struct.pack('>6d', *row) for row in actual],
                         [struct.pack('>6d', *row) for row in expected])

    def test_out_of_range_method_is_not_truncated_to_native_bits(self):
        for method in (1 << 80, (1 << 80) | 257, -(1 << 80) | 258, -(1 << 80) - 1):
            with self.subTest(method=method), self.assertRaises(OverflowError):
                backend.ephe.nod_aps_ut(2451545, 4, method, 2)


if __name__ == '__main__':
    unittest.main()
