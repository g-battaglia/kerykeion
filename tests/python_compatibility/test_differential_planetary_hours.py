"""Public planetary hours against 6.0.3 with identical synthetic sun events."""

from __future__ import annotations

import contextlib
import dataclasses
import logging
import sys
import unittest
import warnings
from pathlib import Path
from unittest.mock import patch
from datetime import date, datetime, timedelta, timezone
from zoneinfo import ZoneInfo

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from test_differential_moon_phase_details import (
    BASE, EventEphe, compare_snapshot, normalized, print_snapshot, synthetic,
)


def snapshot():
    from kerykeion.planetary_hours import factory, utils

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

    for day in range(1, 8):
        observe('weekday/' + str(day), lambda day=day: utils.weekday_ruler(date(2000, 1, day)))
    sunrise = datetime(2000, 1, 1, 6, tzinfo=timezone.utc)
    for hours in [12, 8, 16]:
        observe('table/' + str(hours), lambda hours=hours: utils.build_hours(
            sunrise, sunrise + timedelta(hours=hours), sunrise + timedelta(days=1), 'Saturn'))
    for sunset, next_sunrise in [(sunrise, sunrise + timedelta(days=1)),
                                 (sunrise + timedelta(hours=12), sunrise + timedelta(hours=6))]:
        observe('invalid/table/' + repr((sunset, next_sunrise)), lambda sunset=sunset, next_sunrise=next_sunrise:
                utils.build_hours(sunrise, sunset, next_sunrise, 'Saturn'))
    for label, rise, setting, following in [
        ('microsecond', sunrise, sunrise + timedelta(hours=12, microseconds=17), sunrise + timedelta(days=1, microseconds=31)),
        ('naive', datetime(2000,1,1,6), datetime(2000,1,1,18), datetime(2000,1,2,6)),
        ('different-offsets', datetime(2000,1,1,6,tzinfo=timezone(timedelta(hours=2))),
         datetime(2000,1,1,18,tzinfo=timezone(timedelta(hours=-3))), datetime(2000,1,2,6,tzinfo=timezone.utc)),
        ('DST-wall', datetime(2026,3,28,18,tzinfo=ZoneInfo('Europe/Rome')),
         datetime(2026,3,29,7,tzinfo=ZoneInfo('Europe/Rome')), datetime(2026,3,29,18,tzinfo=ZoneInfo('Europe/Rome'))),
    ]:
        observe('table/' + label, lambda rise=rise,setting=setting,following=following: utils.build_hours(rise,setting,following,'Saturn'))
    def changed_table():
        with patch.object(utils, 'HOURS_PER_HALF', 3), patch.object(utils, 'CHALDEAN_ORDER', tuple(reversed(utils.CHALDEAN_ORDER))):
            return utils.build_hours(sunrise,sunrise+timedelta(hours=12),sunrise+timedelta(days=1),'Saturn')
    observe('table/public-settings', changed_table)
    def changed_factory():
        with patch.object(utils, 'HOURS_PER_HALF', 3), patch.object(utils, 'WEEKDAY_RULER', ('Sun',)*7):
            return factory.PlanetaryHoursFactory.from_datetime(2000,1,3,12,latitude=41.0,longitude=12.0,tz_str='UTC')
    observe('factory/public-settings', changed_factory)
    for hour in [0, 6, 12, 18, 23]:
        observe('factory/hour/' + str(hour), lambda hour=hour:
                factory.PlanetaryHoursFactory.from_datetime(2000, 1, 3, hour, latitude=41.0, longitude=12.0, tz_str='UTC'))
    for year, month, day in [(2026, 3, 29), (2026, 10, 25)]:
        observe('factory/DST/' + repr((year, month, day)), lambda year=year, month=month, day=day:
                factory.PlanetaryHoursFactory.from_datetime(year, month, day, 12, latitude=41.0, longitude=12.0, tz_str='Europe/Rome'))
    observe('factory/polar', lambda: factory.PlanetaryHoursFactory.from_datetime(
        2000, 1, 1, 12, latitude=80.0, longitude=0.0, tz_str='UTC'), missing=True, declination=23.0)
    for lat, lon, tz in [(91.0, 0.0, 'UTC'), (0.0, 181.0, 'UTC'), (0.0, 0.0, 'bad/zone')]:
        observe('invalid/factory/' + repr((lat, lon, tz)), lambda lat=lat, lon=lon, tz=tz:
                factory.PlanetaryHoursFactory.from_datetime(2000, 1, 1, 12, latitude=lat, longitude=lon, tz_str=tz))
    observe('factory/provider-failure', lambda: factory.PlanetaryHoursFactory.from_datetime(
        2000, 1, 1, 12, latitude=41.0, longitude=0.0, tz_str='UTC'), fail=True)
    return result


class PlanetaryHoursDifferential(unittest.TestCase):
    def test_public_group_matches_reference(self):
        compare_snapshot(self, Path(__file__))


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--snapshot":
        print_snapshot(snapshot)
    else:
        unittest.main()
