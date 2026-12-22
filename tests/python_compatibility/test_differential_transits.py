"""Public transit events from supplied models with identical synthetic refinement."""

from __future__ import annotations

import contextlib
import importlib
import io
import json
import logging
import os
import sys
import unittest
import warnings
from pathlib import Path
from datetime import datetime, timedelta, timezone

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import real_backend, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT


from test_differential_moon_phase_details import (
    ROOT, EventEphe, normalized, synthetic,
)



def snapshot():
    from kerykeion.transits.factory import TransitsTimeRangeFactory as Factory
    from kerykeion.schemas.models import AstrologicalSubjectModel
    from kerykeion.utilities.core import get_kerykeion_point_from_degree

    def subject(offset, longitude, *, frame='Tropical'):
        point = get_kerykeion_point_from_degree(longitude % 360, 'Sun', 'AstrologicalPoint')
        point.speed = 1.0
        point.retrograde = False
        instant = datetime(2000, 1, 1, tzinfo=timezone.utc) + timedelta(days=offset)
        house_names = ['First', 'Second', 'Third', 'Fourth', 'Fifth', 'Sixth', 'Seventh',
                       'Eighth', 'Ninth', 'Tenth', 'Eleventh', 'Twelfth']
        houses = {name.lower() + '_house': get_kerykeion_point_from_degree(index * 30.0, name + '_House', 'House')
                  for index, name in enumerate(house_names)}
        return AstrologicalSubjectModel(
            name='Supplied', iso_formatted_utc_datetime=instant.isoformat(),
            iso_formatted_local_datetime=instant.isoformat(), julian_day=2451544.5 + offset,
            lat=0.0, lng=0.0, tz_str='UTC', city='Manual', nation='XX',
            sun=point, active_points=['Sun'], planets_names_list=['Sun'], houses_names_list=[],
            zodiac_type=frame, sidereal_mode=None, perspective_type='Apparent Geocentric',
            custom_ayanamsa_t0=None, custom_ayanamsa_ayan_t0=None,
            houses_system_identifier='P', houses_system_name='Placidus', lunar_phase=None,
            year=instant.year, month=instant.month, day=instant.day, hour=instant.hour, minute=instant.minute,
            day_of_week=instant.strftime('%A'), is_diurnal=True, **houses)

    natal = subject(0, 0.0)
    def events(samples, *, refine=False, **kwargs):
        instance = Factory(natal, samples, active_points=['Sun'],
            active_aspects=[{'name': 'conjunction', 'orb': 3.0}], **kwargs)
        return instance.get_transit_events(refine_exact_moments=refine, refinement_iterations=4)

    result = {}

    def observe(label, invoke, **state):
        logs = []

        class Capture(logging.Handler):
            def emit(self, record):
                if record.levelno >= logging.WARNING:
                    logs.append([record.levelname, record.getMessage()])

        handler = Capture()
        logger = logging.getLogger()
        logger.addHandler(handler)
        with contextlib.ExitStack() as cleanup, synthetic(EventEphe(**state)), warnings.catch_warnings(record=True) as caught:
            cleanup.callback(logger.removeHandler, handler)
            warnings.simplefilter('always')
            try:
                value = {'result': normalized(invoke())}
            except Exception as error:
                value = {'error': qualified_exception_class(type(error))}
            value['warnings'] = [[type(item.message).__name__, str(item.message)] for item in caught]
            value['logs'] = logs
        result[label] = value

    observe('ordinary', lambda: events([subject(i, lon) for i, lon in enumerate([357.0, 359.0, 0.0, 1.0, 3.0])]))
    observe('refined', lambda: events([subject(i, lon) for i, lon in enumerate([359.0, 0.0, 1.0])], refine=True))
    observe('multiple-passes', lambda: events([subject(i, lon) for i, lon in enumerate([359.0, 0.0, 1.0, 0.0, 359.0, 0.0, 1.0])]))
    observe('separate-runs', lambda: events([subject(i, lon) for i, lon in enumerate([359.0, 0.0, 20.0, 20.0, 0.0, 1.0])]))
    observe('no-events', lambda: events([subject(0, 90.0), subject(1, 91.0)]))
    observe('empty', lambda: events([]))
    observe('single/truncated', lambda: events([subject(0, 1.0)]))
    observe('frame-warning', lambda: events([subject(0, 0.0, frame='Sidereal')]))
    observe('order-warning', lambda: events([subject(1, 1.0), subject(0, 0.0)]))
    observe('sampling-warning', lambda: events([subject(0, 0.0), subject(10, 1.0)]))
    observe('invalid/axis-orb', lambda: events([], axis_orb_limit=0.0))

    def moments_and_mutation():
        sample = subject(0, 90.0)
        points = ['Sun']
        aspects = [{'name': 'conjunction', 'orb': 3.0}]
        instance = Factory(natal, [sample], active_points=points, active_aspects=aspects)
        points.clear()
        aspects[0]['orb'] = 0.01
        before = instance.get_transit_moments(include_subjects=True)
        sample.sun.abs_pos = 1.0
        after = instance.get_transit_moments(include_subjects=True)
        return {'copied_points': instance.active_points, 'copied_aspects': instance.active_aspects,
                'before': normalized(before), 'after': normalized(after),
                'natal_identity': after.subject is natal,
                'sample_identity': after.transits[0].subject is sample}
    observe('public/mutable-inputs', moments_and_mutation)
    observe('refinement/failure-keeps-coarse', lambda: events(
        [subject(i, lon) for i, lon in enumerate([359.0, 0.0, 1.0])], refine=True), fail=True)
    def non_geocentric():
        base = natal.model_copy(update={'perspective_type': 'Heliocentric'})
        samples = [subject(i, lon).model_copy(update={'perspective_type': 'Heliocentric'})
                   for i, lon in enumerate([359.0, 0.0, 1.0])]
        return Factory(base, samples, active_points=['Sun'],
                       active_aspects=[{'name': 'conjunction', 'orb': 3.0}]).get_transit_events(
                           refine_exact_moments=True)
    observe('refinement/non-geocentric', non_geocentric)
    return result


class TransitEventsDifferential(unittest.TestCase):
    def test_public_group_matches_reference(self):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        source_python = SOURCE_PYTHON
        commands = {
            'source': [str(source_python), '-B', str(Path(__file__).resolve()), '--snapshot', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--snapshot'],
        }
        outputs = run_children(commands, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
        source, candidate = [json.loads(outputs[name]) for name in ('source', 'candidate')]
        self.assertEqual(set(source), set(candidate))
        self.assertIn('result', source['ordinary'])
        self.assertTrue(source['ordinary']['result']['fields']['events'])
        for case in source:
            with self.subTest(case=case):
                self.assertEqual(source[case], candidate[case])


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] == '--snapshot':
        if len(sys.argv) > 2:
            sys.path.insert(0, str(ROOT))
            from tools.rust_core.differential import verify_source
            root = Path(sys.argv[2])
            verify_source(root, SOURCE_REPOSITORY)
            sys.path.insert(0, str(root))
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion
            if len(sys.argv) == 2:
                sys.path.insert(0, str(ROOT))
                from installed_differential import snapshot_package_root
                candidate_root = snapshot_package_root(ROOT)
                assert Path(kerykeion.__file__).resolve().is_relative_to(candidate_root)
            importlib.import_module('kerykeion.transits.factory')
        print(json.dumps(snapshot(), ensure_ascii=False))
    else:
        unittest.main()
