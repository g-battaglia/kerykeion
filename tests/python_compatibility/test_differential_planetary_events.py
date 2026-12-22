"""Public phenomena and nodes with identical synthetic ephe inputs on both sides."""
from __future__ import annotations

import contextlib
import importlib
import io
import json
import logging
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import real_backend, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

from test_differential_moon_phase_details import ROOT, EventEphe, normalized


class PlanetaryEphe(EventEphe):
    """Declared raw tuples, scripted ordinary failures and cancellation only."""
    def __init__(self, mode='ordinary'):
        super().__init__()
        self.mode = mode
        self.error = KeyboardInterrupt('planetary calculation cancelled') if mode == 'cancel' else RuntimeError('supplied planetary calculation unavailable')
        self.flags = set()
        self.cleaned = 0
        self.sidereal = []

    def reset_session(self):
        self.cleaned += 1

    def set_sid_mode(self, *args):
        self.sidereal.append(list(args))

    def calc_ut(self, day, body, flags=2):
        self.flags.add(flags)
        if self.mode == 'sun-failure' and body == 0:
            raise self.error
        if self.mode == 'inner-failure' and body in (2, 3):
            raise self.error
        return ((20.0 if body == 0 else 300.0 if body == 2 else 40.0), 0.0, 1.0, 0.0, 0.0, 0.0), flags

    def refuse(self, body):
        if self.mode in ('all-failure', 'cancel') or self.mode == 'partial' and body == 4:
            raise self.error

    def pheno_ut(self, day, body, flags=2):
        self.flags.add(flags)
        self.refuse(body)
        if self.mode == 'short':
            return (1.0,)
        elongation = {1: 0.2832996, 2: 8.4999996, 3: 16.9999996}.get(body, 20.12345678)
        return 30.123456789, 0.512345678, elongation, 0.01234567895, -1.23456789

    def nod_aps_ut(self, day, body, method, flags=258):
        self.flags.add(flags)
        self.refuse(body)
        if self.mode == 'short':
            return ((1.0,),)
        return tuple((value + body + method, 0.0, 1.0, 0.0, 0.0, 0.0)
                     for value in (-360.0, -0.0, 359.9, 721.25))

    def get_ayanamsa_ex_ut(self, day, flags=258):
        self.flags.add(flags)
        if self.mode == 'ayanamsa-failure':
            raise self.error
        return flags, 24.7


@contextlib.contextmanager
def planetary_provider(provider):
    backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
    with contextlib.ExitStack() as stack:
        for name in ('calc_ut', 'pheno_ut', 'nod_aps_ut', 'get_ayanamsa_ex_ut', 'set_sid_mode', 'reset_session'):
            stack.enter_context(patch.object(backend.ephe, name, getattr(provider, name), create=name == 'reset_session'))
        yield


def snapshot():
    from kerykeion.planetary_phenomena.factory import PlanetaryPhenomenaFactory as Phenomena, classify_solar_phase
    from kerykeion.planetary_nodes.factory import PlanetaryNodesFactory as Nodes, PlanetaryNodeModel
    from kerykeion.schemas.models import AstrologicalSubjectModel, SolarPhaseThresholdsModel
    groups = {name: {} for name in ('phenomena', 'nodes', 'models')}

    def subject(**extra):
        return AstrologicalSubjectModel.model_construct(
            julian_day=2451545.0, iso_formatted_utc_datetime='2000-01-01T12:00:00+00:00',
            zodiac_type=extra.pop('zodiac_type', 'Tropical'), sidereal_mode=extra.pop('sidereal_mode', None),
            custom_ayanamsa_t0=extra.pop('custom_ayanamsa_t0', None),
            custom_ayanamsa_ayan_t0=extra.pop('custom_ayanamsa_ayan_t0', None), **extra)

    def observe(group, label, invoke, mode='ordinary'):
        provider = PlanetaryEphe(mode)
        records = []
        class Capture(logging.Handler):
            def emit(self, record):
                if record.levelno >= logging.WARNING:
                    records.append([record.name, record.levelname, record.getMessage()])
        logger = logging.getLogger('kerykeion')
        handler = Capture()
        logger.addHandler(handler)
        try:
            with planetary_provider(provider):
                try:
                    result = invoke()
                    value = {'result': normalized(result)}
                    if hasattr(result, 'nodes'):
                        value['aliases'] = [[row.periapsis is row.perihelion, row.apoapsis is row.aphelion] for row in result.nodes]
                        if result.nodes:
                            result.nodes[0].periapsis.name = 'mutable apsis'
                            value['mutable_alias'] = result.nodes[0].perihelion.name
                except BaseException as error:
                    value = {'error': qualified_exception_class(type(error)), 'same_callback': error is provider.error}
                value.update(logs=records, flags=sorted(provider.flags), cleanup=provider.cleaned,
                             sidereal=provider.sidereal)
                groups[group][label] = value
        finally:
            logger.removeHandler(handler)

    for selection in (None, [], ['Venus', 'Mars', 'Venus'], ['Unknown', 'Z', 'Unknown']):
        observe('phenomena', 'selection/' + repr(selection), lambda selection=selection:
                Phenomena.from_julian_day(2451545.0, selection))
    observe('phenomena', 'from-subject', lambda: Phenomena.from_subject(subject(), ['Moon', 'Mercury', 'Venus']))
    observe('phenomena', 'missing-jd', lambda: Phenomena.from_subject(subject().model_copy(update={'julian_day': None})))
    for day in (float('nan'), float('inf'), 'bad', None):
        observe('phenomena', 'bad-jd/' + repr(day), lambda day=day: Phenomena.from_julian_day(day))
    for mode in ('partial', 'all-failure', 'sun-failure', 'inner-failure', 'short', 'cancel'):
        observe('phenomena', 'provider/' + mode, lambda: Phenomena.from_julian_day(2451545.0, ['Mercury', 'Venus', 'Mars']), mode)
    thresholds = SolarPhaseThresholdsModel(cazimi_deg=1.0, combust_deg=10.0, under_beams_deg=20.0)
    def supplied_thresholds():
        result = Phenomena.from_julian_day(2451545.0, ['Moon', 'Mercury', 'Venus'], thresholds)
        return {'result': normalized(result), 'same_thresholds': result.solar_phase_thresholds is thresholds}
    observe('models', 'threshold-alias', supplied_thresholds)
    for field, value in (('cazimi_deg', 10.0), ('cazimi_deg', -1.0)):
        def mutated(field=field, value=value):
            model = SolarPhaseThresholdsModel()
            setattr(model, field, value)
            return Phenomena.from_julian_day(2451545.0, ['Mars'], model)
        observe('models', 'threshold-mutation/' + repr((field, value)), mutated)
    for elongation in (0.1, 0.2833, 8.5, 17.0, 180.0):
        observe('models', 'classify/' + repr(elongation), lambda elongation=elongation:
                classify_solar_phase(elongation, SolarPhaseThresholdsModel()))

    for method in ('mean', 'osculating', 'Mean'):
        for selection in (None, [], ['Mars', 'Moon', 'Mars'], ['Unknown', 'Z', 'Unknown'], ['Unknown', 'Sun']):
            observe('nodes', repr((method, selection)), lambda method=method, selection=selection:
                    Nodes.from_julian_day(2451545.0, method, selection))
    for mode in (None, 'LAHIRI', 'USER'):
        extra = {'custom_ayanamsa_t0': 2451545.0, 'custom_ayanamsa_ayan_t0': 24.7} if mode == 'USER' else {}
        observe('nodes', 'sidereal/' + str(mode), lambda mode=mode, extra=extra:
                Nodes.from_subject(subject(zodiac_type='Sidereal', sidereal_mode=mode, **extra), planets=['Moon', 'Mars']))
    for zodiac, mode in (('Galactic', None), ('Sidereal', 'NOPE'), ('Sidereal', 'USER')):
        observe('nodes', 'invalid-frame/' + repr((zodiac, mode)), lambda zodiac=zodiac, mode=mode:
                Nodes.from_subject(subject(zodiac_type=zodiac, sidereal_mode=mode), planets=['Mars']))
    observe('nodes', 'missing-jd', lambda: Nodes.from_subject(subject().model_copy(update={'julian_day': None})))
    for day in (float('nan'), float('inf'), 'bad', None):
        observe('nodes', 'bad-jd/' + repr(day), lambda day=day: Nodes.from_julian_day(day))
    for mode in ('partial', 'all-failure', 'short', 'cancel'):
        observe('nodes', 'provider/' + mode, lambda: Nodes.from_julian_day(2451545.0, planets=['Moon', 'Mars']), mode)
    observe('nodes', 'provider/ayanamsa-failure', lambda:
            Nodes.from_subject(subject(zodiac_type='Sidereal', sidereal_mode='LAHIRI'), planets=[]), 'ayanamsa-failure')

    def aliases(explicit=False, null=False):
        row = Nodes.from_julian_day(2451545.0, planets=['Moon']).nodes[0]
        data = dict(planet_name='Moon', ascending_node=row.ascending_node, descending_node=row.descending_node,
                    perihelion=row.perihelion, aphelion=row.aphelion)
        if explicit:
            data.update(periapsis=row.ascending_node, apoapsis=row.descending_node, apsis_kind='heliocentric')
        if null:
            data['periapsis'] = None
        result = PlanetaryNodeModel.model_validate(data)
        return {'result': normalized(result), 'peri_alias': result.periapsis is row.perihelion,
                'apo_alias': result.apoapsis is row.aphelion}
    observe('models', 'legacy-aliases', aliases)
    observe('models', 'explicit-aliases', lambda: aliases(explicit=True))
    observe('models', 'explicit-null', lambda: aliases(null=True))
    return groups


class PlanetaryEventsDifferential(unittest.TestCase):
    def compare(self, group):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        source_python = SOURCE_PYTHON
        outputs = run_children({
            'source': [str(source_python), '-B', str(Path(__file__).resolve()), '--snapshot', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--snapshot'],
        }, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
        source, candidate = [json.loads(outputs[name])[group] for name in ('source', 'candidate')]
        self.assertEqual(set(source), set(candidate))
        for case in source:
            with self.subTest(case=case):
                self.assertEqual(source[case], candidate[case])

    def test_phenomena_public_outputs_errors_and_callbacks(self):
        self.compare('phenomena')

    def test_nodes_public_outputs_frames_and_callbacks(self):
        self.compare('nodes')

    def test_canonical_model_fields_aliases_and_mutation(self):
        self.compare('models')


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] == '--snapshot':
        if len(sys.argv) > 2:
            sys.path.insert(0, str(ROOT))
            from tools.rust_core.differential import verify_source
            verify_source(Path(sys.argv[2]), SOURCE_REPOSITORY)
            sys.path.insert(0, sys.argv[2])
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion
            if len(sys.argv) == 2:
                sys.path.insert(0, str(ROOT))
                from installed_differential import snapshot_package_root
                candidate_root = snapshot_package_root(ROOT)
                assert Path(kerykeion.__file__).resolve().is_relative_to(candidate_root)
            importlib.import_module('kerykeion.planetary_phenomena.factory')
            importlib.import_module('kerykeion.planetary_nodes.factory')
        result = snapshot()
        if len(sys.argv) > 2:
            verify_source(Path(sys.argv[2]), SOURCE_REPOSITORY)
        print(json.dumps(result, ensure_ascii=False))
    else:
        unittest.main()
