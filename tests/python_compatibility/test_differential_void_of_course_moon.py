"""Public void-of-course searches with the same linear synthetic ephemeris."""

from __future__ import annotations

import contextlib
import dataclasses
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


from test_differential_moon_phase_details import (
    compare_snapshot, print_snapshot,
    BASE, ROOT, EventEphe, normalized, synthetic,
)


class LinearEphe(EventEphe):
    """Moon moves twelve degrees per day; all other bodies are fixed."""

    def calc_ut(self, jd, body, flags=2):
        self.calculations += 1
        if self.fail:
            raise RuntimeError('synthetic position unavailable')
        longitude = (12.0 * (jd - BASE)) % 360 if body == self.MOON else body * 40.0
        if flags & self.FLG_SIDEREAL:
            longitude = (longitude - 24.0) % 360
        return (longitude, 0.0, 1.25, 12.0 if body == self.MOON else 0.0, 0.0, 0.0), flags


class StopVoid(BaseException):
    """A caller aborts without being normalized to a backend failure."""


class CallbackEphe(LinearEphe):
    def __init__(self, *, failure=None, **kwargs):
        super().__init__(**kwargs)
        self.failure = failure
        self.marker = None
        self.resets = 0
        self.position_calls = []

    def calc_ut(self, jd, body, flags=2):
        self.position_calls.append(['calc_ut', body, flags])
        classes = {'runtime': RuntimeError, 'value': ValueError, 'key': KeyError, 'base': StopVoid}
        if self.failure in classes:
            self.marker = classes[self.failure]('synthetic void refusal')
            raise self.marker
        return super().calc_ut(jd, body, flags)

    def reset_session(self):
        self.resets += 1
        if self.failure == 'cleanup':
            self.marker = KeyError('synthetic cleanup refusal')
            raise self.marker


def snapshot():
    from kerykeion.void_of_course_moon import factory, utils

    result = {}

    def observe(label, invoke, *, fail=False, failure=None, exact_calls=False):
        provider = CallbackEphe(fail=fail, failure=failure)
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

    for day in [1, 3, 31]:
        moment = datetime(2000, 1, day, 0, 0, tzinfo=timezone.utc)
        observe('moment/' + str(day), lambda moment=moment: utils.compute_void_of_course(moment, 258))
    for start, end in [(BASE, BASE + 5.0), (BASE + 29.5, BASE + 31.0),
                       (BASE, BASE), (BASE + 1, BASE)]:
        observe('windows/' + repr((start, end)), lambda start=start, end=end:
                utils.compute_void_windows(start, end, 258))
    for zodiac, mode in [('Tropical', None), ('Sidereal', 'LAHIRI')]:
        observe('factory/moment/' + zodiac, lambda zodiac=zodiac, mode=mode:
                factory.VoidOfCourseMoonFactory.from_datetime(2000, 1, 3, 12, tz_str='UTC',
                                                             zodiac_type=zodiac, sidereal_mode=mode))
        observe('factory/range/' + zodiac, lambda zodiac=zodiac, mode=mode:
                factory.VoidOfCourseMoonFactory.from_iso_range('2000-01-01', '2000-01-05',
                                                              zodiac_type=zodiac, sidereal_mode=mode))
    for start, end in [('2000-01-03T12:00:00+02:00', '2000-01-05T00:00:00Z'),
                       ('2000-01-05', '2000-01-01'), ('bad-date', '2000-01-05')]:
        observe('factory/range/' + repr((start, end)), lambda start=start, end=end:
                factory.VoidOfCourseMoonFactory.from_iso_range(start, end))
    for zodiac, mode in [('Wrong', None), ('Sidereal', None), ('Sidereal', 'USER'),
                         ('Sidereal', 'NOT_A_MODE')]:
        observe('invalid/zodiac/' + repr((zodiac, mode)), lambda zodiac=zodiac, mode=mode:
                factory.VoidOfCourseMoonFactory.from_datetime(2000, 1, 3, 0, tz_str='UTC',
                                                             zodiac_type=zodiac, sidereal_mode=mode))
    for tz in ['bad/zone', 'Europe/Rome']:
        observe('timezone/' + tz, lambda tz=tz:
                factory.VoidOfCourseMoonFactory.from_datetime(2000, 1, 3, 0, tz_str=tz))
    observe('provider/failure', lambda: utils.compute_void_of_course(
        datetime(2000, 1, 3, tzinfo=timezone.utc), 258), fail=True)
    # Additive controls preserve every original input and full comparison.
    for failure in ['none', 'runtime', 'value', 'key', 'base', 'cleanup']:
        observe('callback/raw/' + failure, lambda: utils.compute_void_of_course(
            datetime(2000, 1, 3, tzinfo=timezone.utc), 258), failure=failure)
        observe('callback/moment/' + failure, lambda: factory.VoidOfCourseMoonFactory.from_datetime(
            2000, 1, 3, 0, tz_str='UTC'), failure=failure)
        observe('callback/range/' + failure, lambda: factory.VoidOfCourseMoonFactory.from_iso_range(
            '2000-01-01', '2000-01-05'), failure=failure)
    for offset in [timedelta(hours=2), timedelta(hours=-3, minutes=-30)]:
        observe('moment/fixed-offset/' + str(offset), lambda offset=offset: utils.compute_void_of_course(
            datetime(2000, 1, 3, tzinfo=timezone(offset)), 258))
    def changed_bodies():
        with patch.object(utils, 'VOC_BODIES', ('Saturn', 'Sun', 'Saturn')):
            return factory.VoidOfCourseMoonFactory.from_iso_range('2000-01-01', '2000-01-05')
    observe('settings/body-order', changed_bodies)
    def changed_aspects():
        with patch.object(utils, 'PTOLEMAIC_ASPECTS', (('opposition', 180.0), ('conjunction', 0.0))):
            return utils.compute_void_of_course(datetime(2000, 1, 3, tzinfo=timezone.utc), 258)
    observe('settings/aspect-subset', changed_aspects)
    def changed_degree():
        with patch.object(utils, 'PTOLEMAIC_ASPECTS', (('conjunction', 45.0),)):
            return factory.VoidOfCourseMoonFactory.from_iso_range('2000-01-01', '2000-01-05')
    observe('settings/model-degree-validator', changed_degree)
    for year, month, day, hour, tz in [(2000, 2, 30, 0, 'UTC'), (2000, 2, 30, 0, 'bad/zone'),
                                       (2026, 3, 29, 2, 'Europe/Rome'), (2026, 10, 25, 2, 'Europe/Rome')]:
        observe('civil/' + repr((year, month, day, hour, tz)), lambda year=year,month=month,day=day,hour=hour,tz=tz:
                factory.VoidOfCourseMoonFactory.from_datetime(year, month, day, hour, 30, tz_str=tz))
    for zodiac, mode in [('Tropical', None), ('Sidereal', 'LAHIRI')]:
        observe('seam/exact-call-order/' + zodiac, lambda zodiac=zodiac, mode=mode:
                factory.VoidOfCourseMoonFactory.from_iso_range('2000-01-01', '2000-01-05',
                                                               zodiac_type=zodiac, sidereal_mode=mode),
                exact_calls=True)
    return result


class VoidOfCourseDifferential(unittest.TestCase):
    def test_public_group_matches_reference(self):
        compare_snapshot(self, Path(__file__))


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] == '--snapshot':
        print_snapshot(snapshot)
    else:
        unittest.main()
