"""Public typed transit routes, original models and documented ephe callbacks."""
import ast
from datetime import datetime, timedelta, timezone
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

from compatibility_paths import SOURCE_REPOSITORY, select_real_backend

from kerykeion import _native
from kerykeion.ephemeris_backend import backend
from kerykeion.transits.factory import TransitsTimeRangeFactory as Factory
from kerykeion.schemas.models import (
    AstrologicalSubjectModel, TransitMomentModel, TransitsTimeRangeModel,
    TransitEventModel, TransitEventsTimeRangeModel,
)
from kerykeion.utilities.core import get_kerykeion_point_from_degree

sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_differential_moon_phase_details import EventEphe, synthetic

ROOT = Path(__file__).resolve().parents[2]
PIN = 'f7608a1dee404afc16a440e4bf565eeeec46bcbd'
PATH = 'python/kerykeion/transits/factory.py'


def subject(offset=0, longitude=0.0):
    point = get_kerykeion_point_from_degree(longitude % 360, 'Sun', 'AstrologicalPoint')
    point.speed, point.retrograde = 1.0, False
    date = datetime(2000, 1, 1, tzinfo=timezone.utc) + timedelta(days=offset)
    names = ['First', 'Second', 'Third', 'Fourth', 'Fifth', 'Sixth',
             'Seventh', 'Eighth', 'Ninth', 'Tenth', 'Eleventh', 'Twelfth']
    houses = {name.lower() + '_house': get_kerykeion_point_from_degree(index * 30.0, name + '_House', 'House')
              for index, name in enumerate(names)}
    return AstrologicalSubjectModel(
        name='Manual', iso_formatted_utc_datetime=date.isoformat(),
        iso_formatted_local_datetime=date.isoformat(), julian_day=2451544.5 + offset,
        lat=0.0, lng=0.0, tz_str='UTC', city='Manual', nation='XX', sun=point,
        active_points=['Sun'], planets_names_list=['Sun'], houses_names_list=[],
        zodiac_type='Tropical', sidereal_mode=None, perspective_type='Apparent Geocentric',
        custom_ayanamsa_t0=None, custom_ayanamsa_ayan_t0=None,
        houses_system_identifier='P', houses_system_name='Placidus', lunar_phase=None,
        year=date.year, month=date.month, day=date.day, hour=date.hour, minute=date.minute,
        day_of_week=date.strftime('%A'), is_diurnal=True, **houses)


class NativeTransits(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        select_real_backend(backend.ephe)

    def make(self):
        return Factory(subject(), [subject(index, longitude) for index, longitude in
                                    enumerate([359.0, 0.0, 1.0])], active_points=['Sun'],
                       active_aspects=[{'name': 'conjunction', 'orb': 3.0}])

    def test_public_routes_require_typed_native_entries(self):
        instance = Factory(subject(), [])
        for name, invoke in (
            ('transits_initialize', lambda: Factory.__init__(instance, subject(), [])),
            ('transits_moments', lambda: instance.get_transit_moments()),
            ('transits_events', lambda: instance.get_transit_events()),
        ):
            signal = RuntimeError('native transit entry required')
            with self.subTest(entry=name), patch.object(_native, name, side_effect=signal):
                with self.assertRaises(RuntimeError) as caught:
                    invoke()
                self.assertIs(caught.exception, signal)

    def test_current_models_are_read_and_original_references_are_returned(self):
        natal, sample = subject(), subject(1, 90.0)
        points = ['Sun']
        aspects = [{'name': 'conjunction', 'orb': 3.0}]
        instance = Factory(natal, [sample], active_points=points, active_aspects=aspects)
        points.clear()
        aspects[0]['orb'] = 0.01
        self.assertEqual(instance.active_points, ['Sun'])
        self.assertEqual(instance.active_aspects, [{'name': 'conjunction', 'orb': 3.0}])
        with synthetic(EventEphe()):
            before = instance.get_transit_moments(True)
            sample.sun.abs_pos = 1.0
            after = instance.get_transit_moments(True)
        self.assertEqual(before.transits[0].aspects, [])
        self.assertTrue(after.transits[0].aspects)
        self.assertIs(type(after), TransitsTimeRangeModel)
        self.assertIs(type(after.transits[0]), TransitMomentModel)
        self.assertIs(after.subject, natal)
        self.assertIs(after.transits[0].subject, sample)
        self.assertEqual(after.model_fields_set, {'dates', 'subject', 'transits'})
        self.assertEqual(after.transits[0].model_fields_set, {'date', 'aspects', 'subject'})
        after.transits[0].date = 'mutable'
        self.assertEqual(after.transits[0].date, 'mutable')

    def test_ordinary_failed_refinement_keeps_coarse_values(self):
        with synthetic(EventEphe()):
            instance = self.make()
            coarse = instance.get_transit_events()
            with patch.object(backend.ephe, 'calc_ut', side_effect=ValueError('supplied position failure')):
                failed = instance.get_transit_events(refine_exact_moments=True)
        self.assertIs(type(failed), TransitEventsTimeRangeModel)
        self.assertEqual(failed, coarse)
        self.assertTrue(failed.events)
        self.assertIs(type(failed.events[0]), TransitEventModel)
        self.assertEqual(failed.events[0].model_fields_set, set(TransitEventModel.model_fields))
        failed.events[0].min_orb = 2.0
        self.assertEqual(failed.events[0].min_orb, 2.0)

    def test_base_exception_and_logging_errors_keep_original_identity(self):
        with synthetic(EventEphe()):
            instance = self.make()
            error = KeyboardInterrupt('transit cancelled')
            with patch.object(backend.ephe, 'calc_ut', side_effect=error):
                with self.assertRaises(KeyboardInterrupt) as caught:
                    instance.get_transit_events(refine_exact_moments=True)
                self.assertIs(caught.exception, error)
            self.assertTrue(instance.get_transit_events(refine_exact_moments=True).events)
            sparse = Factory(subject(), [subject(0), subject(10)], active_points=['Sun'],
                             active_aspects=[{'name': 'conjunction', 'orb': 3.0}])
            error = RuntimeError('public logging handler failure')
            with patch('logging.warning', side_effect=error):
                with self.assertRaises(RuntimeError) as caught:
                    sparse.get_transit_moments()
                self.assertIs(caught.exception, error)

    def test_public_signatures_and_docstrings_match_source(self):
        source = ast.parse(subprocess.check_output([
            'git', '-C', SOURCE_REPOSITORY, 'show',
            PIN + ':kerykeion/transits/factory.py'], text=True))
        current = ast.parse((ROOT / PATH).read_text())
        def declarations(tree):
            cls = next(node for node in tree.body if isinstance(node, ast.ClassDef)
                       and node.name == 'TransitsTimeRangeFactory')
            return cls, {node.name: node for node in cls.body if isinstance(node, ast.FunctionDef)
                         and (not node.name.startswith('_') or node.name == '__init__')}
        expected_class, expected = declarations(source)
        actual_class, actual = declarations(current)
        self.assertEqual(ast.get_docstring(expected_class, clean=False), ast.get_docstring(actual_class, clean=False))
        self.assertEqual(set(expected), set(actual))
        for name in expected:
            self.assertEqual(ast.dump(expected[name].args), ast.dump(actual[name].args))
            self.assertEqual(ast.dump(expected[name].returns) if expected[name].returns else None,
                             ast.dump(actual[name].returns) if actual[name].returns else None)
            self.assertEqual(ast.get_docstring(expected[name], clean=False), ast.get_docstring(actual[name], clean=False))


if __name__ == '__main__':
    unittest.main()
