"""Public mundane-aspect searches with the same synthetic ephemeris."""

from __future__ import annotations

import contextlib
import dataclasses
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
from compatibility_paths import real_backend, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT


from test_differential_moon_phase_details import (
    BASE, ROOT, EventEphe, normalized, synthetic,
)


class AspectEphe(EventEphe):
    """Linear Moon or a local reversal; other bodies keep fixed longitudes."""

    def __init__(self, *, fail=False, reverse=False):
        super().__init__(fail=fail)
        self.reverse = reverse

    def calc_ut(self, jd, body, flags=2):
        self.calculations += 1
        if self.fail:
            raise RuntimeError('synthetic position unavailable')
        t = jd - BASE
        longitude = ((t - 2) ** 2 if self.reverse else 12.0 * t) % 360 if body == self.MOON else body * 40.0
        speed = (2 * (t - 2) if self.reverse else 12.0) if body == self.MOON else 0.0
        if flags & self.FLG_SIDEREAL:
            longitude = (longitude - 24.0) % 360
        return (longitude, 0.0, 1.25, speed, 0.0, 0.0), flags


class StopMundane(BaseException):
    """A caller can abort a search without an Exception wrapper."""


class FailureEphe(AspectEphe):
    def __init__(self, *, failure=None, **kwargs):
        super().__init__(**kwargs)
        self.failure = failure
        self.marker = None
        self.resets = 0
        self.position_calls = []

    def calc_ut(self, jd, body, flags=2):
        self.position_calls.append(['calc_ut', body, flags])
        classes = {'runtime': RuntimeError, 'value': ValueError, 'key': KeyError,
                   'index': IndexError, 'base': StopMundane}
        if self.failure in classes:
            self.marker = classes[self.failure]('synthetic mundane refusal')
            raise self.marker
        if self.failure == 'tuple':
            return ()
        if self.failure == 'coordinates':
            return ((), flags)
        return super().calc_ut(jd, body, flags)

    def revjul(self, jd, calendar=1):
        if self.failure == 'calendar':
            self.marker = KeyError('synthetic calendar refusal')
            raise self.marker
        return super().revjul(jd, calendar)

    def reset_session(self):
        self.resets += 1
        if self.failure == 'cleanup':
            self.marker = KeyError('synthetic cleanup refusal')
            raise self.marker


def snapshot():
    from kerykeion.mundane_aspects import factory, utils

    result = {}

    def observe(label, invoke, *, fail=False, reverse=False, failure=None, exact_calls=False):
        provider = FailureEphe(fail=fail, reverse=reverse, failure=failure)
        logs = []

        class Capture(logging.Handler):
            def emit(self, record):
                if record.levelno >= logging.WARNING:
                    logs.append([record.levelname, record.getMessage()])

        handler = Capture()
        logger = logging.getLogger('kerykeion')
        logger.addHandler(handler)
        with contextlib.ExitStack() as cleanup, synthetic(provider), warnings.catch_warnings(record=True) as caught:
            cleanup.callback(logger.removeHandler, handler)
            if failure is not None:
                backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
                cleanup.enter_context(patch.object(backend.ephe, 'reset_session', provider.reset_session, create=True))
            warnings.simplefilter('always')
            try:
                value = invoke()
                if dataclasses.is_dataclass(value):
                    value = {'record': type(value).__module__ + '.' + type(value).__qualname__,
                             'fields': dataclasses.asdict(value)}
                elif isinstance(value, list):
                    value = [dataclasses.asdict(item) if dataclasses.is_dataclass(item) else item for item in value]
                value = {'result': normalized(value)}
            except BaseException as error:
                value = {'error': qualified_exception_class(type(error))}
                if failure is not None:
                    value['original'] = error is provider.marker
            value['warnings'] = [[type(item.message).__name__, str(item.message)] for item in caught]
            value['logs'] = logs
            if exact_calls:
                value['position_calls'] = provider.position_calls
            if failure is not None:
                value['cleanup_count'] = provider.resets
        result[label] = value

    for start, end in [(BASE, BASE + 20), (BASE + 29, BASE + 31), (BASE, BASE), (BASE + 1, BASE)]:
        observe('scan/' + repr((start, end)), lambda start=start, end=end:
                utils.scan_mundane_aspects(start, end, [('Moon', 1), ('Sun', 0), ('Mercury', 2)],
                                          [('conjunction', 0.0), ('square', 90.0), ('opposition', 180.0)], 258))
    observe('scan/reversal', lambda: utils.scan_mundane_aspects(
        BASE + 1.8, BASE + 2.2, [('Moon', 1), ('Sun', 0)], [('conjunction', 0.0)], 258), reverse=True)
    for name, args in [('from_julian_day', (BASE, BASE + 20)),
                       ('from_iso_range', ('2000-01-01', '2000-01-20'))]:
        for zodiac, mode in [('Tropical', None), ('Sidereal', 'LAHIRI')]:
            observe(name + '/' + zodiac, lambda name=name, args=args, zodiac=zodiac, mode=mode:
                    getattr(factory.MundaneAspectFactory, name)(*args, points=['Mercury', 'Moon', 'Sun', 'Moon'],
                        aspects=['conjunction', 'square', 'opposition'], zodiac_type=zodiac, sidereal_mode=mode))
    for points, aspects in [([], None), (['Moon', 'Sun'], []), (['Sun'], None)]:
        observe('empty/' + repr((points, aspects)), lambda points=points, aspects=aspects:
                factory.MundaneAspectFactory.from_julian_day(BASE, BASE + 5, points, aspects))
    observe('default-set', lambda: factory.MundaneAspectFactory.from_julian_day(BASE, BASE + 1))
    observe('provider/failure', lambda: factory.MundaneAspectFactory.from_julian_day(
        BASE, BASE + 5, ['Moon', 'Sun']), fail=True)
    observe('invalid/iso', lambda: factory.MundaneAspectFactory.from_iso_range('bad-date', '2000-01-05'))
    observe('invalid/point', lambda: factory.MundaneAspectFactory.from_julian_day(BASE, BASE + 5, ['Unknown']))
    observe('invalid/aspect', lambda: factory.MundaneAspectFactory.from_julian_day(BASE, BASE + 5, ['Moon', 'Sun'], ['Unknown']))
    for zodiac, mode in [('Bad', None), ('Sidereal', None), ('Sidereal', 'USER'), ('Sidereal', 'BAD')]:
        observe('invalid/zodiac/' + repr((zodiac, mode)), lambda zodiac=zodiac, mode=mode:
                factory.MundaneAspectFactory.from_julian_day(BASE, BASE + 5, ['Moon', 'Sun'],
                                                            zodiac_type=zodiac, sidereal_mode=mode))
    for start, end in [(float('nan'), BASE), (BASE, float('nan')),
                       (float('inf'), BASE), (BASE, float('-inf'))]:
        observe('invalid/bounds/' + repr((start, end)), lambda start=start, end=end:
                factory.MundaneAspectFactory.from_julian_day(start, end))
    # Additive controls; all original cases and their predicates remain intact.
    for failure in ['none', 'runtime', 'value', 'key', 'index', 'base', 'tuple', 'coordinates', 'calendar', 'cleanup']:
        observe('callback/factory/' + failure, lambda: factory.MundaneAspectFactory.from_julian_day(
            BASE, BASE + 5, ['Moon', 'Sun']), failure=failure)
        observe('callback/utility/' + failure, lambda: utils.scan_mundane_aspects(
            BASE, BASE + 5, [('Moon', 1), ('Sun', 0)], [('conjunction', 0.0)], 258), failure=failure)
    observe('scan/arbitrary-names-and-ids', lambda: utils.scan_mundane_aspects(
        BASE, BASE + 5, [('first', 1), ('second', 0)], [('owned', 0.0), ('owned-negative', -90.0)], 258))
    observe('scan/duplicate-name-last-array', lambda: utils.scan_mundane_aspects(
        BASE, BASE + 5, [('same', 1), ('same', 0), ('other', 2)], [('owned', 0.0)], 258))
    # The same replacement provider exposes the original method/flag/body order.
    for zodiac, mode in [('Tropical', None), ('Sidereal', 'LAHIRI')]:
        observe('seam/exact-call-order/' + zodiac, lambda zodiac=zodiac, mode=mode:
                factory.MundaneAspectFactory.from_julian_day(BASE + 0.125, BASE + 10,
                    ['Moon', 'Sun'], ['square'], zodiac_type=zodiac, sidereal_mode=mode),
                exact_calls=True)
    return result


class MundaneAspectDifferential(unittest.TestCase):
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
            importlib.import_module('kerykeion.mundane_aspects.factory')
        print(json.dumps(snapshot(), ensure_ascii=False))
    else:
        unittest.main()
