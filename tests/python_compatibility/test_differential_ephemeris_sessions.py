"""Public session and tracing rules against the pinned Source, without astronomy."""
from __future__ import annotations

import contextlib
import importlib
import io
import json
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import real_backend, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

ROOT = Path(__file__).resolve().parents[2]



class StopSession(BaseException):
    """A caller extension can cancel without an ordinary Exception wrapper."""


class SessionProvider:
    FLG_SWIEPH, FLG_SPEED = 2, 256
    FLG_TRUEPOS, FLG_HELCTR, FLG_BARYCTR, FLG_TOPOCTR = 16, 8, 16384, 32768
    FLG_SIDEREAL, SIDM_USER, SIDM_LAHIRI, SIDM_FAGAN_BRADLEY = 65536, 255, 1, 0

    def __init__(self, mode='ordinary'):
        self.mode = mode
        self.calls = []
        self.failure = None
        self.path = '/external/provider'
        if mode == 'close':
            self.reset_session = None

    def set_ephe_path(self, path):
        self.calls.append(['path', path])
        if self.mode in ['path-error', 'path-and-cleanup']:
            self.failure = KeyError('caller path refusal')
            raise self.failure
        self.path = path

    def get_library_path(self):
        # Python 6.1.1 reads the selected directory after a successful setter.
        # Without this operation, setup aborts before the frame callbacks.
        return self.path

    def set_topo(self, longitude, latitude, altitude):
        self.calls.append(['topo', longitude, latitude, altitude])
        if self.mode == 'topo-error':
            self.failure = StopSession('caller observer cancellation')
            raise self.failure

    def set_sid_mode(self, *values):
        self.calls.append(['sidereal', *values])
        if self.mode == 'sidereal-error':
            self.failure = LookupError('caller frame refusal')
            raise self.failure

    def reset_session(self):
        self.calls.append(['reset'])
        if self.mode in ['cleanup', 'path-and-cleanup']:
            self.failure = RuntimeError('caller cleanup refusal')
            raise self.failure

    def close(self):
        self.calls.append(['close'])



class PinnedSessionProvider(SessionProvider):
    """Let the session body and its errors survive mode reapplication."""

    def set_calc_mode(self, mode):
        self.calls.append(['mode', mode])


class TraceVariable:
    def __init__(self, provider):
        self.provider = provider

    def reset(self, token):
        self.provider.calls.append(['trace-reset', token is self.provider.token])
        if self.provider.mode == 'trace-reset-error':
            raise RuntimeError('trace cleanup refusal')
        if self.provider.mode == 'trace-reset-base':
            raise StopSession('trace cleanup cancellation')


class TraceToken:
    def __init__(self, provider):
        self.var = TraceVariable(provider)


class TraceProvider(SessionProvider):
    def start_tracing(self):
        self.calls.append(['trace-start'])
        if self.mode == 'trace-absent':
            raise AttributeError('trace unsupported')
        if self.mode == 'trace-start-error':
            raise LookupError('trace acquisition refusal')
        self.token = TraceToken(self)
        return self.token

    def reset_tracing(self, token):
        # The candidate uses the documented provider callback; Source's internal
        # ContextVar token invokes this same observable reset through its var.
        return TraceVariable(self).reset(token)


def snapshot(provider_type=SessionProvider):
    backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
    settings = importlib.import_module('kerykeion.settings.config_constants')
    factory = importlib.import_module('kerykeion.astrological_subject.factory')
    results = {}

    def observe(label, options=None, *, mode='ordinary', body=False, nested=False, default='FAGAN_BRADLEY'):
        provider = provider_type(mode)
        with patch.object(backend, 'ephe', provider), patch.object(backend, 'EPHE_DATA_PATH', '/synthetic/default'), patch.object(settings, 'DEFAULT_SIDEREAL_MODE', default):
            try:
                with backend.ephemeris_session(**(options or {})) as flags:
                    value = {'flags': flags, 'type': type(flags).__name__}
                    if nested:
                        try:
                            with backend.ephemeris_session():
                                raise AssertionError('nested session unexpectedly admitted')
                        except RuntimeError as error:
                            value['nested'] = qualified_exception_class(type(error))
                    if body:
                        raise ValueError('application body refusal')
            except BaseException as error:
                value = {'error': qualified_exception_class(type(error))}
                value['same_callback_error'] = error is provider.failure
                value['missing'] = getattr(error, 'name', None)
                value['context'] = qualified_exception_class(type(error.__context__))
        value['calls'] = provider.calls
        results[label] = value

    observe('default')
    perspectives = ['Apparent Geocentric', 'True Geocentric', 'Heliocentric', 'Barycentric',
                    'Topocentric', 'Selenocentric', 'Mercurycentric', 'Venuscentric',
                    'Marscentric', 'Jupitercentric', 'Saturncentric']
    for perspective in perspectives:
        for zodiac in ['Tropical', 'Sidereal']:
            options = {'perspective_type': perspective, 'zodiac_type': zodiac,
                       'sidereal_mode': 'LAHIRI'}
            if perspective == 'Topocentric':
                options['topo'] = (12.5, 41.9, 10.0)
            observe('frame/' + perspective + '/' + zodiac, options)
    observe('path/empty', {'ephe_path': ''})
    observe('path/explicit', {'ephe_path': '/synthetic/override'})
    observe('sidereal/default', {'zodiac_type': 'Sidereal'})
    observe('sidereal/explicit', {'zodiac_type': 'Sidereal', 'sidereal_mode': 'LAHIRI'})
    observe('sidereal/live-default', {'zodiac_type': 'Sidereal'}, default='LAHIRI')
    observe('sidereal/user', {'zodiac_type': 'Sidereal', 'sidereal_mode': 'USER',
                            'custom_ayanamsa_t0': 2451545.0, 'custom_ayanamsa_ayan_t0': 24.0})
    for label, options in [
        ('zodiac', {'zodiac_type': 'unknown'}),
        ('perspective', {'perspective_type': 'unknown'}),
        ('observer-missing', {'perspective_type': 'Topocentric'}),
        ('observer-length', {'perspective_type': 'Topocentric', 'topo': (0.0, 1.0)}),
        ('observer-longitude', {'perspective_type': 'Topocentric', 'topo': (181.0, 1.0, 0.0)}),
        ('observer-latitude', {'perspective_type': 'Topocentric', 'topo': (0.0, 91.0, 0.0)}),
        ('user-missing', {'sidereal_mode': 'USER'}),
        ('sidereal-name', {'zodiac_type': 'Sidereal', 'sidereal_mode': 'UNKNOWN'}),
        ('sidereal-name-topocentric', {'zodiac_type': 'Sidereal', 'sidereal_mode': 'UNKNOWN',
                                      'perspective_type': 'Topocentric', 'topo': (12.0, 45.0, 0.0)}),
    ]:
        observe('invalid/' + label, options)
    for mode in ['close', 'path-error', 'cleanup', 'path-and-cleanup']:
        observe('callback/' + mode, mode=mode)
    observe('callback/topo-error', {'perspective_type': 'Topocentric', 'topo': (0., 1., 0.)}, mode='topo-error')
    observe('callback/sidereal-error', {'zodiac_type': 'Sidereal', 'sidereal_mode': 'LAHIRI'}, mode='sidereal-error')
    observe('body/error', body=True)
    observe('body/cleanup-error', mode='cleanup', body=True)
    observe('nested', nested=True)
    observe('after-errors')
    for mode in ['ordinary', 'close', 'cleanup']:
        provider = provider_type(mode)
        with patch.object(backend, 'ephe', provider):
            try:
                backend.reset_ephemeris_session()
                value = {'value': None}
            except BaseException as error:
                value = {'error': qualified_exception_class(type(error))}
        results['reset/' + mode] = dict(value, calls=provider.calls)

    for enabled in [False, True]:
        for mode in ['ordinary', 'trace-absent', 'trace-start-error', 'trace-reset-error', 'trace-reset-base']:
            for body in [False, True]:
                provider = TraceProvider(mode)
                with contextlib.ExitStack() as stack:
                    stack.enter_context(patch.object(backend, 'ephe', provider))
                    stack.enter_context(patch.object(factory, 'ephe', provider, create=True))
                    stack.enter_context(patch.object(factory, 'BACKEND_NAME', 'libephemeris' if enabled else 'swisseph'))
                    try:
                        with factory.ephemeris_trace() as token:
                            value = {'token': token is getattr(provider, 'token', None), 'none': token is None}
                            if body:
                                raise ValueError('application trace body refusal')
                    except BaseException as error:
                        value = {'error': qualified_exception_class(type(error))}
                results['trace/' + repr((enabled, mode, body))] = dict(value, calls=provider.calls)
    return results


class EphemerisSessionsDifferential(unittest.TestCase):
    def test_public_session_and_trace_group_matches_reference(self):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        source_python = SOURCE_PYTHON
        outputs = run_children({
            'source': [str(source_python), '-B', str(Path(__file__).resolve()), '--snapshot', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--snapshot'],
        }, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
        expected, actual = [json.loads(outputs[name]) for name in ['source', 'candidate']]
        self.assertEqual(set(expected), set(actual))
        for label in expected:
            with self.subTest(case=label):
                if label == 'sidereal/live-default':
                    self.assertEqual(expected[label], expected['sidereal/explicit'])
                    self.assertNotEqual(expected[label], expected['sidereal/default'])
                    self.assertEqual(actual[label], actual['sidereal/default'])
                else:
                    self.assertEqual(expected[label], actual[label])


class LibEphemerisSessionsDifferential(unittest.TestCase):
    def test_public_session_and_trace_outcomes_match_source_lib(self):
        """A missing mode setter must fail after reset, not during path setup."""
        actual = self.compare_provider('--snapshot')
        self.assertEqual(actual['default']['missing'], 'set_calc_mode')
        self.assertEqual(actual['callback/sidereal-error']['context'], 'builtins.LookupError')

    def test_complete_provider_applies_frames_and_preserves_external_paths(self):
        """Compare the same scenarios without a cleanup failure hiding the body."""
        actual = self.compare_provider('--snapshot-with-mode')
        self.assertEqual(actual['default']['flags'], 258)
        self.assertEqual(actual['nested']['nested'], 'builtins.RuntimeError')
        self.assertTrue(actual['callback/sidereal-error']['same_callback_error'])
        self.assertEqual(actual['body/cleanup-error']['context'], 'builtins.ValueError')
        pinned_mode = os.environ.get('KERYKEION_LEB_MODE', 'leb').strip().lower()
        self.assertEqual(actual['path/empty']['calls'], [['reset'], ['mode', pinned_mode]])

    def compare_provider(self, scenario):
        """Run the selected provider in two fresh LibEphemeris processes."""
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        outputs = run_children({
            'source': [str(SOURCE_PYTHON), '-B', str(Path(__file__).resolve()), scenario, str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), scenario],
        }, dict(os.environ, KERYKEION_BACKEND='libephemeris',
                KERYKEION_TEST_BACKEND='libephemeris'), parallel=False)
        expected, actual = [json.loads(outputs[name]) for name in ['source', 'candidate']]
        self.assertEqual(set(expected), set(actual))
        for label in expected:
            with self.subTest(case=label):
                if label == 'sidereal/live-default':
                    self.assertEqual(expected[label], expected['sidereal/explicit'])
                    self.assertNotEqual(expected[label], expected['sidereal/default'])
                    self.assertEqual(actual[label], actual['sidereal/default'])
                else:
                    self.assertEqual(expected[label], actual[label])
        return actual


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] in ('--snapshot', '--snapshot-with-mode'):
        if len(sys.argv) > 2:
            sys.path.insert(0, str(ROOT))
            from tools.rust_core.differential import verify_source
            package = Path(sys.argv[2])
            verify_source(package, SOURCE_REPOSITORY)
            sys.path.insert(0, str(package))
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion
            if len(sys.argv) == 2:
                sys.path.insert(0, str(ROOT))
                from installed_differential import snapshot_package_root
                expected_package = snapshot_package_root(ROOT).resolve()
                assert Path(kerykeion.__file__).resolve().is_relative_to(expected_package)
        provider_type = PinnedSessionProvider if sys.argv[1] == '--snapshot-with-mode' else SessionProvider
        print(json.dumps(snapshot(provider_type), ensure_ascii=False))
    else:
        unittest.main()
