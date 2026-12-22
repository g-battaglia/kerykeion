"""Public primary-direction outputs with one supplied ephemeris on both sides.

Calendar-independent provider values are synthetic. Source and candidate run in
separate pinned processes; model observations remain in child pipes and memory.
"""
from __future__ import annotations
import contextlib
import json
import logging
import os
from pathlib import Path
import sys
import unittest
import warnings
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import real_backend, EPHE_DIR, SOURCE_PYTHON, SOURCE_ROOT
from installed_differential import installed_observations
from test_differential_moon_phase_details import print_snapshot

ROOT = Path(__file__).resolve().parents[2]


def snapshot():
    from kerykeion.primary_directions import PrimaryDirectionsFactory as Factory
    from kerykeion.ephemeris_backend import backend
    from kerykeion.schemas.models import AstrologicalSubjectModel
    import kerykeion.astrological_subject.factory as subjects
    fixture = json.loads((ROOT / 'validation/references/reference-chartdata/first_subject.json').read_text())
    groups = {name: {} for name in ('speculum', 'directions', 'settings', 'errors', 'callbacks', 'identity')}

    class Provider:
        def __init__(self, fail=None): self.fail, self.calls = fail, []
        def calc_ut(self, jd, body, flags):
            self.calls.append('obliquity' if body == -1 else 'position')
            if body == -1:
                if self.fail == 'obliquity': raise ValueError('supplied obliquity unavailable')
                return (23.44, 0., 0., 0., 0., 0.), flags
            if self.fail == 'position' and body == 1: raise RuntimeError('supplied equatorial unavailable')
            return (100. + body * 11., 5. + body, 1., 0., 0., 0.), flags
        def calc_pctr(self, jd, body, center, flags):
            self.calls.append('planetocentric')
            return (100. + body * 11., 5. + body, 1., 0., 0., 0.), flags
        def sidtime(self, jd):
            self.calls.append('sidtime')
            if self.fail == 'sidtime': raise RuntimeError('supplied sidereal time unavailable')
            return 6.
        def deltat(self, jd): self.calls.append('deltat'); return .001

    def subject(**updates):
        value = AstrologicalSubjectModel.model_validate(fixture)
        for name, field in updates.items(): setattr(value, name, field)
        return value

    def canonical(value):
        if hasattr(type(value), 'model_fields'):
            return {'type': type(value).__module__ + '.' + type(value).__name__,
                    'fields': {name: canonical(getattr(value, name)) for name in type(value).model_fields},
                    'fields_set': sorted(value.model_fields_set)}
        if isinstance(value, (list, tuple)): return [canonical(item) for item in value]
        if isinstance(value, dict): return {key: canonical(item) for key, item in value.items()}
        return value

    def observe(group, label, call, fail=None):
        provider, records = Provider(fail), []
        class Capture(logging.Handler):
            def emit(self, record): records.append([record.name, record.levelname, record.getMessage()])
        logger, handler = logging.getLogger(), Capture()
        previous = logger.level
        logger.setLevel(logging.DEBUG); logger.addHandler(handler)
        try:
            with contextlib.ExitStack() as cleanup, warnings.catch_warnings(record=True) as emitted:
                for name in ('calc_ut', 'calc_pctr', 'sidtime', 'deltat'):
                    cleanup.enter_context(patch.object(backend.ephe, name, getattr(provider, name)))
                warnings.simplefilter('always')
                try: result = {'value': canonical(call())}
                except Exception as error: result = {'error': qualified_exception_class(type(error))}
                result['warnings'] = [[type(item.message).__name__, str(item.message)] for item in emitted]
            result['logs'] = records
            groups[group][label] = result
        finally: logger.removeHandler(handler); logger.setLevel(previous)

    frames = [({}, 'ordinary'), ({'zodiac_type': 'Sidereal', 'sidereal_mode': 'LAHIRI', 'ayanamsa_value': 24.}, 'sidereal'),
              ({'perspective_type': 'Topocentric', 'altitude': 1200.}, 'topocentric'),
              ({'perspective_type': 'Heliocentric'}, 'heliocentric'), ({'perspective_type': 'Selenocentric'}, 'selenocentric'),
              ({'year': -44, 'julian_day': 1705000.}, 'bce'), ({'lat': 80.}, 'polar')]
    for updates, name in frames:
        observe('speculum', name, lambda updates=updates: Factory.compute_speculum(subject(**updates)))
        for rate in ('ptolemy', 'naibod'):
            observe('directions', name + '/' + rate, lambda updates=updates, rate=rate: Factory.compute(subject(**updates), max_years=50., rate_key=rate))
    for names in ([], ['square'], ['square', 'conjunction', 'square']):
        observe('directions', repr(names), lambda names=names: Factory.compute(subject(), max_years=400., aspects=names))
    for maximum in (0., .1, 1., 400.):
        observe('directions', 'window/' + str(maximum), lambda maximum=maximum: Factory.compute(subject(), max_years=maximum))

    def settings_call(points=None, angles=None, planets=None):
        with contextlib.ExitStack() as cleanup:
            if points is not None: cleanup.enter_context(patch.object(Factory, 'DIRECTION_POINTS', points))
            if angles is not None: cleanup.enter_context(patch.object(Factory, 'ASPECT_ANGLES', angles))
            if planets is not None: cleanup.enter_context(patch.object(subjects, 'STANDARD_PLANETS', planets))
            return Factory.compute_speculum(subject()), Factory.compute(subject(), max_years=100.)
    for points in ([], ['Moon', 'Sun', 'Moon'], ['Mars', 'Ascendant', 'Sun']):
        observe('settings', 'points/' + repr(points), lambda points=points: settings_call(points=points))
    for angles in ({'square': 90, 'conjunction': 0}, {'owned': 40.5, 'opposition': 180}):
        observe('settings', 'angles/' + repr(angles), lambda angles=angles: settings_call(angles=angles))
    observe('settings', 'public-planets', lambda: settings_call(planets=dict(subjects.STANDARD_PLANETS, Mars=2)))

    for options in ({'rate_key': 'wrong\'key'}, {'max_years': -1.}, {'aspects': 'square'}, {'aspects': b'square'},
                    {'aspects': ['owned', 'owned']}, {'aspects': [17, None, 'owned']}):
        observe('errors', repr(options), lambda options=options: Factory.compute(subject(), **options))
    for changes in ({'julian_day': None}, {'lat': None}, {'lng': None}, {'lat': 91.}, {'lng': 181.}):
        observe('errors', repr(changes), lambda changes=changes: Factory.compute(subject(**changes)))
    for fail in ('obliquity', 'sidtime', 'position'):
        observe('callbacks', fail + '/speculum', lambda: Factory.compute_speculum(subject()), fail)
        observe('callbacks', fail + '/directions', lambda: Factory.compute(subject(), max_years=100.), fail)
    def identity():
        original = subject(); before = canonical(original)
        first = Factory.compute_speculum(original); second = Factory.compute_speculum(original)
        first[0].name = 'Changed result'
        return before == canonical(original), second[0].name != first[0].name, sorted(second[0].model_fields_set)
    observe('identity', 'independent-result', identity)
    return groups


class PrimaryDirectionsDifferential(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        observed = installed_observations(unittest.TestCase(), Path(__file__))
        if observed is not None:
            cls.source, cls.candidate = observed
            return
        from tools.rust_core.differential import run_children
        commands = {'source': [str(SOURCE_PYTHON), '-I', '-B', str(Path(__file__).resolve()), '--snapshot', str(SOURCE_ROOT)],
                    'candidate': [sys.executable, '-I', '-B', str(Path(__file__).resolve()), '--snapshot']}
        output = run_children(commands, dict(os.environ, KERYKEION_BACKEND=real_backend(), KERYKEION_EPHE_PATH=EPHE_DIR, SWISSEPH_EPHE_DIR=EPHE_DIR), parallel=False)
        cls.source, cls.candidate = (json.loads(output[name]) for name in ('source', 'candidate'))
    def compare(self, group):
        self.assertEqual(set(self.source[group]), set(self.candidate[group]))
        for case, value in self.source[group].items():
            with self.subTest(case=case): self.assertTrue(self.candidate[group][case] == value, f'Public primary-direction mismatch: {group}/{case}')
    def test_speculum_public_models(self): self.compare('speculum')
    def test_direction_arcs_sorting_rates_and_windows(self): self.compare('directions')
    def test_public_mutable_tables(self): self.compare('settings')
    def test_kerykeion_errors(self): self.compare('errors')
    def test_captured_provider_and_fallback(self): self.compare('callbacks')
    def test_result_identity_and_field_sets(self): self.compare('identity')


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] == '--snapshot':
        print_snapshot(snapshot)
    else: unittest.main()
