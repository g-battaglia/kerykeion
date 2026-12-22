"""Public heliacal searches against 6.0.3 using fixed synthetic events."""

from __future__ import annotations

import contextlib
import importlib
import logging
import sys
import unittest
import warnings
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from test_differential_moon_phase_details import (
    EventEphe, compare_snapshot, normalized, print_snapshot, synthetic,
)


class HeliacalEphe(EventEphe):
    """Fixed relative events interleave by body and type without astronomy."""

    def heliacal_ut(self, jd, geopos, atmo, observer, body, event_type, flags):
        self.calculations += 1
        if self.fail:
            raise RuntimeError('synthetic heliacal unavailable')
        if self.missing:
            return (0.0,) * 3
        body_offset = {'Mercury': 1.0, 'Venus': 2.0, 'Mars': 3.0, 'Jupiter': 4.0, 'Saturn': 5.0}.get(body, 6.0)
        return (jd + body_offset + event_type / 10, 0.0, 0.0)


@contextlib.contextmanager
def heliacal_provider(provider):
    with synthetic(provider), patch.object(
            importlib.import_module('kerykeion.ephemeris_backend.backend').ephe,
            'heliacal_ut', provider.heliacal_ut):
        yield


def snapshot():
    from kerykeion.heliacal.factory import HeliacalFactory
    factory = HeliacalFactory()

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
        with contextlib.ExitStack() as cleanup, heliacal_provider(HeliacalEphe(**state)), warnings.catch_warnings(record=True) as caught:
            cleanup.callback(logger.removeHandler, handler)
            warnings.simplefilter('always')
            try:
                value = {'result': normalized(invoke())}
            except Exception as error:
                value = {'error': qualified_exception_class(type(error))}
            value['warnings'] = [[type(item.message).__name__, str(item.message)] for item in caught]
            value['logs'] = logs
        result[label] = value

    observe('constructor/explicit-path', lambda: HeliacalFactory('').next_heliacal_rising(
        2451544.5, 'Venus', (12.0, 41.0, 0.0)))
    for body in ['Venus', 'Sirius']:
        observe('rising/' + body, lambda body=body:
                factory.next_heliacal_rising(2451544.5, body, (12.0, 41.0, 0.0)))
    observe('rising/keywords', lambda: factory.next_heliacal_rising(
        2451544.5, 'Mercury', lat=41.0, lng=12.0, altitude=50.0))
    observe('rising/custom-observer', lambda: factory.next_heliacal_rising(
        2451544.5, 'Mercury', (12.0, 41.0, 0.0), (1000.0, 10.0, 30.0, 0.1), (40.0, 1.0, 0.0, 0.0, 0.0, 0.0)))
    observe('search/defaults', lambda: factory.search_events(2451544.5, (12.0, 41.0, 0.0)))
    observe('search/canonical-order', lambda: factory.search_events(
        2451544.5, count=8, planets=['venus', 'MERCURY', 'Venus', 'Mars'],
        event_types=[4, 1, 4, 2, 3], lat=41.0, lng=12.0))
    for label, options in [('empty-count', {'count': 0}), ('empty-planets', {'planets': []}),
                           ('empty-types', {'event_types': []})]:
        observe('search/' + label, lambda options=options:
                factory.search_events(2451544.5, (12.0, 41.0, 0.0), **options))
    for missing, fail in [(True, False), (False, True)]:
        observe('rising/state/' + repr((missing, fail)), lambda:
                factory.next_heliacal_rising(2451544.5, 'Venus', (12.0, 41.0, 0.0)), missing=missing, fail=fail)
        observe('search/state/' + repr((missing, fail)), lambda:
                factory.search_events(2451544.5, (12.0, 41.0, 0.0), count=2), missing=missing, fail=fail)
    for count in [-1, 201]:
        observe('invalid/count/' + str(count), lambda count=count:
                factory.search_events(2451544.5, (12.0, 41.0, 0.0), count=count))
    for options in [{}, {'geopos': (12.0, 41.0, 0.0), 'lat': 41.0, 'lng': 12.0},
                    {'lat': 91.0, 'lng': 12.0}, {'lat': 41.0},
                    {'geopos': (12.0, 41.0)}, {'geopos': (12.0, 41.0, 0.0), 'atmo': (1.0,)},
                    {'geopos': (12.0, 41.0, 0.0), 'observer': (1.0,)}]:
        observe('invalid/observer/' + repr(options), lambda options=options:
                factory.next_heliacal_rising(2451544.5, 'Venus', **options))
    for types in ['bad', [True], [999]]:
        observe('invalid/types/' + repr(types), lambda types=types:
                factory.search_events(2451544.5, (12.0, 41.0, 0.0), event_types=types))
    observe('invalid/planet', lambda: factory.search_events(2451544.5, (12.0, 41.0, 0.0), planets=['Moon']))
    # Public settings are captured at each call; the provider and calendar stay
    # the same synthetic operations on Source and candidate.
    def configured_search():
        module = importlib.import_module('kerykeion.heliacal.factory')
        backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
        original = backend.ephe.heliacal_ut
        calls = []
        def configured_event(*arguments):
            calls.append(normalized(arguments))
            return original(*arguments)
        with contextlib.ExitStack() as changes:
            for name, value in {
                'DEFAULT_ATMO': (1000.0, 11.0, 35.0, 0.3),
                'DEFAULT_OBSERVER': (42.0, 1.25, 0.0, 0.0, 0.0, 0.0),
                'PLANETS': ('Mars', 'Venus', 'Mars'),
                'INNER_PLANETS': {'Mars', 'Venus'},
                'EVENT_TYPE_LABELS': {1: 'morning', 2: 'evening', 3: 'manual'},
            }.items():
                changes.enter_context(patch.object(module, name, value))
            changes.enter_context(patch.object(backend.ephe, 'heliacal_ut', configured_event))
            values = factory.search_events(2451544.5, (12.0, 41.0, 0.0),
                count=7, event_types=[3, 1, 3, 2])
            return [values, calls]
    observe('settings/public-tables', configured_search)
    def configured_code():
        module = importlib.import_module('kerykeion.heliacal.factory')
        with patch.object(module, 'HELIACAL_RISING', 5), patch.object(
                module, 'EVENT_TYPE_LABELS', {5: 'manual_visibility'}):
            return factory.next_heliacal_rising(2451544.5, 'Venus', (12.0, 41.0, 0.0))
    observe('settings/public-event-code', configured_code)
    from fractions import Fraction
    from decimal import Decimal
    observe('numeric/real-coordinate', lambda: factory.next_heliacal_rising(
        2451544.5, 'Venus', (Fraction(12), Fraction(41), Fraction(1, 2))))
    for name, geopos in [('boolean', (True, 41.0, 0.0)),
                          ('decimal-nonreal', (Decimal('12'), 41.0, 0.0))]:
        observe('invalid/coordinate/' + name, lambda geopos=geopos:
            factory.next_heliacal_rising(2451544.5, 'Venus', geopos))
    observe('invalid/tuple/boolean', lambda: factory.next_heliacal_rising(
        2451544.5, 'Venus', (12.0, 41.0, 0.0), (1000.0, 10.0, 30.0, True)))
    def equal_heads():
        backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
        def event(jd, *_args):
            return (float(int(jd) + 1), 0.0, 0.0)
        with patch.object(backend.ephe, 'heliacal_ut', event):
            return factory.search_events(2451544.5, (12.0, 41.0, 0.0),
                count=8, planets=['Venus', 'Mercury'], event_types=[2, 1])
    observe('search/equal-head-order', equal_heads)
    def callback_identity(kind):
        backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
        marker = kind('owned heliacal callback')
        def event(*_args):
            raise marker
        with patch.object(backend.ephe, 'heliacal_ut', event):
            try:
                factory.next_heliacal_rising(2451544.5, 'Venus', (12.0, 41.0, 0.0))
            except BaseException as actual:
                return [qualified_exception_class(type(actual)), actual is marker]
        raise AssertionError('the callback failure was not delivered')
    for kind in (ValueError, RuntimeError, KeyboardInterrupt):
        observe('callback/identity/' + kind.__name__, lambda kind=kind: callback_identity(kind))
    def debug_skip():
        records = []
        class CaptureDebug(logging.Handler):
            def emit(self, record):
                records.append(record.getMessage())
        logger = logging.getLogger('kerykeion.heliacal.factory')
        level = logger.level
        handler = CaptureDebug()
        logger.addHandler(handler)
        logger.setLevel(logging.DEBUG)
        try:
            values = factory.search_events(2451544.5, (12.0, 41.0, 0.0),
                count=2, planets=['Venus'], event_types=[1])
            return [values, records]
        finally:
            logger.removeHandler(handler)
            logger.setLevel(level)
    observe('logging/debug-no-event', debug_skip, missing=True)
    # Public calculation scopes reset once on success/failure and retain the
    # explicit path. Configuration callbacks are synthetic on both sides.
    def lifecycle(mode, *, path="manual-heliacal-path", callback_error=None,
                  cleanup_error=False, close_only=False, path_error=False):
        backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
        calls = []
        callback = callback_error('synthetic heliacal operation') if callback_error else None
        cleanup = RuntimeError('synthetic heliacal cleanup')
        path_failure = TypeError('synthetic heliacal path')
        original = backend.ephe.heliacal_ut
        def set_path(value):
            calls.append(['path', value])
            if path_error:
                raise path_failure
        def reset():
            calls.append(['reset'])
            if cleanup_error:
                raise cleanup
        def close():
            calls.append(['close'])
            if cleanup_error:
                raise cleanup
        def event(*arguments):
            calls.append(['event'])
            if callback is not None:
                raise callback
            return original(*arguments)
        with contextlib.ExitStack() as changes:
            changes.enter_context(patch.object(backend.ephe, 'set_ephe_path', set_path))
            changes.enter_context(patch.object(backend.ephe, 'reset_session',
                None if close_only else reset, create=True))
            changes.enter_context(patch.object(backend.ephe, 'close', close))
            changes.enter_context(patch.object(backend.ephe, 'heliacal_ut', event))
            owned = HeliacalFactory(ephe_path=path)
            try:
                if mode == 'next':
                    value = owned.next_heliacal_rising(2451544.5, 'Venus', (12.0, 41.0, 0.0))
                else:
                    options = {'count': 0 if mode == 'zero' else -1 if mode == 'invalid' else 2,
                               'planets': [] if mode == 'empty-planets' else ['Venus'],
                               'event_types': [1]}
                    value = owned.search_events(2451544.5, (12.0, 41.0, 0.0), **options)
                outcome = {'value': normalized(value)}
            except BaseException as actual:
                outcome = {
                    'error': qualified_exception_class(type(actual)),
                    'is_callback': actual is callback,
                    'is_cleanup': actual is cleanup,
                    'is_path_error': actual is path_failure,
                }
            return [outcome, calls]
    for label, mode, options in (
        ('next-path', 'next', {}),
        ('next-empty-path', 'next', {'path': ''}),
        ('search-path', 'search', {}),
        ('next-benign-error', 'next', {'callback_error': ValueError}),
        ('search-benign-error', 'search', {'callback_error': ValueError}),
        ('next-original-error', 'next', {'callback_error': KeyboardInterrupt}),
        ('search-original-error', 'search', {'callback_error': RuntimeError}),
        ('next-close-fallback', 'next', {'close_only': True}),
        ('search-cleanup-error', 'search', {'cleanup_error': True}),
        ('next-error-and-cleanup', 'next', {'callback_error': ValueError, 'cleanup_error': True}),
        ('next-path-error', 'next', {'path_error': True}),
        ('search-zero', 'zero', {}),
        ('search-invalid-count', 'invalid', {}),
        ('search-empty-planets', 'empty-planets', {}),
    ):
        observe('session/' + label, lambda mode=mode, options=options: lifecycle(mode, **options))
    # Retain the public scripted merge contract through the documented ephe
    # seam, replacing the removed private _find_event test subject.
    def scripted_merge():
        backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
        start = 2451544.5
        rows = {
            ('Venus', 1): [start + 1, start + 6],
            ('Venus', 2): [start + 3, start + 7],
            ('Venus', 3): [start + 2, start + 8],
            ('Mars', 1): [start + 4, start + 9],
            ('Mars', 2): [start + 5, start + 10],
        }
        def event(jd, geopos, atmo, observer, body, kind, flags):
            values = rows.get((body, kind), [])
            if not values:
                raise ValueError('empty synthetic visibility window')
            return values.pop(0), 0.0, 0.0
        with patch.object(backend.ephe, 'heliacal_ut', event):
            return factory.search_events(start, (12.0, 41.0, 0.0), count=4,
                planets=['VENUS', 'Mars', 'venus'], event_types=[1, 2, 3])
    observe('search/scripted-public-merge', scripted_merge)
    return result


class HeliacalDifferential(unittest.TestCase):
    def test_public_group_matches_reference(self):
        compare_snapshot(self, Path(__file__))

    def test_public_provider_errors_distinguish_hard_failures_from_empty_search(self):
        from kerykeion.ephemeris_backend import backend
        from kerykeion.heliacal.factory import HeliacalFactory
        from kerykeion.schemas import KerykeionException

        factory = HeliacalFactory()
        start, geopos = 2451544.5, (12.0, 41.0, 0.0)

        def rising():
            return factory.next_heliacal_rising(start, 'Venus', geopos)

        def search():
            return factory.search_events(start, geopos, count=1, planets=['Venus'], event_types=[1])

        logger = 'kerykeion.heliacal.factory'
        errors = (backend.ConfigurationError('missing observer configuration', 'observer'),
                  backend.DataNotFoundError('missing ephemeris image'))
        for invoke in (rising, search):
            for error in errors:
                with self.subTest(invoke=invoke.__name__, error=type(error).__name__):
                    with (
                        patch.object(backend.ephe, 'heliacal_ut', side_effect=error) as raw,
                        self.assertNoLogs(logger, level='DEBUG'),
                        self.assertRaises(KerykeionException) as caught,
                    ):
                        invoke()
                    raw.assert_called_once()
                    self.assertIs(type(caught.exception), KerykeionException)

        empty = ValueError('empty visibility window')
        with patch.object(backend.ephe, 'heliacal_ut', side_effect=empty) as raw:
            with self.assertRaises(KerykeionException) as caught:
                rising()
            self.assertIs(type(caught.exception), KerykeionException)
            with self.assertLogs(logger, level='DEBUG') as logs:
                self.assertEqual(search(), [])
            self.assertEqual(raw.call_count, 2)
        self.assertEqual(len(logs.records), 1)
        self.assertEqual(logs.records[0].msg, 'Skipping %s %s: %s')
        self.assertEqual(logs.records[0].args, ('Venus', 'heliacal_rising', str(empty)))

        with heliacal_provider(HeliacalEphe()):
            self.assertEqual(len(search()), 1)


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] == '--snapshot':
        print_snapshot(snapshot)
    else:
        unittest.main()
