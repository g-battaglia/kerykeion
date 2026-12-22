"""Public Lunations parity with an identical deterministic ephemeris seam.

Source and candidate import their own package in separate children. The supplied
positions are application fixtures, not astronomical reference vectors.
"""

from __future__ import annotations

import contextlib
import importlib
import logging
import sys
import unittest
import warnings
from datetime import datetime, timedelta, timezone
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class

ROOT = Path(__file__).resolve().parents[2]
BASE = 2451544.5
EPOCH = datetime(2000, 1, 1, tzinfo=timezone.utc)


from test_differential_moon_phase_details import compare_snapshot, print_snapshot


class StopSearch(BaseException):
    """A documented callback may abort without becoming a search error."""


class LinearEphe:
    """Monotonic Sun/Moon positions and a Gregorian calendar, without astronomy."""

    def __init__(self, actual, *, failure=None, blank=False):
        self.sun, self.moon = actual.SUN, actual.MOON
        self.base, self.speed, self.sidereal = actual.FLG_SWIEPH, actual.FLG_SPEED, actual.FLG_SIDEREAL
        self.failure, self.blank = failure, blank
        self.flags = []
        self.bodies = []
        self.paths = []
        self.resets = 0
        self.marker = None

    def set_ephe_path(self, value):
        self.paths.append(str(value) if value is not None else None)
        if self.failure == 'setup':
            self.marker = ValueError('synthetic path refusal')
            raise self.marker

    def reset_session(self):
        self.resets += 1
        if self.failure == 'cleanup':
            self.marker = KeyError('synthetic cleanup refusal')
            raise self.marker

    def calc_ut(self, jd, body, flags=2):
        self.flags.append(flags)
        self.bodies.append(body)
        classes = {'runtime': RuntimeError, 'attribute': AttributeError, 'type': TypeError,
                   'index': IndexError, 'value': ValueError, 'key': KeyError, 'base': StopSearch}
        failure = classes.get(self.failure)
        if failure is not None:
            self.marker = failure('synthetic position refusal')
            raise self.marker
        if flags & self.speed and self.failure == 'readback':
            self.marker = ValueError('synthetic chart refusal')
            raise self.marker
        if self.failure == 'tuple':
            return ()
        if self.failure == 'coordinates':
            return ((), flags)
        days = jd - BASE
        sun = (10.0 + days) % 360.0
        longitude = (sun + days * 12.0) % 360.0 if body == self.moon and not self.blank else sun
        if flags & self.sidereal:
            longitude = (longitude - 24.0) % 360.0
        return (longitude, 0.0, 1.0, 13.0 if body == self.moon else 1.0, 0.0, 0.0), flags

    def revjul(self, jd, calendar=1):
        if self.failure == 'calendar':
            self.marker = KeyError('synthetic calendar refusal')
            raise self.marker
        moment = EPOCH + timedelta(days=jd - BASE)
        hour = moment.hour + moment.minute / 60 + moment.second / 3600 + moment.microsecond / 3_600_000_000
        return moment.year, moment.month, moment.day, hour


def normalized(value):
    if hasattr(type(value), 'model_fields'):
        return {'model': type(value).__module__ + '.' + type(value).__qualname__,
                'fields': {name: normalized(getattr(value, name)) for name in type(value).model_fields},
                'fields_set': sorted(value.model_fields_set)}
    if isinstance(value, (list, tuple)):
        return [normalized(item) for item in value]
    if isinstance(value, dict):
        return {name: normalized(item) for name, item in value.items()}
    return value


def snapshot():
    from kerykeion import LunationFinderFactory as Factory
    backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
    result = {}

    def observe(label, invoke, *, failure=None, blank=False, changed_flags=False, exact_calls=False):
        logs = []

        class Capture(logging.Handler):
            def emit(self, record):
                logs.append([record.name, record.levelname, record.getMessage(), bool(record.exc_info)])

        handler = Capture()
        logger = logging.getLogger('kerykeion')
        with contextlib.ExitStack() as stack, warnings.catch_warnings(record=True) as caught:
            if changed_flags:
                stack.enter_context(patch.object(backend.ephe, 'FLG_SPEED', 512))
            provider = LinearEphe(backend.ephe, failure=failure, blank=blank)
            for name in ('calc_ut', 'revjul', 'set_ephe_path', 'reset_session'):
                stack.enter_context(patch.object(backend.ephe, name, getattr(provider, name), create=name == 'reset_session'))
            previous_level = logger.level
            logger.setLevel(logging.DEBUG)
            logger.addHandler(handler)
            stack.callback(logger.setLevel, previous_level)
            stack.callback(logger.removeHandler, handler)
            warnings.simplefilter('always')
            try:
                value = {'result': normalized(invoke())}
            except BaseException as error:
                value = {'error': qualified_exception_class(type(error)),
                         'original': error is provider.marker}
            value['warnings'] = [[type(item.message).__name__, str(item.message)] for item in caught]
            value['logs'] = logs
            value['cleanup_count'] = provider.resets
            value['flags'] = sorted(set(provider.flags))
            value['sun_then_moon'] = all(provider.bodies[index:index + 2] == [provider.sun, provider.moon]
                                         for index in range(0, len(provider.bodies) - 1, 2))
            # The setup path and each phase helper's explicit path application
            # are observed without storing any supplied position values.
            value['path_count'] = len(provider.paths)
            value['has_position_calls'] = bool(provider.bodies)
            if exact_calls:
                value['position_calls'] = [['calc_ut', body, flags] for body, flags in zip(provider.bodies, provider.flags)]
        result[label] = value

    for phases in (None, ['full'], ['full', 'full', 'new'], [], ['last_quarter', 'first_quarter']):
        observe('phases/' + repr(phases), lambda phases=phases:
                Factory.from_julian_day(BASE + 0.125, BASE + 65, phases))
    for start, end in [(BASE + 1, BASE + 1), (BASE + 2, BASE + 1)]:
        observe('empty/' + repr((start, end)), lambda start=start, end=end:
                Factory.from_julian_day(start, end))
    for start, end in [('2000-01-01', '2000-02-01'),
                       ('2000-01-01T02:00:00+02:00', '2000-02-01T01:00:00+01:00'),
                       ('20000101', '20000201'), ('2000-W01-1', '2000-W03-1'),
                       ('2000-01-01T00:00:00.123456', '2000-01-20T03:04:05.765432'),
                       ('not-a-date', '2000-02-01'), ('2000-02-30', '2000-03-01')]:
        observe('ISO/' + repr((start, end)), lambda start=start, end=end:
                Factory.from_iso_range(start, end))
    for zodiac, mode in [('Sidereal', 'LAHIRI'), ('Tropical', 'LAHIRI'), ('invalid', None),
                          ('Sidereal', None), ('Sidereal', 'USER'), ('Sidereal', 'UNKNOWN')]:
        observe('zodiac/' + repr((zodiac, mode)), lambda zodiac=zodiac, mode=mode:
                Factory.from_julian_day(BASE + 0.125, BASE + 32, zodiac_type=zodiac, sidereal_mode=mode))
    for phases in [['zeta', 'alpha', 'zeta'], ['new', 'unknown']]:
        observe('invalid/phases/' + repr(phases), lambda phases=phases:
                Factory.from_julian_day(BASE, BASE + 1, phases, 'invalid'))
    observe('invalid/large-range', lambda: Factory.from_julian_day(BASE, BASE + 3_000_001))
    observe('empty/no-range-guard', lambda: Factory.from_julian_day(BASE, BASE + 3_000_001, []))
    observe('empty/zodiac-still-validated', lambda: Factory.from_julian_day(BASE, BASE, [], 'invalid'))
    observe('public/flags', lambda: Factory.from_julian_day(BASE + 0.125, BASE + 32, ['full']), changed_flags=True)
    observe('solver/no-crossing', lambda: Factory.from_julian_day(BASE + 0.125, BASE + 32), blank=True)
    for failure in ['runtime', 'attribute', 'type', 'index', 'value', 'key', 'base',
                    'readback', 'calendar', 'setup', 'cleanup', 'tuple', 'coordinates']:
        observe('failure/' + failure, lambda: Factory.from_julian_day(BASE + 0.125, BASE + 32, ['full']),
                failure=failure)
    # The public replacement seam retains complete method/flag/body ordering.
    for zodiac, mode in [('Tropical', None), ('Sidereal', 'LAHIRI')]:
        observe('seam/exact-call-order/' + zodiac, lambda zodiac=zodiac, mode=mode:
                Factory.from_julian_day(BASE + 0.125, BASE + 32, ['new'],
                                       zodiac_type=zodiac, sidereal_mode=mode), exact_calls=True)
    return result


class LunationsDifferential(unittest.TestCase):
    def test_public_group_matches_reference(self):
        compare_snapshot(self, Path(__file__))


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] == '--snapshot':
        print_snapshot(snapshot)
    else:
        unittest.main()
