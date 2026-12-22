"""Public fixed-star inventory and discovery against the canonical source domain."""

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
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import (
    EPHE_DIR, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT, real_backend,
)


from test_differential_moon_phase_details import (
    ROOT, EventEphe, normalized, synthetic,
)


class StarEphe(EventEphe):
    """Every supplied catalog star is at the same manual test longitude."""

    def fixstar_ut(self, name, jd, flags=2):
        self.calculations += 1
        if self.fail:
            raise RuntimeError('synthetic star unavailable')
        longitude = 0.0 if flags & self.FLG_EQUATORIAL else 10.0
        return (longitude, 1.0, 1.0, 0.0, 0.0, 0.0), name, flags


@contextlib.contextmanager
def star_provider(provider):
    with synthetic(provider), patch.object(
            importlib.import_module('kerykeion.ephemeris_backend.backend').ephe,
            'fixstar_ut', provider.fixstar_ut):
        yield


class StarSessionCancellation(BaseException):
    """A documented replacement reader can cancel the whole scan."""


class ConfiguredStarEphe(StarEphe):
    """Synthetic reader whose public output requires the entry configuration."""

    SIDM_USER, SIDM_LAHIRI, SIDM_FAGAN_BRADLEY = 255, 1, 0

    def __init__(self, *, mode='ordinary', expected_sidereal=None):
        super().__init__()
        self.mode = mode
        self.expected_sidereal = expected_sidereal
        self.selected_path = self.selected_sidereal = self.first_name = None
        self.calls = []
        self.failure = None
        self.all_reads_configured = True
        self.read_flags = []

    def set_ephe_path(self, path):
        self.calls.append(['path', path])
        self.selected_path = path
        if self.mode in ('path-error', 'path-and-cleanup'):
            self.failure = KeyError('star entry path refusal')
            raise self.failure

    def get_library_path(self):
        # The 6.1.1 Lib facade reads the path back before applying the frame.
        # Keep the missing mode setter as a separate cleanup failure.
        return self.selected_path

    def set_sid_mode(self, *values):
        self.calls.append(['sidereal', *values])
        self.selected_sidereal = values
        if self.mode == 'sidereal-error':
            self.failure = LookupError('star entry frame refusal')
            raise self.failure

    def reset_session(self):
        self.calls.append(['reset'])
        self.selected_sidereal = None
        if self.mode in ('cleanup', 'path-and-cleanup', 'body-and-cleanup'):
            self.failure = RuntimeError('star cleanup refusal')
            raise self.failure

    def fixstar_ut(self, name, jd, flags=2):
        self.calculations += 1
        if flags not in self.read_flags:
            self.read_flags.append(flags)
        expected_sidereal = (self.expected_sidereal,) if self.mode != 'observe-default' else ((0,), (1,))
        configured = (self.selected_path == '/synthetic/star-session' and
                      self.selected_sidereal in expected_sidereal)
        self.all_reads_configured = self.all_reads_configured and configured
        if self.mode == 'body-and-cleanup':
            self.failure = StarSessionCancellation('star reader cancellation')
            raise self.failure
        if not configured:
            raise AssertionError('replacement star reader was not configured')
        if self.first_name is None:
            self.first_name = name
        longitude = 0.0 if flags & self.FLG_EQUATORIAL else (10.0 if name == self.first_name else 110.0)
        return (longitude, 1.0, 1.0, 0.0, 0.0, 0.0), name, flags


def session_snapshot():
    """Same declared providers and inputs exercise public scan entry and exit.

    Only synthetic positions are produced. Source's imported ``ephe`` alias and
    the live backend seam receive the same object before each public call.
    No internal helper, model method or result expectation is replaced.
    """
    backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
    factory = importlib.import_module('kerykeion.fixed_stars.factory')
    settings = importlib.import_module('kerykeion.settings.config_constants')
    from kerykeion.schemas.models import AstrologicalSubjectModel
    from kerykeion.utilities.core import get_kerykeion_point_from_degree
    houses = {name.lower() + '_house': get_kerykeion_point_from_degree(index * 30.0, name + '_House', 'House')
              for index, name in enumerate(['First', 'Second', 'Third', 'Fourth', 'Fifth', 'Sixth', 'Seventh',
                                           'Eighth', 'Ninth', 'Tenth', 'Eleventh', 'Twelfth'])}
    point = get_kerykeion_point_from_degree(10.0, 'Sun', 'AstrologicalPoint')
    subject = AstrologicalSubjectModel.model_construct(
        name='Manual session', julian_day=2451544.5, sun=point, planets_names_list=['Sun'],
        houses_names_list=[point.name for point in houses.values()], active_points=['Sun'],
        zodiac_type='Tropical', sidereal_mode=None, perspective_type='Apparent Geocentric',
        houses_system_identifier='P', houses_system_name='Placidus', **houses)
    result = {}

    def observe(label, *, zodiac='Tropical', sidereal=None, epoch=None, offset=None,
                expected=None, mode='ordinary', nested=False, empty=False):
        provider = ConfiguredStarEphe(mode=mode, expected_sidereal=expected)
        value = subject.model_copy(update={
            'zodiac_type': zodiac, 'sidereal_mode': sidereal,
            'custom_ayanamsa_t0': epoch, 'custom_ayanamsa_ayan_t0': offset,
            **({'active_points': []} if empty else {}),
        })

        def invoke():
            try:
                return {'result': normalized(factory.FixedStarDiscoveryFactory.find_prominent_stars(value, 0.0))}
            except BaseException as error:
                return {'error': qualified_exception_class(type(error)),
                        'same_callback_error': error is provider.failure}

        with contextlib.ExitStack() as stack:
            stack.enter_context(patch.object(backend, 'ephe', provider))
            stack.enter_context(patch.object(factory, 'ephe', provider, create=True))
            stack.enter_context(patch.object(backend, 'EPHE_DATA_PATH', '/synthetic/star-session'))
            stack.enter_context(patch.object(settings, 'DEFAULT_SIDEREAL_MODE', 'LAHIRI'))
            if nested:
                with backend.ephemeris_session(zodiac_type='Sidereal', sidereal_mode='LAHIRI'):
                    before = len(provider.calls)
                    record = invoke()
                    record['calls_during_scan'] = provider.calls[before:]
            else:
                record = invoke()
        result[label] = dict(record, calls=provider.calls, reads=provider.calculations,
                             read_flags=provider.read_flags,
                             all_reads_configured=provider.all_reads_configured)

    observe('tropical')
    observe('lahiri', zodiac='Sidereal', sidereal='LAHIRI', expected=(1,))
    observe('user', zodiac='Sidereal', sidereal='USER', epoch=2451545.0, offset=24.0,
            expected=(255, 2451545.0, 24.0))
    observe('live-default', zodiac='Sidereal', mode='observe-default')
    observe('nested', nested=True, expected=(1,))
    observe('empty', empty=True)
    observe('nested-empty', nested=True, empty=True, expected=(1,))
    for mode in ('path-error', 'path-and-cleanup', 'cleanup', 'body-and-cleanup'):
        observe(mode, mode=mode)
    observe('sidereal-error', zodiac='Sidereal', sidereal='LAHIRI', expected=(1,), mode='sidereal-error')
    observe('after-errors')
    return result


def snapshot():
    from kerykeion.fixed_stars.catalog import FixedStarCatalog, star_slug
    from kerykeion.fixed_stars.factory import FixedStarDiscoveryFactory
    from kerykeion.schemas.models import AstrologicalSubjectModel
    from kerykeion.utilities.core import get_kerykeion_point_from_degree
    houses = {name.lower() + '_house': get_kerykeion_point_from_degree(index * 30.0, name + '_House', 'House')
              for index, name in enumerate(['First', 'Second', 'Third', 'Fourth', 'Fifth', 'Sixth', 'Seventh',
                                           'Eighth', 'Ninth', 'Tenth', 'Eleventh', 'Twelfth'])}
    point = get_kerykeion_point_from_degree(10.0, 'Sun', 'AstrologicalPoint')
    subject = AstrologicalSubjectModel.model_construct(
        name='Manual', julian_day=2451544.5, sun=point, planets_names_list=['Sun'],
        houses_names_list=[point.name for point in houses.values()], active_points=['Sun'],
        zodiac_type='Tropical', sidereal_mode=None, perspective_type='Apparent Geocentric',
        houses_system_identifier='P', houses_system_name='Placidus', **houses)

    result = {}

    def observe(label, invoke, **state):
        logs = []

        class Capture(logging.Handler):
            def emit(self, record):
                if record.levelno >= logging.WARNING:
                    logs.append([record.levelname, record.getMessage()])

        handler = Capture()
        logger = logging.getLogger('kerykeion')
        logger.addHandler(handler)
        with contextlib.ExitStack() as cleanup, star_provider(StarEphe(**state)), warnings.catch_warnings(record=True) as caught:
            cleanup.callback(logger.removeHandler, handler)
            warnings.simplefilter('always')
            try:
                value = {'result': normalized(invoke())}
            except Exception as error:
                value = {'error': qualified_exception_class(type(error))}
            value['warnings'] = [[type(item.message).__name__, str(item.message)] for item in caught]
            value['logs'] = logs
        result[label] = value

    observe('catalog/list', FixedStarCatalog.list_all)
    observe('catalog/count', FixedStarCatalog.count)
    observe('catalog/find', lambda: [FixedStarCatalog.find(name) for name in (
        'Regulus', 'REGULUS', ' Deneb-Algedi ', 'deneb_algedi', '\x1cRegulus\x1f',
        'not-a-catalog-star', '',
    )])
    observe('catalog/known', lambda: [FixedStarCatalog.is_known_name(name) for name in (
        'Regulus', 'REGULUS', ' Deneb-Algedi ', 'deneb_algedi',
        'not-a-catalog-star', '',
    )])
    observe('catalog/slugs-text', lambda: [star_slug(name) for name in (
        ' Deneb-Algedi ', '  Alpha  Centauri ', '\x1cRegulus\x1f', 'İ-ΣΟΣ', '',
    )])
    def metadata_contract():
        entries = FixedStarCatalog.list_all()
        entry = entries[0]
        try:
            entry.name = 'mutation must fail'
        except Exception as error:
            frozen = qualified_exception_class(type(error))
        else:
            frozen = None
        return {'class': type(entry).__name__, 'fields_set': sorted(entry.model_fields_set),
                'frozen': frozen, 'new_list': entries is not FixedStarCatalog.list_all(),
                'matching_entry': FixedStarCatalog.find(entry.name) is entry}
    observe('catalog/models', metadata_contract)
    # A frozenset has membership, not iteration order, as its public value.
    observe('catalog/slugs', lambda: sorted(FixedStarCatalog.known_slugs()))
    observe('discovery/ordinary', lambda: FixedStarDiscoveryFactory.find_prominent_stars(subject, 1.0))
    observe('discovery/empty-points', lambda: FixedStarDiscoveryFactory.find_prominent_stars(
        subject.model_copy(update={'active_points': []}), 1.0), fail=True)
    def replaced_public_star_method():
        ephe = importlib.import_module('kerykeion.ephemeris_backend.backend').ephe
        def forbidden_v2(*args, **kwargs):
            raise AssertionError('the public fixstar_ut callback was bypassed')
        with patch.object(ephe, 'fixstar2_ut', forbidden_v2, create=True):
            return FixedStarDiscoveryFactory.find_prominent_stars(subject, 1.0)
    observe('discovery/original-public-callback', replaced_public_star_method)

    observe('discovery/no-conjunction', lambda: FixedStarDiscoveryFactory.find_prominent_stars(
        subject.model_copy(update={'sun': get_kerykeion_point_from_degree(100.0, 'Sun', 'AstrologicalPoint')}), 1.0))
    observe('discovery/invalid-orb', lambda: FixedStarDiscoveryFactory.find_prominent_stars(subject, -1.0))
    observe('discovery/missing-date', lambda: FixedStarDiscoveryFactory.find_prominent_stars(
        subject.model_copy(update={'julian_day': None}), 1.0))
    return result


def swiss_v1_snapshot():
    """Compare only unchanged v1 Swiss calls and real discovery, in RAM."""
    from kerykeion.ephemeris_backend import backend
    from kerykeion.fixed_stars.factory import FixedStarDiscoveryFactory
    from installed_charts_support import observe, subject

    ephe = backend.ephe
    path = Path(os.environ['SWISSEPH_EPHE_DIR']).resolve()
    assert Path(backend.EPHE_DATA_PATH).resolve() == path, 'Swiss input directories differ'
    assert (path / 'sefstars.txt').is_file(), 'admitted Swiss catalog is required'
    ephe.set_ephe_path(str(path))
    output = {}
    queries = ['Regulus', 'Regulus,alLeo', ',alLeo', 'Algenib', '1', '2',
               'Regulus', 'Algenib', ',alOri', 'not-a-catalog-star']
    for mode, sidereal, epoch, offset in (
        ('Tropical', None, 0.0, 0.0),
        ('LAHIRI', ephe.SIDM_LAHIRI, 0.0, 0.0),
        ('USER', ephe.SIDM_USER, 2451545.0, 24.0),
        ('Tropical-after-USER', None, 0.0, 0.0),
    ):
        ephe.set_sid_mode(ephe.SIDM_FAGAN_BRADLEY if sidereal is None else sidereal,
                          epoch, offset)
        base = ephe.FLG_SWIEPH | ephe.FLG_SPEED
        if sidereal is not None:
            base |= ephe.FLG_SIDEREAL
        for day in (2451545.0, 1700000.5):
            for flags in (base, (base & ~ephe.FLG_SIDEREAL) | ephe.FLG_EQUATORIAL):
                rows = []
                for name in queries:
                    # Compare the same requested data preparation on both sides.
                    # A prior Moshier fallback can change the free C API's tidal
                    # setting; primary sessions own their path on every read.
                    ephe.set_ephe_path(str(path))
                    try:
                        rows.append((name, {'value': ephe.fixstar_ut(name, day, flags)}))
                    except Exception:
                        # Raw C argument/diagnostic text is outside the typed compatibility contract.
                        rows.append((name, {'unavailable': True}))
                assert 'value' in rows[0][1], 'Regulus must resolve'
                output['v1/' + repr((mode, day, flags))] = rows
            value = subject('Real v1 Swiss discovery')
            value.julian_day = day
            value.zodiac_type = 'Tropical' if sidereal is None else 'Sidereal'
            value.sidereal_mode = None if sidereal is None else mode
            value.custom_ayanamsa_t0 = epoch if mode == 'USER' else None
            value.custom_ayanamsa_ayan_t0 = offset if mode == 'USER' else None
            record = observe(lambda: normalized(
                FixedStarDiscoveryFactory.find_prominent_stars(value)))
            assert 'value' in record, 'real v1 discovery did not complete'
            output['discovery/' + repr((mode, day))] = record
    empty = subject('Empty v1 discovery')
    empty.active_points = []
    output['empty'] = observe(lambda: FixedStarDiscoveryFactory.find_prominent_stars(empty))
    assert output['empty']['value'] == [], 'empty discovery was not empty'
    return output


def default_mode_adjusted(label, record):
    if label != 'live-default':
        return record
    calls = record['calls']
    assert calls.count(['sidereal', 1]) == 1, calls
    return {**record, 'calls': [['sidereal', 0] if call == ['sidereal', 1] else call for call in calls]}


class FixedStarsDifferential(unittest.TestCase):
    def test_real_swiss_v1_session_discovery_matches_reference(self):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        source_python = SOURCE_PYTHON
        path = os.environ.get('SWISSEPH_EPHE_DIR', EPHE_DIR)
        outputs = run_children({
            'source': [str(source_python), '-B', str(Path(__file__).resolve()), '--swiss-v1', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--swiss-v1'],
        }, dict(os.environ, KERYKEION_BACKEND=real_backend(), SWISSEPH_EPHE_DIR=path,
                KERYKEION_EPHE_PATH=path), parallel=False)
        source, candidate = [json.loads(outputs[name]) for name in ('source', 'candidate')]
        self.assertEqual(set(source), set(candidate))
        for case in source:
            with self.subTest(case=case):
                self.assertTrue(source[case] == candidate[case], 'v1 Swiss discovery differs')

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
        self.assertIn('result', source['catalog/list'])
        self.assertIn('result', source['discovery/ordinary'])
        self.assertTrue(source['catalog/list']['result'])
        self.assertTrue(source['discovery/ordinary']['result'])
        for case in source:
            with self.subTest(case=case):
                self.assertTrue(source[case] == candidate[case], 'public catalog/discovery result differs: ' + case)

    def test_discovery_session_entry_cleanup_and_nested_guard_match_reference(self):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        outputs = run_children({
            'source': [str(SOURCE_PYTHON), '-B', str(Path(__file__).resolve()), '--star-session', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--star-session'],
        }, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
        source, candidate = [json.loads(outputs[name]) for name in ('source', 'candidate')]
        self.assertEqual(set(source), set(candidate))
        for label in ('tropical', 'lahiri', 'user', 'live-default', 'after-errors'):
            self.assertEqual(len(source[label]['result']), 1)
            self.assertTrue(source[label]['all_reads_configured'])
            self.assertGreater(source[label]['reads'], 0)
            self.assertEqual(source[label]['calls'][-1], ['reset'])
        self.assertEqual(source['nested']['error'], 'builtins.RuntimeError')
        for label in ('nested', 'nested-empty'):
            self.assertEqual(source[label]['calls_during_scan'], [])
            self.assertEqual(source[label]['reads'], 0)
        self.assertEqual(source['empty']['calls'], [])
        self.assertEqual(source['empty']['result'], [])
        self.assertEqual(source['nested-empty']['result'], [])
        for label, kind in (('path-error', 'KeyError'), ('sidereal-error', 'LookupError'),
                            ('path-and-cleanup', 'RuntimeError'), ('body-and-cleanup', 'RuntimeError')):
            self.assertEqual(source[label]['error'], 'builtins.' + kind)
            self.assertTrue(source[label]['same_callback_error'])
        for label in ('path-error', 'path-and-cleanup', 'sidereal-error'):
            self.assertEqual(source[label]['reads'], 0)
        for label in source:
            with self.subTest(case=label):
                self.assertEqual(default_mode_adjusted(label, source[label]), candidate[label])


def lib_catalog_admission(source):
    """Verify the reference SDK or the native handle before any star lookup."""
    from kerykeion.ephemeris_backend import backend
    from kerykeion.fixed_stars.catalog import FixedStarCatalog

    from installed_differential import admit_lib_snapshot

    admit_lib_snapshot(backend, source)
    assert FixedStarCatalog.count() == len(FixedStarCatalog.list_all()) == 1447


class ConfiguredLibStarEphe(ConfiguredStarEphe):
    """The same configured reader with Lib's required public cleanup setter."""
    def set_calc_mode(self, mode):
        self.calls.append(['calc_mode', mode])


def lib_session_snapshot(*, provider_class=ConfiguredStarEphe):
    """Same declared providers and inputs exercise public scan entry and exit.

    Only synthetic positions are produced. Source's imported ``ephe`` alias and
    the live backend seam receive the same object before each public call.
    No internal helper, model method or result expectation is replaced.
    """
    backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
    factory = importlib.import_module('kerykeion.fixed_stars.factory')
    settings = importlib.import_module('kerykeion.settings.config_constants')
    from kerykeion.schemas.models import AstrologicalSubjectModel
    from kerykeion.utilities.core import get_kerykeion_point_from_degree
    houses = {name.lower() + '_house': get_kerykeion_point_from_degree(index * 30.0, name + '_House', 'House')
              for index, name in enumerate(['First', 'Second', 'Third', 'Fourth', 'Fifth', 'Sixth', 'Seventh',
                                           'Eighth', 'Ninth', 'Tenth', 'Eleventh', 'Twelfth'])}
    point = get_kerykeion_point_from_degree(10.0, 'Sun', 'AstrologicalPoint')
    subject = AstrologicalSubjectModel.model_construct(
        name='Manual session', julian_day=2451544.5, sun=point, planets_names_list=['Sun'],
        houses_names_list=[point.name for point in houses.values()], active_points=['Sun'],
        zodiac_type='Tropical', sidereal_mode=None, perspective_type='Apparent Geocentric',
        houses_system_identifier='P', houses_system_name='Placidus', **houses)
    result = {}

    def observe(label, *, zodiac='Tropical', sidereal=None, epoch=None, offset=None,
                expected=None, mode='ordinary', nested=False, empty=False):
        provider = provider_class(mode=mode, expected_sidereal=expected)
        value = subject.model_copy(update={
            'zodiac_type': zodiac, 'sidereal_mode': sidereal,
            'custom_ayanamsa_t0': epoch, 'custom_ayanamsa_ayan_t0': offset,
            **({'active_points': []} if empty else {}),
        })

        def invoke():
            try:
                return {'result': normalized(factory.FixedStarDiscoveryFactory.find_prominent_stars(value, 0.0))}
            except BaseException as error:
                return {'error': qualified_exception_class(type(error)),
                        'same_callback_error': error is provider.failure}

        with contextlib.ExitStack() as stack:
            stack.enter_context(patch.object(backend, 'ephe', provider))
            stack.enter_context(patch.object(factory, 'ephe', provider, create=True))
            stack.enter_context(patch.object(backend, 'EPHE_DATA_PATH', '/synthetic/star-session'))
            stack.enter_context(patch.object(settings, 'DEFAULT_SIDEREAL_MODE', 'LAHIRI'))
            if nested:
                record = None
                try:
                    with backend.ephemeris_session(zodiac_type='Sidereal', sidereal_mode='LAHIRI'):
                        before = len(provider.calls)
                        record = invoke()
                        record['calls_during_scan'] = provider.calls[before:]
                except BaseException as error:
                    if record is None:
                        # Entry failed: do not mask it as an outer cleanup failure.
                        raise
                    record['outer_cleanup'] = {'error': qualified_exception_class(type(error))}
            else:
                record = invoke()
        result[label] = dict(record, calls=provider.calls, reads=provider.calculations,
                             read_flags=provider.read_flags,
                             all_reads_configured=provider.all_reads_configured)

    observe('tropical')
    observe('lahiri', zodiac='Sidereal', sidereal='LAHIRI', expected=(1,))
    observe('user', zodiac='Sidereal', sidereal='USER', epoch=2451545.0, offset=24.0,
            expected=(255, 2451545.0, 24.0))
    observe('live-default', zodiac='Sidereal', mode='observe-default')
    observe('nested', nested=True, expected=(1,))
    observe('empty', empty=True)
    observe('nested-empty', nested=True, empty=True, expected=(1,))
    for mode in ('path-error', 'path-and-cleanup', 'cleanup', 'body-and-cleanup'):
        observe(mode, mode=mode)
    observe('sidereal-error', zodiac='Sidereal', sidereal='LAHIRI', expected=(1,), mode='sidereal-error')
    observe('after-errors')
    return result


def lib_v1_snapshot(source):
    """The same v1 query/date/flag matrix on the selected compiled Lib catalog."""
    from kerykeion.ephemeris_backend import backend
    from kerykeion.fixed_stars.factory import FixedStarDiscoveryFactory
    from installed_charts_support import observe, subject

    ephe = backend.ephe
    lib_catalog_admission(source)
    path = Path(os.environ['KERYKEION_EPHE_PATH']).resolve()
    assert Path(backend.EPHE_DATA_PATH).resolve() == path, 'Lib input directories differ'
    ephe.set_ephe_path(str(path))
    # The Earth channel limits geocentric places, not catalog membership. Base
    # cannot serve the ancient date; wider tiers must still resolve Regulus.
    coverage = ephe.get_body_coverage(14, 2451545.0)
    if source is None:
        start, end = coverage['jd_start'], coverage['jd_end']
    else:
        start, end = coverage.jd_start, coverage.jd_end
    assert start < 2451545.0 < end
    output = {'earth-window': (start, end)}
    queries = ['Regulus', 'Regulus,alLeo', ',alLeo', 'Algenib', '1', '2',
               'Regulus', 'Algenib', ',alOri', 'not-a-catalog-star']
    for mode, sidereal, epoch, offset in (
        ('Tropical', None, 0.0, 0.0),
        ('LAHIRI', ephe.SIDM_LAHIRI, 0.0, 0.0),
        ('USER', ephe.SIDM_USER, 2451545.0, 24.0),
        ('Tropical-after-USER', None, 0.0, 0.0),
    ):
        ephe.set_sid_mode(ephe.SIDM_FAGAN_BRADLEY if sidereal is None else sidereal,
                          epoch, offset)
        base = ephe.FLG_SWIEPH | ephe.FLG_SPEED
        if sidereal is not None:
            base |= ephe.FLG_SIDEREAL
        for day in (2451545.0, 1700000.5):
            for flags in (base, (base & ~ephe.FLG_SIDEREAL) | ephe.FLG_EQUATORIAL):
                rows = []
                for name in queries:
                    try:
                        rows.append((name, {'value': ephe.fixstar_ut(name, day, flags)}))
                    except ephe.Error as error:
                        if not rows and not start <= day <= end:
                            assert type(error) is ephe.EphemerisRangeError
                            assert error.body_id == 14 and (error.start_jd, error.end_jd) == (start, end)
                            assert not start <= error.requested_jd <= end
                        rows.append((name, {'error': [type(error).__name__, str(error)]}))
                if start <= day <= end:
                    assert 'value' in rows[0][1], 'Regulus must resolve within coverage'
                else:
                    assert 'error' in rows[0][1], 'Regulus must report missing Earth coverage'
                output['v1/' + repr((mode, day, flags))] = rows
            value = subject('Real v1 Swiss discovery')
            value.julian_day = day
            value.zodiac_type = 'Tropical' if sidereal is None else 'Sidereal'
            value.sidereal_mode = None if sidereal is None else mode
            value.custom_ayanamsa_t0 = epoch if mode == 'USER' else None
            value.custom_ayanamsa_ayan_t0 = offset if mode == 'USER' else None
            record = observe(lambda: normalized(
                FixedStarDiscoveryFactory.find_prominent_stars(value)))
            assert 'value' in record, 'real v1 discovery did not complete'
            output['discovery/' + repr((mode, day))] = record
    empty = subject('Empty v1 discovery')
    empty.active_points = []
    output['empty'] = observe(lambda: FixedStarDiscoveryFactory.find_prominent_stars(empty))
    assert output['empty']['value'] == [], 'empty discovery was not empty'
    return output


class LibFixedStarsDifferential(unittest.TestCase):
    """Matched Lib real stars and separate complete/missing callback protocols."""

    def compare(self, mode):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        outputs = run_children({
            'source': [str(SOURCE_PYTHON), '-B', str(Path(__file__).resolve()), mode, str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), mode],
        }, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
        source, candidate = [json.loads(outputs[name]) for name in ('source', 'candidate')]
        self.assertEqual(set(source), set(candidate))
        for label in source:
            with self.subTest(case=label):
                expected = default_mode_adjusted(label, source[label]) if 'star-session' in mode else source[label]
                self.assertEqual(expected, candidate[label])
        return source

    def test_real_lib_v1_session_discovery_matches_reference(self):
        self.compare('--lib-v1')

    def test_public_group_matches_reference(self):
        # Reuse the unchanged public catalog/synthetic-reader assertions.
        FixedStarsDifferential.test_public_group_matches_reference(self)

    def test_original_provider_reports_missing_lib_mode_setter(self):
        source = self.compare('--lib-star-session')
        for label in ('tropical', 'lahiri', 'user', 'live-default', 'after-errors'):
            self.assertEqual(source[label]['error'], 'builtins.AttributeError')
            self.assertGreater(source[label]['reads'], 0)
            self.assertTrue(source[label]['all_reads_configured'])
            self.assertEqual(source[label]['calls'][-1], ['reset'])
        for label in ('nested', 'nested-empty'):
            self.assertEqual(source[label]['calls_during_scan'], [])
            self.assertEqual(source[label]['reads'], 0)
            self.assertEqual(source[label]['outer_cleanup']['error'], 'builtins.AttributeError')
        self.assertEqual(source['empty']['calls'], [])
        self.assertEqual(source['empty']['result'], [])
        self.assertEqual(source['nested-empty']['result'], [])

    def test_complete_lib_provider_session_callbacks_match_reference(self):
        source = self.compare('--lib-configured-star-session')
        for label in ('tropical', 'lahiri', 'user', 'live-default', 'after-errors'):
            self.assertEqual(len(source[label]['result']), 1)
            self.assertTrue(source[label]['all_reads_configured'])
            self.assertGreater(source[label]['reads'], 0)
            self.assertEqual(source[label]['calls'][-2:], [['reset'], ['calc_mode', 'leb']])
        self.assertEqual(source['nested']['error'], 'builtins.RuntimeError')
        for label in ('nested', 'nested-empty'):
            self.assertEqual(source[label]['calls_during_scan'], [])
            self.assertEqual(source[label]['reads'], 0)
        self.assertEqual(source['empty']['calls'], [])
        self.assertEqual(source['empty']['result'], [])
        self.assertEqual(source['nested-empty']['result'], [])
        for label, kind in (('path-error', 'KeyError'), ('sidereal-error', 'LookupError'),
                            ('path-and-cleanup', 'RuntimeError'), ('body-and-cleanup', 'RuntimeError')):
            self.assertEqual(source[label]['error'], 'builtins.' + kind)
            self.assertTrue(source[label]['same_callback_error'])
        for label in ('path-error', 'path-and-cleanup', 'sidereal-error'):
            self.assertEqual(source[label]['reads'], 0)


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] in ('--snapshot', '--swiss-v1', '--star-session', '--lib-v1', '--lib-star-session', '--lib-configured-star-session'):
        root = Path(sys.argv[2]) if len(sys.argv) > 2 else None
        if root is not None:
            sys.path.insert(0, str(ROOT))
            from tools.rust_core.differential import verify_source
            verify_source(root, SOURCE_REPOSITORY)
            sys.path.insert(0, str(root))
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion
            if len(sys.argv) == 2:
                sys.path.insert(0, str(ROOT))
                from installed_differential import snapshot_package_root
                assert Path(kerykeion.__file__).resolve().is_relative_to(snapshot_package_root(ROOT))
            importlib.import_module('kerykeion.fixed_stars.factory')
        selected = {'--snapshot': snapshot, '--swiss-v1': swiss_v1_snapshot,
                    '--star-session': session_snapshot, '--lib-v1': lambda: lib_v1_snapshot(root),
                    '--lib-star-session': lib_session_snapshot,
                    '--lib-configured-star-session': lambda: lib_session_snapshot(provider_class=ConfiguredLibStarEphe)}
        print(json.dumps(selected[sys.argv[1]](), ensure_ascii=False))
    else:
        selected = "LibFixedStarsDifferential" if real_backend() == "libephemeris" else "FixedStarsDifferential"
        unittest.main(defaultTest=selected)
