"""Public solar events against 6.0.3 using the lunar group's synthetic ephe."""

from __future__ import annotations

import contextlib
import dataclasses
import importlib
import logging
import sys
import unittest
import warnings
from unittest.mock import patch
from pathlib import Path
from zoneinfo import ZoneInfo

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from test_differential_moon_phase_details import (
    BASE, EventEphe, compare_snapshot, normalized, print_snapshot, synthetic,
)


def snapshot():
    from kerykeion.sun_times import factory, utils

    result = {}

    def observe(label, invoke, *, missing=False, fail=False, declination=0.0):
        provider = EventEphe(missing=missing, fail=fail, declination=declination)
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
            warnings.simplefilter('always')
            try:
                value = invoke()
                if dataclasses.is_dataclass(value):
                    value = {'record': type(value).__module__ + '.' + type(value).__qualname__,
                             'fields': dataclasses.asdict(value)}
                value = {'result': normalized(value)}
            except Exception as error:
                value = {'error': qualified_exception_class(type(error))}
            value['warnings'] = [[type(item.message).__name__, str(item.message)] for item in caught]
            value['logs'] = logs
        result[label] = value

    for tz in ['UTC', 'Europe/Rome', 'not/a/timezone', None]:
        # ZoneInfo identity/cache behavior is outside the typed compatibility contract; the public key is not.
        observe('timezone/' + repr(tz), lambda tz=tz: utils.resolve_timezone(tz).key)
    for values in [(2000, 1, 1, 0, 0, 'UTC'),
                   (2026, 3, 29, 2, 30, 'Europe/Rome'),
                   (2026, 10, 25, 2, 30, 'Europe/Rome'),
                   (0, 1, 1, 0, 0, 'UTC'),
                   (2000, 2, 30, 0, 0, 'UTC')]:
        year, month, day, hour, minute, tz = values
        observe('localize/' + repr(values), lambda year=year, month=month, day=day, hour=hour,
                minute=minute, tz=tz: utils.localize_datetime(year, month, day, hour, minute, tz=ZoneInfo(tz)))
    for year, month, day, tz in [(2000, 1, 1, 'UTC'), (2026, 3, 29, 'Europe/Rome'),
                                 (2026, 10, 25, 'Europe/Rome'), (1, 1, 2, 'UTC')]:
        observe('midnight/' + repr((year, month, day, tz)), lambda year=year, month=month, day=day,
                tz=tz: utils.local_midnight_julian_day(year, month, day, ZoneInfo(tz)))
    for jd in [BASE, BASE + 0.25, BASE - 3000.5]:
        observe('utc/' + str(jd), lambda jd=jd: utils.julian_day_to_utc(jd))
    for label, latitude, missing, fail, declination in [('ordinary', 41.0, False, False, 0.0),
                                                      ('polar-day', 80.0, True, False, 23.0),
                                                      ('polar-night', 80.0, True, False, -23.0),
                                                      ('no-event', 0.0, True, False, 0.0),
                                                      ('failure', 0.0, False, True, 0.0)]:
        for name in ['compute_sun_events', 'compute_twilight_events']:
            observe(label + '/' + name, lambda name=name, latitude=latitude:
                    getattr(utils, name)(2000, 1, 1, latitude, 0.0, ZoneInfo('UTC')),
                    missing=missing, fail=fail, declination=declination)
        observe(label + '/factory', lambda latitude=latitude:
                factory.SunTimesFactory.from_date(2000, 1, 1, latitude=latitude, longitude=0.0, tz_str='UTC'),
                missing=missing, fail=fail, declination=declination)
    for latitude, longitude, tz in [(91.0, 0.0, 'UTC'), (0.0, 181.0, 'UTC'), (0.0, 0.0, 'bad/zone')]:
        observe('invalid/' + repr((latitude, longitude, tz)), lambda latitude=latitude,
                longitude=longitude, tz=tz: factory.SunTimesFactory.from_date(
                    2000, 1, 1, latitude=latitude, longitude=longitude, tz_str=tz))
    def pure_calendar():
        backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
        def forbidden(*args, **kwargs):
            raise AssertionError('civil utilities must not call ephemeris calendar methods')
        with patch.object(backend.ephe, 'julday', forbidden), patch.object(backend.ephe, 'revjul', forbidden):
            return [utils.local_midnight_julian_day(2000, 1, 1, ZoneInfo('UTC')),
                    utils.julian_day_to_utc(BASE + 0.25)]
    observe('calendar/no-ephemeris-callback', pure_calendar)
    # Public second precision and original ZoneInfo/fold remain result data.
    observe('localize/seconds', lambda: utils.localize_datetime(2000, 1, 1, 3, 4, 59, tz=ZoneInfo('UTC')))
    def unexpected_twilight():
        backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
        with patch.object(backend.ephe, 'rise_trans', side_effect=KeyError('owned twilight failure')):
            return utils.compute_twilight_events(2000, 1, 1, 0.0, 0.0, ZoneInfo('UTC'))
    observe('twilight/unhandled-callback', unexpected_twilight)
    return result


class SunTimesDifferential(unittest.TestCase):
    def test_public_group_matches_reference(self):
        compare_snapshot(self, Path(__file__))


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--snapshot":
        print_snapshot(snapshot)
    else:
        unittest.main()
