"""Compare public subject workflows and the selected engine's raw facade.

Subject, relocation and trace scenarios use a synthetic provider shared with
public series tests. Raw positions, houses and clock snapshots use the actual
selected engine. Current-time checks use bounds in each process.
"""

from __future__ import annotations

import contextlib
import importlib
import io
import json
import logging
import math
import os
import sys
import unittest
import warnings
from datetime import datetime, timezone
from dataclasses import asdict
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import real_backend, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

from test_differential_ephemeris_data import SeriesEphe, series_provider
from test_differential_moon_phase_details import normalized

ROOT = Path(__file__).resolve().parents[2]
POINTS = ['Sun', 'Moon', 'Mercury', 'Ascendant', 'Medium_Coeli',
          'Descendant', 'Imum_Coeli', 'Vertex', 'Anti_Vertex', 'Pars_Fortunae']


class SubjectEphe(SeriesEphe):
    """Give BCE test dates a reversible synthetic day axis, without astronomy."""

    def __init__(self, *, horizontal_fail=False, **state):
        super().__init__(**state)
        self.ancient_dates = {}
        self.horizontal_fail = horizontal_fail

    def julday(self, year, month, day, hour=0.0, calendar=1):
        if year >= 1:
            return super().julday(year, month, day, hour, calendar)
        base = 1_700_000 + year * 372 + month * 31 + day
        self.ancient_dates[base] = (year, month, day)
        return base + hour / 24.0

    def revjul(self, jd, calendar=1):
        base = math.floor(jd)
        if base in self.ancient_dates:
            return (*self.ancient_dates[base], (jd - base) * 24.0)
        return super().revjul(jd, calendar)

    def houses_ex(self, *arguments, **keywords):
        return self.houses_ex2(*arguments, **keywords)[:2]

    def azalt(self, *arguments):
        if self.horizontal_fail:
            raise RuntimeError('synthetic horizon unavailable')
        return super().azalt(*arguments)

    def sun_altitude(self, *arguments):
        if self.horizontal_fail:
            raise RuntimeError('synthetic horizon unavailable')
        return super().sun_altitude(*arguments)


@contextlib.contextmanager
def subject_provider(provider):
    """Supply the series operations plus the public two-row Vertex query."""
    ephe = importlib.import_module('kerykeion.ephemeris_backend.backend').ephe
    with series_provider(provider), patch.object(ephe, 'houses_ex', provider.houses_ex):
        yield


def snapshot():
    from kerykeion.astrological_subject import factory
    from kerykeion.relocated_chart import RelocatedChartFactory

    Factory = factory.AstrologicalSubjectFactory
    result = {}

    # These conversions are session-free and use no positions or data files.
    # Compare the real Swiss calendar facade before installing the synthetic
    # subject provider; retain only the in-memory scalar/tuple observations.
    result['calendar/native'] = [
        [factory.ephe.julday(year, month, day, hour, calendar),
         normalized(factory.ephe.revjul(
             factory.ephe.julday(year, month, day, hour, calendar), calendar))]
        for year, month, day, hour, calendar in (
            (2000, 1, 1, 12.0, 1), (2023, 2, 29, 12.0, 1),
            (1, 1, 1, 0.0, 1), (0, 1, 1, 12.0, 0),
            (-550, 10, 7, 12.0, 0), (-2000, 7, 1, 0.0, 1),
        )
    ]

    def birth(**overrides):
        arguments = dict(name='Synthetic subject', year=2000, month=1, day=3,
                         hour=12, minute=34, seconds=17, city='Manual', nation='XX',
                         lng=0.0, lat=45.0, tz_str='UTC', online=False,
                         active_points=list(POINTS))
        arguments.update(overrides)
        return Factory.from_birth_data(**arguments)

    def iso(value, **overrides):
        arguments = dict(name='Synthetic ISO', iso_utc_time=value, city='Manual', nation='XX',
                         lng=0.0, lat=45.0, tz_str='UTC', online=False,
                         active_points=list(POINTS))
        arguments.update(overrides)
        return Factory.from_iso_utc_time(**arguments)

    def observe(label, invoke, minimum_level=logging.WARNING, **state):
        logs = []

        class Capture(logging.Handler):
            def emit(self, record):
                if record.levelno >= minimum_level:
                    logs.append([record.levelname, record.getMessage()])

        logger = logging.getLogger('kerykeion')
        previous_level = logger.level
        logger.setLevel(minimum_level)
        handler = Capture()
        logger.addHandler(handler)
        with contextlib.ExitStack() as cleanup, subject_provider(SubjectEphe(**state)), warnings.catch_warnings(record=True) as caught:
            cleanup.callback(logger.removeHandler, handler)
            cleanup.callback(logger.setLevel, previous_level)
            warnings.simplefilter('always')
            try:
                value = {'result': normalized(invoke())}
            except Exception as error:
                value = {'error': qualified_exception_class(type(error))}
            value['warnings'] = [[type(item.message).__name__, str(item.message)] for item in caught]
            value['logs'] = logs
        result[label] = value

    for label, options in [
        ('ordinary', {}),
        ('lunar-disabled', {'calculate_lunar_phase': False}),
        ('longitude-wrap', {'lng': 370.0}),
        ('polar', {'lat': 89.0}),
        ('sidereal', {'zodiac_type': 'Sidereal', 'sidereal_mode': 'LAHIRI'}),
        ('dignities', {'calculate_dignities': True}),
        ('local-space', {'calculate_local_space': True}),
        ('local-space-sidereal', {'calculate_local_space': True, 'zodiac_type': 'Sidereal', 'sidereal_mode': 'LAHIRI'}),
        ('local-space-heliocentric', {'calculate_local_space': True, 'perspective_type': 'Heliocentric'}),
        ('fold-first', {'year': 2023, 'month': 11, 'day': 5, 'hour': 1, 'minute': 30,
                        'tz_str': 'America/New_York', 'lng': -74.006, 'is_dst': True}),
        ('fold-second', {'year': 2023, 'month': 11, 'day': 5, 'hour': 1, 'minute': 30,
                         'tz_str': 'America/New_York', 'lng': -74.006, 'is_dst': False}),
        ('bce', {'year': -44, 'month': 3, 'day': 15, 'hour': 12, 'minute': 0, 'seconds': 0}),
        ('year-zero', {'year': 0, 'month': 3, 'day': 15, 'hour': 12, 'minute': 0, 'seconds': 0}),
        ('first-year', {'year': 1, 'hour': 12, 'minute': 0, 'seconds': 0}),
        ('upper-year', {'year': 9999, 'hour': 12, 'minute': 0, 'seconds': 0}),
        ('selection-empty', {'active_points': []}),
        ('selection-unknown', {'active_points': ['Unknown']}),
        ('selection-center-with-survivors', {'active_points': ['Earth', 'Sun', 'Moon']}),
        ('selection-center-only', {'active_points': ['Earth']}),
        ('selection-heliocentric', {'active_points': ['Sun', 'Mean_Lilith', 'Moon'],
                                    'perspective_type': 'Heliocentric'}),
        ('selection-geocentric-only', {'active_points': ['Mean_Lilith'],
                                     'perspective_type': 'Heliocentric'}),
        ('selection-selenocentric', {'active_points': ['Moon', 'Sun'],
                                    'perspective_type': 'Selenocentric'}),
        ('selection-barycentric', {'perspective_type': 'Barycentric'}),
        ('selection-invalid-perspective', {'perspective_type': 'unknown'}),
        ('invalid-latitude', {'lat': 91.0}),
        ('invalid-date', {'month': 2, 'day': 30}),
        ('invalid-timezone', {'tz_str': 'Invalid/Zone'}),
        ('invalid-houses', {'houses_system_identifier': 'bad'}),
        ('invalid-zodiac', {'zodiac_type': 'bad'}),
        ('invalid-sidereal', {'zodiac_type': 'Sidereal', 'sidereal_mode': 'bad'}),
    ]:
        observe('birth/' + label, lambda options=options: birth(**options))
    observe('birth/provider-failure', birth, fail=True)
    observe('birth/local-space-failure', lambda: birth(calculate_local_space=True), horizontal_fail=True)

    for value, zone in [
        ('2000-01-03T12:34:17Z', 'UTC'),
        ('2000-01-03T13:34:17+01:00', 'Europe/Rome'),
        ('2000-01-03T12:34:17', 'UTC'),
        # Retain ordinary string-format obligations from the retired private
        # ISO preparation fixture through the actual public constructor.
        ('2023-06-15', 'UTC'),
        ('20230615T143000', 'UTC'),
        ('2023-W24-4T14:30:00', 'UTC'),
        ('2023-06-15T14:30:00z', 'UTC'),
        ('2023-06-15T14:30:00,25', 'UTC'),
        ('2023-13-01', 'UTC'),
        ('2023-11-05T05:30:00Z', 'America/New_York'),
        ('2023-11-05T06:30:00Z', 'America/New_York'),
        ('0001-01-03T12:00:00Z', 'UTC'),
        ('9999-12-30T12:00:00Z', 'UTC'),
        ('not-a-date', 'UTC'), ('', 'UTC'),
        ('2000-01-03T12:34:17Z', 'Invalid/Zone'),
    ]:
        observe('iso/' + value + '/' + zone, lambda value=value, zone=zone: iso(value, tz_str=zone))

    def current(zone):
        before = datetime.now(timezone.utc)
        owner = Factory.from_current_time(
            name='Synthetic now', city='Manual', nation='XX', lng=12.5, lat=41.9,
            tz_str=zone, online=False, active_points=['Sun', 'Moon'])
        after = datetime.now(timezone.utc)
        utc = datetime.fromisoformat(owner.iso_formatted_utc_datetime)
        local = datetime.fromisoformat(owner.iso_formatted_local_datetime)
        return {'model': type(owner).__module__ + '.' + type(owner).__qualname__,
                'bounded': before.replace(microsecond=0) <= utc <= after,
                'same_instant': local == utc, 'zone': owner.tz_str,
                'public_location': [owner.name, owner.city, owner.nation, owner.lat, owner.lng],
                'active_points': owner.active_points,
                'calendar_consistent': [owner.year, owner.month, owner.day, owner.hour, owner.minute]
                                       == [local.year, local.month, local.day, local.hour, local.minute]}

    for zone in ('UTC', 'Europe/Rome', 'America/New_York'):
        observe('current/' + zone, lambda zone=zone: current(zone))
    observe('current/invalid-timezone', lambda: current('Invalid/Zone'))

    def relocate(birth_options=None, subject_fields=None, **options):
        owner = birth(**(birth_options or {}))
        for name, value in (subject_fields or {}).items():
            setattr(owner, name, value)
        owner.sun.speed = -1.5
        before = normalized(owner)
        moved = RelocatedChartFactory.relocate(owner, **options)
        returned = normalized(moved)
        isolated = moved.sun is not owner.sun and moved.active_points is not owner.active_points
        moved.sun.speed = 7.0
        moved.active_points.clear()
        return {'relocated': returned, 'original_unchanged': before == normalized(owner),
                'mutable_copy': isolated,
                'field_sets': [sorted(moved.model_fields_set), sorted(moved.sun.model_fields_set),
                               sorted(moved.first_house.model_fields_set)]}

    for label, options in [
        ('ordinary', {'new_lat': 40.7128, 'new_lng': -74.006, 'new_city': 'New York',
                      'new_nation': 'US', 'new_tz_str': 'America/New_York'}),
        ('defaults', {'new_lat': 0.0, 'new_lng': 370.0}),
        ('seam', {'new_lat': 0.0, 'new_lng': 180.0, 'new_tz_str': ''}),
        ('invalid-latitude', {'new_lat': 91.0, 'new_lng': 0.0}),
        ('invalid-timezone', {'new_lat': 0.0, 'new_lng': 0.0, 'new_tz_str': 'Invalid/Zone'}),
    ]:
        observe('relocate/' + label, lambda options=options: relocate(**options))
    observe('relocate/topocentric', lambda: RelocatedChartFactory.relocate(
        birth(perspective_type='Topocentric'), 0.0, 0.0))
    for label, options in [
        ('bce', {'birth_options': {'year': -44, 'month': 3, 'day': 15, 'seconds': 0},
                 'new_lat': 0.0, 'new_lng': 22.0}),
        ('bce-named-zone', {'birth_options': {'year': -44, 'month': 3, 'day': 15, 'seconds': 0},
                            'new_lat': 0.0, 'new_lng': -74.0, 'new_tz_str': 'America/New_York'}),
        ('dignities', {'birth_options': {'calculate_dignities': True},
                      'new_lat': 0.0, 'new_lng': -74.0}),
        ('local-space', {'birth_options': {'calculate_local_space': True},
                        'new_lat': 0.0, 'new_lng': -74.0}),
        ('stored-gauquelin', {'subject_fields': {'gauquelin_sector_cusps': [float(index * 10) for index in range(36)]},
                             'new_lat': 0.0, 'new_lng': -74.0}),
        ('fold-first', {'subject_fields': {'iso_formatted_utc_datetime': '2024-11-03T05:30:07+00:00'},
                        'new_lat': 0.0, 'new_lng': -74.0, 'new_tz_str': 'America/New_York'}),
        ('fold-second', {'subject_fields': {'iso_formatted_utc_datetime': '2024-11-03T06:30:07+00:00'},
                         'new_lat': 0.0, 'new_lng': -74.0, 'new_tz_str': 'America/New_York'}),
        ('previous-day', {'subject_fields': {'iso_formatted_utc_datetime': '2024-01-01T02:00:09+00:00'},
                          'new_lat': 0.0, 'new_lng': -74.0, 'new_tz_str': 'America/New_York'}),
    ]:
        observe('relocate/' + label, lambda options=options: relocate(**options))

    for label, options in [
        ('default', {}),
        ('legacy-zodiac', {'zodiac_type': 'tropic'}),
        ('sidereal-default', {'zodiac_type': 'sidereal'}),
        ('invalid-zodiac', {'zodiac_type': 'Absent'}),
        ('tropical-mode', {'sidereal_mode': 'Absent'}),
        ('sidereal-mode', {'zodiac_type': 'Sidereal', 'sidereal_mode': 'Absent'}),
        ('user-incomplete', {'zodiac_type': 'Sidereal', 'sidereal_mode': 'USER'}),
        ('user-complete', {'zodiac_type': 'Sidereal', 'sidereal_mode': 'USER',
                           'custom_ayanamsa_t0': 2451545.0, 'custom_ayanamsa_ayan_t0': 24.0}),
        ('unused-half-user', {'custom_ayanamsa_t0': 2451545.0}),
        ('unused-nakshatra-user', {'nakshatra_ayanamsa': 'USER'}),
        ('used-nakshatra-user', {'nakshatra_ayanamsa': 'USER', 'calculate_nakshatra': True}),
        ('invalid-house', {'houses_system_identifier': 'Absent'}),
        ('invalid-perspective', {'perspective_type': 'Absent'}),
    ]:
        observe('configuration/' + label,
                lambda options=options: asdict(factory.ChartConfiguration(**options)),
                minimum_level=logging.INFO)

    def mutable_configuration():
        value = factory.ChartConfiguration()
        value.zodiac_type = 'sidereal'
        value.houses_system_identifier = 'Absent'
        try:
            value.validate()
        except Exception as error:
            return {'fields': asdict(value), 'error': qualified_exception_class(type(error))}
        raise AssertionError('invalid mutated house was accepted')

    observe('configuration/mutable-error-state', mutable_configuration, minimum_level=logging.INFO)
    for label, latitude, longitude in [
        ('ordinary', 45.0, 10.0), ('polar', 89.9, 370.0),
        ('antimeridian', 90.0, 180.0), ('negative-longitude', -90.0, -190.0),
        ('absent-longitude', 45.0, None), ('invalid-latitude', 100.0, 370.0),
    ]:
        def prepare_location(latitude=latitude, longitude=longitude):
            value = factory.LocationData(lat=latitude, lng=longitude)
            value.prepare_for_calculation()
            return asdict(value)
        observe('location/' + label, prepare_location)

    result.update(trace_snapshot())
    return result


def body_read(backend, body, day, operation, *args):
    """Keep an out-of-window Lib refusal without losing the rest of the snapshot.

    Base cannot supply the ancient date. Wider tiers must still compute it
    when covered. Never turn an in-range failure or an unrelated exception
    into a coverage result, and retain the qualified class for strict replay.
    """
    if backend.BACKEND_NAME != 'libephemeris':
        return operation(day, *args)

    ephe = backend.ephe
    try:
        return operation(day, *args)
    except ephe.EphemerisRangeError as error:
        assert type(error) is ephe.EphemerisRangeError
        assert isinstance(error, ephe.CalculationError) and isinstance(error, ephe.Error)
        window = ephe.get_body_coverage(body, day)
        if isinstance(window, dict):
            start, end = window['jd_start'], window['jd_end']
        else:
            start, end = window.jd_start, window.jd_end
        assert day == 1700000.5 and not start <= day <= end
        assert (error.body_id, error.start_jd, error.end_jd) == (body, start, end)
        assert error.requested_jd == day
        return {'error': qualified_exception_class(type(error)), 'message': str(error),
                'args': error.args, 'fields': vars(error)}


def facade_snapshot():
    """Exercise actual public positions and house arrays in RAM."""
    from kerykeion.ephemeris_backend import backend
    ephe = backend.ephe
    # Source records KERYKEION_EPHE_PATH at import but applies it only inside a
    # session. Raw calls use this explicit public setter on both surfaces so
    # implicit solar/Delta-T reads see the same admitted native data directory.
    ephe.set_ephe_path(backend.EPHE_DATA_PATH)
    outputs = {}

    def position(day, body, flags):
        result = ephe.calc_ut(day, body, flags)
        assert type(result) is tuple and type(result[0]) is tuple
        assert len(result[0]) == 6 and type(result[1]) is int
        return result

    # The same flag words go to both arms. A Moshier request on Swiss does
    # not authorize a Lib worker to switch away from the selected LEB data.
    for day in (2451545.0, 1700000.5):
        for body in (0, 1, 4):
            for flags in (4, 260, 260 | 2048, 260 | 4096, 260 | 8192):
                result = body_read(backend, body, day, position, body, flags)
                outputs['position/' + repr((day, body, flags))] = result
        for flags in (0, 4, 260):
            # Restore identical data-selected tidal preparation after the
            # preceding explicit Moshier requests in the free C reference.
            ephe.set_ephe_path(backend.EPHE_DATA_PATH)
            outputs['nutation/' + repr((day, flags))] = ephe.calc_ut(day, -1, flags)
    try:
        ephe.set_sid_mode(ephe.SIDM_LAHIRI, 0.0, 0.0)
        ephe.set_topo(12.5, 41.9, 100.0)
        for flags in (260 | 65536, 260 | 32768):
            outputs['configured/' + str(flags)] = ephe.calc_ut(2451545.0, 1, flags)
        for system in (b'P', b'A', b'i', b'G', b'g'):
            for flags in (0, 65536, 8192):
                result = ephe.houses_ex2(2451545.0, 41.9, 12.5, system, flags)
                assert type(result) is tuple and all(type(part) is tuple for part in result)
                outputs['houses/' + repr((system, flags))] = result
    finally:
        ephe.set_sid_mode(ephe.SIDM_FAGAN_BRADLEY, 0.0, 0.0)
        ephe.set_topo(0.0, 0.0, 0.0)
    return outputs


def time_facade_snapshot():
    """Compare public Swiss calendar/clock results in RAM, with one data path."""
    from kerykeion.ephemeris_backend import backend
    ephe = backend.ephe
    ephe.set_ephe_path(backend.EPHE_DATA_PATH)
    result = {}
    for fields in (
        (2000, 1, 1, 12, 0, 0.0, 1), (2000, 1, 1, 0, 0, 0.125, 0),
        (2016, 12, 31, 23, 59, 59.0, 1),
        (2016, 12, 31, 23, 59, 60.5, 1),
        (2017, 1, 1, 0, 0, 0.0, 1),
        (2016, 12, 18, 23, 59, 60.5, 0),
        (1582, 10, 4, 23, 59, 59.5, 0),
        (1, 1, 1, 12, 0, 0.0, 1), (0, 1, 1, 12, 0, 0.0, 0),
        (-44, 3, 15, 12, 34, 17.25, 0),
    ):
        label = repr(fields)
        pair = ephe.utc_to_jd(*fields)
        assert type(pair) is tuple and len(pair) == 2
        assert all(type(value) is float for value in pair)
        result['utc/' + label] = pair
        # Both inverse branches use the actual corresponding time scale, and
        # include the complete seconds word, rather than a rounded datetime.
        for name, day in (('jdet_to_utc', pair[0]), ('jdut1_to_utc', pair[1])):
            value = getattr(ephe, name)(day, fields[-1])
            assert type(value) is tuple
            assert [type(part) for part in value] == [int, int, int, int, int, float]
            result[name + '/' + label] = value
    result['keyword/utc'] = ephe.utc_to_jd(
        year=2000, month=1, day=1, hour=12, minutes=34, seconds=17.25, cal=1)
    result['keyword/ut1'] = ephe.jdut1_to_utc(tjdut=2451545.0, cal=0)
    result['keyword/tt'] = ephe.jdet_to_utc(tjdet=2451545.0, cal=0)
    for fields in (
        (2000, 1, 1, 0, 0, 0.125, 5.5),
        (2000, 2, 29, 23, 59, 59.5, -5.5),
        (2016, 12, 31, 23, 59, 60.5, 3.0),
        (0, 1, 1, 0, 0, 0.0, 1.0),
        (-44, 3, 15, 23, 59, 59.5, -1.0),
    ):
        value = ephe.utc_time_zone(*fields)
        assert type(value) is tuple
        assert [type(part) for part in value] == [int, int, int, int, int, float]
        result['zone/' + repr(fields)] = value
    result['keyword/zone'] = ephe.utc_time_zone(
        year=2000, month=1, day=1, hour=12, minutes=34, seconds=17.25, offset=5.5)
    for day in (2451545.0, 1700000.5, 2415020.5, 2460111.0208333335):
        for name in ('deltat', 'sidtime', 'time_equ'):
            result[name + '/' + repr(day)] = getattr(ephe, name)(day)
        result['sidtime0/' + repr(day)] = ephe.sidtime0(day, 23.4, 0.005)
    # Compare the public exception class for each independently invalid request.
    for label, operation, arguments in (
        ('bad-calendar', 'utc_to_jd', (2000, 1, 1, 12, 0, 0.0, 9)),
        ('bad-date', 'utc_to_jd', (2000, 13, 1, 12, 0, 0.0)),
        ('bad-time', 'utc_to_jd', (2000, 1, 1, 24, 0, 0.0)),
        ('no-leap', 'utc_to_jd', (2017, 1, 1, 23, 59, 60.0)),
        ('inverse-calendar', 'jdut1_to_utc', (2451545.0, 9)),
    ):
        try:
            getattr(ephe, operation)(*arguments)
        except Exception as error:
            result['invalid/' + label] = qualified_exception_class(type(error))
        else:
            raise AssertionError('invalid native time input was accepted')
    return result


def lib_time_facade_snapshot():
    """Use the same inputs with the selected SDK4 public keyword names."""
    from kerykeion.ephemeris_backend import backend
    ephe = backend.ephe
    ephe.set_ephe_path(backend.EPHE_DATA_PATH)
    result = {}
    for fields in (
        (2000, 1, 1, 12, 0, 0.0, 1), (2000, 1, 1, 0, 0, 0.125, 0),
        (2016, 12, 31, 23, 59, 59.0, 1),
        (2016, 12, 31, 23, 59, 60.5, 1),
        (2017, 1, 1, 0, 0, 0.0, 1),
        (2016, 12, 18, 23, 59, 60.5, 0),
        (1582, 10, 4, 23, 59, 59.5, 0),
        (1, 1, 1, 12, 0, 0.0, 1), (0, 1, 1, 12, 0, 0.0, 0),
        (-44, 3, 15, 12, 34, 17.25, 0),
    ):
        label = repr(fields)
        pair = ephe.utc_to_jd(*fields)
        assert type(pair) is tuple and len(pair) == 2
        assert all(type(value) is float for value in pair)
        result['utc/' + label] = pair
        # Both inverse branches use the actual corresponding time scale, and
        # include the complete seconds word, rather than a rounded datetime.
        for name, day in (('jdet_to_utc', pair[0]), ('jdut1_to_utc', pair[1])):
            value = getattr(ephe, name)(day, fields[-1])
            assert type(value) is tuple
            assert [type(part) for part in value] == [int, int, int, int, int, float]
            result[name + '/' + label] = value
    result['keyword/utc'] = ephe.utc_to_jd(
        year=2000, month=1, day=1, hour=12, minute=34, second=17.25, calendar=1)
    result['keyword/ut1'] = ephe.jdut1_to_utc(jd_ut1=2451545.0, calendar=0)
    result['keyword/tt'] = ephe.jdet_to_utc(jd_et=2451545.0, calendar=0)
    for fields in (
        (2000, 1, 1, 0, 0, 0.125, 5.5),
        (2000, 2, 29, 23, 59, 59.5, -5.5),
        (2016, 12, 31, 23, 59, 60.5, 3.0),
        (0, 1, 1, 0, 0, 0.0, 1.0),
        (-44, 3, 15, 23, 59, 59.5, -1.0),
    ):
        value = ephe.utc_time_zone(*fields)
        assert type(value) is tuple
        assert [type(part) for part in value] == [int, int, int, int, int, float]
        result['zone/' + repr(fields)] = value
    result['keyword/zone'] = ephe.utc_time_zone(
        year=2000, month=1, day=1, hour=12, minute=34, second=17.25, timezone_offset=5.5)
    for day in (2451545.0, 1700000.5, 2415020.5, 2460111.0208333335):
        for name in ('deltat', 'sidtime'):
            result[name + '/' + repr(day)] = getattr(ephe, name)(day)
        # Only the equation of time needs a solar position. Keep the other
        # clocks and nutation numeric even outside the solar data window.
        result['time_equ/' + repr(day)] = body_read(backend, 0, day, ephe.time_equ)
        result['sidtime0/' + repr(day)] = ephe.sidtime0(day, 23.4, 0.005)
    # Check each selected-Lib rejection independently.
    for label, operation, arguments in (
        ('bad-calendar', 'utc_to_jd', (2000, 1, 1, 12, 0, 0.0, 9)),
        ('bad-date', 'utc_to_jd', (2000, 13, 1, 12, 0, 0.0)),
        ('bad-time', 'utc_to_jd', (2000, 1, 1, 24, 0, 0.0)),
        ('no-leap', 'utc_to_jd', (2017, 1, 1, 23, 59, 60.0)),
        ('inverse-calendar', 'jdut1_to_utc', (2451545.0, 9)),
    ):
        try:
            getattr(ephe, operation)(*arguments)
        except Exception as error:
            result['invalid/' + label] = qualified_exception_class(type(error))
        else:
            raise AssertionError('invalid native time input was accepted')
    # Repeat existing clock inputs through each remaining SDK keyword entry.
    result['keyword/sidtime'] = ephe.sidtime(jd=2451545.0)
    result['keyword/sidtime0'] = ephe.sidtime0(jd=2451545.0, obliquity=23.4, nutation=0.005)
    result['keyword/equation'] = ephe.time_equ(jd=2451545.0)
    import inspect
    for name in ('utc_to_jd', 'jdet_to_utc', 'jdut1_to_utc', 'utc_time_zone',
                 'sidtime', 'sidtime0', 'time_equ'):
        result['signature/' + name] = str(inspect.signature(getattr(ephe, name)))
    return result

def trace_snapshot():
    """Use the selected backend's authentic trace gate and public callables."""
    from kerykeion.astrological_subject import factory

    result = {}

    def trace(failure=False, cleanup_failure=False, absent=False):
        events = []
        state = {'active': False}

        def reset(token):
            events.append('end')
            state['active'] = False
            if cleanup_failure:
                raise LookupError('synthetic cleanup failed')

        def start():
            events.append('start')
            if absent:
                raise AttributeError('synthetic tracing unavailable')
            state['active'] = True
            return SimpleNamespace(var=SimpleNamespace(reset=reset))

        # The process selected the real backend before import. No numerical
        # SDK call is made; this supplied channel's token remains opaque.
        with (patch.object(factory.ephe, 'start_tracing', start, create=True),
              patch.object(factory.ephe, 'reset_tracing', reset, create=True)):
            try:
                with factory.ephemeris_trace() as token:
                    events.append(['body', token is not None, state['active']])
                    if failure:
                        raise ValueError('synthetic body failed')
            except ValueError as error:
                events.append(['error', qualified_exception_class(type(error))])
        return {'events': events, 'inactive_after': not state['active']}

    for failure, cleanup_failure, absent in [(False, False, False), (True, False, False),
                                            (True, True, False), (False, False, True)]:
        result['trace/' + repr((failure, cleanup_failure, absent))] = trace(failure, cleanup_failure, absent)
    return result


def composite_snapshot():
    """Public composites use the same explicit parents and synthetic backend."""
    import copy
    from kerykeion import AstrologicalSubjectFactory, CompositeSubjectFactory
    from kerykeion.composite_subject import factory
    from kerykeion.predictive.utils import jd_to_ymd_hms
    from kerykeion.schemas.models import AstrologicalSubjectModel

    result = {}

    def canonical(value):
        if hasattr(type(value), 'model_fields'):
            return {'type': type(value).__module__ + '.' + type(value).__name__,
                    'fields': {name: canonical(getattr(value, name))
                               for name in type(value).model_fields},
                    'fields_set': sorted(value.model_fields_set)}
        if isinstance(value, (tuple, list)):
            return [canonical(item) for item in value]
        if isinstance(value, dict):
            return {key: canonical(item) for key, item in value.items()}
        return value

    def observe(label, call):
        records = []
        class Capture(logging.Handler):
            def emit(self, record):
                records.append([record.name, record.levelname, record.getMessage()])
        logger, handler = logging.getLogger(), Capture()
        old = logger.level
        logger.setLevel(logging.INFO)
        logger.addHandler(handler)
        try:
            with warnings.catch_warnings(record=True) as caught:
                warnings.simplefilter('always')
                try:
                    outcome = {'result': canonical(call())}
                except Exception as error:
                    outcome = {'error': qualified_exception_class(type(error))}
                outcome['warnings'] = [[type(item.message).__name__, str(item.message)] for item in caught]
                outcome['logs'] = records
                result[label] = outcome
        finally:
            logger.removeHandler(handler)
            logger.setLevel(old)

    names = ('Sun', 'Moon', 'Mercury', 'Ascendant', 'Medium_Coeli',
             'Descendant', 'Imum_Coeli', 'True_North_Lunar_Node',
             'True_South_Lunar_Node')
    houses = list(factory.get_args(factory.Houses))

    def manual(name, offset, active=('Sun', 'Moon'), reverse=False,
               perspective='Apparent Geocentric'):
        # Canonical public construction, without inventing unused civil data.
        fields = {name: None for name in AstrologicalSubjectModel.model_fields}
        fields.update(name=name, city=name, nation='XX', lat=20.0,
                      lng=10.0 + offset, julian_day=2451545.0 + offset,
                      zodiac_type='Tropical', houses_system_identifier='P',
                      houses_system_name='Placidus', perspective_type=perspective,
                      houses_names_list=houses[:], active_points=list(active),
                      polar_house_fallbacks=[], fixed_stars=[], coincident_house_cusps=[])
        for index, house in enumerate(houses):
            fields[house.lower()] = factory.get_kerykeion_point_from_degree(
                ((-1 if reverse else 1) * index * 30.0 + offset) % 360.0, house, 'House')
        for index, point in enumerate(names):
            degree = {'Ascendant': 0.0, 'Medium_Coeli': 270.0,
                      'Descendant': 180.0, 'Imum_Coeli': 90.0}.get(point, index * 40.0)
            fields[point.lower()] = factory.get_kerykeion_point_from_degree(
                (degree + offset) % 360.0, point, 'AstrologicalPoint')
        return AstrologicalSubjectModel.model_construct(**fields)

    def midpoint(a, b, **options):
        instance = CompositeSubjectFactory(a, b, **options)
        model = instance.get_midpoint_composite_subject_model()
        twin = copy.copy(instance)
        return {'model': model, 'parent_identity': [model.first_subject is a, model.second_subject is b],
                'str': str(instance), 'repr': repr(instance), 'copy_equal': instance == twin,
                'hash_equal': hash(instance) == hash(twin),
                'points_shared': model.sun is getattr(instance, 'sun', None),
                'frame': instance.house_frame, 'phase': instance.lunar_phase}

    # Preserve the ordinary public frame controls from the former mixed
    # private-protocol file, using the actual independent Source package.
    forward = [index * 30.0 for index in range(12)]
    for index, second in enumerate((forward, [(value + 20.0) % 360.0 for value in forward],
                                     [(-value) % 360.0 for value in forward])):
        for anchor in ('auto', 'ascendant', 'midheaven', 'other'):
            observe('frame/' + repr((index, anchor)),
                    lambda second=second, anchor=anchor: (
                        factory.composite_frame(forward, second, (0.0, 270.0),
                                                (second[0], second[9]), anchor),
                        factory.composite_house_cusps(forward, second, anchor)))
    for first, second in ((359.0, 1.0), (0.0, 180.0), (-1e-12, 180.0), (-5e-324, 0.0)):
        observe('place/' + repr((first, second)),
                lambda first=first, second=second: factory.place_on_composite_frame(
                    first, second, (0.0, 0.0, -5e-324, 1.0)))

    for offset in (0.0, 20.0, 180.0):
        for anchor in ('auto', 'ascendant', 'midheaven'):
            for active in (('Sun', 'Moon'), ('True_South_Lunar_Node',)):
                a, b = manual('First', 0.0, active), manual('Second', offset, active)
                observe('midpoint/' + repr((offset, anchor, active)),
                        lambda a=a, b=b, anchor=anchor: midpoint(a, b, house_anchor=anchor))
    for perspective in ('True Geocentric', 'Topocentric', 'Heliocentric'):
        a = manual('First', 0.0, perspective=perspective)
        b = manual('Second', 20.0, perspective=perspective)
        observe('perspective/' + perspective, lambda a=a, b=b: midpoint(a, b))
    for reverse in (False, True):
        a, b = manual('First', 0.0), manual('Second', 20.0, reverse=reverse)
        observe('ring/' + str(reverse), lambda a=a, b=b: midpoint(a, b))

    def mutated():
        a, b = manual('First', 0.0), manual('Second', 20.0)
        instance = CompositeSubjectFactory(a, b)
        before = instance.get_midpoint_composite_subject_model()
        a.sun.abs_pos = 75.0
        instance.name = 'Mutable composite'
        instance.active_points = ['Sun', 'Moon', 'Mercury']
        after = instance.get_midpoint_composite_subject_model()
        return before, after, after.first_subject is a, instance['name'], instance == copy.copy(instance)
    observe('mutable/public-state', mutated)
    def subclass_copy():
        class Derived(CompositeSubjectFactory):
            pass
        first, second = manual('First', 0.0), manual('Second', 20.0)
        original = Derived(first, second, house_anchor='midheaven')
        copied = copy.copy(original)
        return (type(copied) is CompositeSubjectFactory, copied == original,
                copied.first_subject is first, copied.second_subject is second,
                copied.house_anchor)
    observe('copy/public-subclass', subclass_copy)
    for key, value in [('zodiac_type', 'Sidereal'), ('sidereal_mode', 'LAHIRI'),
                       ('houses_system_identifier', 'W'), ('houses_system_name', 'Other'),
                       ('perspective_type', 'Heliocentric'), ('active_points', [])]:
        a, b = manual('First', 0.0), manual('Second', 20.0)
        setattr(b, key, value)
        observe('error/' + key, lambda a=a, b=b: CompositeSubjectFactory(a, b))
    observe('error/anchor', lambda: CompositeSubjectFactory(None, None, house_anchor='bad'))
    observe('error/parent', lambda: CompositeSubjectFactory(None, manual('Second', 20.0)))

    ephe = importlib.import_module('kerykeion.ephemeris_backend.backend').ephe
    forward, reverse = ephe.julday, ephe.revjul
    class NativeCalendarProvider(SubjectEphe):
        def julday(self, *args):
            return forward(*args)
        def revjul(self, *args):
            return reverse(*args)
    with subject_provider(NativeCalendarProvider()):
        first, second = manual('First', 0.0), manual('Second', 20.0)
        first.julian_day = second.julian_day = 1721424.0
        first.lng = second.lng = 0.0
        observe('davison/CE-boundary', lambda: CompositeSubjectFactory(first, second).get_davison_composite_subject_model())
    with subject_provider(SubjectEphe()):
        def natal(name, year, longitude, **options):
            return AstrologicalSubjectFactory.from_birth_data(
                name, year, 1, 3, 12, 30, seconds=17, city=name, nation='XX',
                lng=longitude, lat=41.9, tz_str='UTC', online=False,
                active_points=POINTS, **options)
        for year in (2000, 0, -550):
            a, b = natal('First', year, 12.5), natal('Second', year + 2 if year >= 1 else year, 13.0)
            def davison(a=a, b=b):
                instance = CompositeSubjectFactory(a, b)
                model = instance.get_davison_composite_subject_model()
                return model, model.first_subject is a, model.second_subject is b
            observe('davison/' + str(year), davison)
        a = natal('First', 2000, 12.5, calculate_dignities=True, calculate_local_space=True)
        b = natal('Second', 2002, 13.0, calculate_dignities=True, calculate_local_space=True)
        observe('davison/enrichment', lambda: CompositeSubjectFactory(a, b).get_davison_composite_subject_model())
        for cal in (None, 0, 1):
            observe('calendar/' + str(cal), lambda cal=cal: jd_to_ymd_hms(2451545.0, cal))
        ephe = importlib.import_module('kerykeion.ephemeris_backend.backend').ephe
        for hour in (0.5 / 3600.0, 23.99999999):
            for cal in (None, 0, 1):
                def rounded(hour=hour, cal=cal):
                    calls = []
                    def reverse(jd, flag):
                        calls.append([jd, flag])
                        return (2000, 12, 31, hour) if len(calls) == 1 else (2001, 1, 1, 0.0)
                    with patch.object(ephe, 'revjul', reverse):
                        fields = jd_to_ymd_hms(2451545.0, cal)
                    return fields, calls
                observe('calendar/round/' + repr((hour, cal)), rounded)
        def calendar_failure():
            marker = ValueError('supplied composite calendar failure')
            def reverse(*args):
                raise marker
            with patch.object(ephe, 'revjul', reverse):
                try:
                    jd_to_ymd_hms(2451545.0)
                except ValueError as error:
                    return qualified_exception_class(type(error)), error is marker
            raise AssertionError('calendar failure was swallowed')
        observe('calendar/error-identity', calendar_failure)
    return result


def scope_snapshot():
    """Exercise public scopes and declared Lot formulas without astronomical calls."""
    from kerykeion.astrological_subject import factory
    from kerykeion.ephemeris_backend import backend

    result = {}
    original = backend.ephe

    class Provider:
        def __init__(self, *, missing_reset=False, fail=None):
            self.missing_reset = missing_reset
            self.fail = fail
            self.path = None
            self.topo = None
            self.sidereal = None
            self.cleaned = 0

        def __getattr__(self, name):
            if name == 'reset_session':
                if self.missing_reset:
                    raise AttributeError(name)
                return self.cleanup
            return getattr(original, name)

        def set_ephe_path(self, value):
            if self.fail == 'path':
                raise ValueError('supplied path failure')
            self.path = str(value)

        def set_topo(self, *values):
            self.topo = list(values)

        def set_sid_mode(self, mode, *reference):
            self.sidereal = mode

        def cleanup(self):
            self.cleaned += 1
            if self.fail == 'cleanup':
                raise LookupError('supplied cleanup failure')

        def close(self):
            self.cleanup()

    scopes = [
        ('tropical', {}, False, None),
        ('true-geocentric', {'perspective_type': 'True Geocentric'}, False, None),
        ('topocentric', {'perspective_type': 'Topocentric'}, False, None),
        ('sidereal', {'zodiac_type': 'Sidereal', 'sidereal_mode': 'USER',
                      'custom_ayanamsa_t0': 2451545.0, 'custom_ayanamsa_ayan_t0': 23.0}, False, None),
        ('body-error', {}, False, 'body'),
        ('cleanup-error', {}, False, 'cleanup'),
        ('close-fallback', {}, True, None),
        ('path-error', {}, False, 'path'),
    ]
    for name, options, missing_reset, fail in scopes:
        supplied = Provider(missing_reset=missing_reset, fail=fail)
        body_error = ValueError('supplied body failure')
        outcome = {}
        with patch.object(backend, 'ephe', supplied), patch.object(factory, 'ephe', supplied):
            try:
                config = factory.ChartConfiguration(**options)
                with factory.ephemeris_context('synthetic/explicit-path', config, 12.5, 41.9, 123.0) as flags:
                    outcome['flags'] = flags
                    outcome['configured_topo'] = supplied.topo
                    outcome['sidereal'] = supplied.sidereal
                    if fail == 'body':
                        raise body_error
            except Exception as error:
                outcome['error'] = qualified_exception_class(type(error))
                outcome['body_identity'] = error is body_error
        outcome['path'] = supplied.path
        outcome['cleanup_count'] = supplied.cleaned
        result['scope/' + name] = outcome

    for name, definitions in factory.ARABIC_PARTS_CONFIG.items():
        for field in ('day_formula', 'night_formula', 'formula'):
            if field in definitions:
                result['formula/' + name + '/' + field] = definitions[field](12.5, 35.25, 90.0)
    return result


class PublicSubjectsDifferential(unittest.TestCase):
    def test_public_subject_scopes_match_reference(self):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        source_python = SOURCE_PYTHON
        outputs = run_children({
            'source': [str(source_python), '-B', str(Path(__file__).resolve()), '--scopes', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--scopes'],
        }, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
        source, candidate = [json.loads(outputs[name]) for name in ('source', 'candidate')]
        self.assertEqual(set(source), set(candidate))
        for case, expected in source.items():
            with self.subTest(case=case):
                self.assertEqual(expected, candidate[case])
        self.assertEqual(source['scope/topocentric']['configured_topo'], [12.5, 41.9, 123.0])
        self.assertEqual(source['scope/close-fallback']['cleanup_count'], 1)
        self.assertTrue(source['scope/body-error']['body_identity'])

    def test_public_composites_match_reference(self):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        source_python = SOURCE_PYTHON
        outputs = run_children({
            'source': [str(source_python), '-B', str(Path(__file__).resolve()), '--composite', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--composite'],
        }, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
        source, candidate = [json.loads(outputs[name]) for name in ('source', 'candidate')]
        self.assertEqual(set(source), set(candidate))
        for case, expected in source.items():
            with self.subTest(case=case):
                if not case.startswith('error/'):
                    self.assertIn('result', expected)
                self.assertTrue(expected == candidate[case], 'public composite result/error/log/field-set differs')

    def test_public_time_facade_matches_reference(self):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        source_python = SOURCE_PYTHON
        outputs = run_children({
            'source': [str(source_python), '-B', str(Path(__file__).resolve()), '--time', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--time'],
        }, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
        source, candidate = [json.loads(outputs[name]) for name in ('source', 'candidate')]
        self.assertEqual(set(source), set(candidate))
        for case, expected in source.items():
            with self.subTest(case=case):
                self.assertTrue(expected == candidate[case], 'public native clock/calendar result differs')

    def test_public_raw_facade_matches_reference(self):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        source_python = SOURCE_PYTHON
        outputs = run_children({
            'source': [str(source_python), '-B', str(Path(__file__).resolve()), '--facade', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--facade'],
        }, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
        source, candidate = [json.loads(outputs[name]) for name in ('source', 'candidate')]
        self.assertEqual(set(source), set(candidate))
        for case, expected in source.items():
            with self.subTest(case=case):
                self.assertTrue(expected == candidate[case], 'complete native tuple/flag result differs')

    def test_public_group_matches_reference(self):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        source_python = SOURCE_PYTHON
        outputs = run_children({
            'source': [str(source_python), '-B', str(Path(__file__).resolve()), '--snapshot', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--snapshot'],
        }, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
        source, candidate = [json.loads(outputs[name]) for name in ('source', 'candidate')]
        self.assertEqual(set(source), set(candidate))
        for case in ['birth/ordinary', 'birth/bce', 'birth/year-zero',
                     'iso/2000-01-03T12:34:17Z/UTC', 'relocate/ordinary',
                     'relocate/bce', 'relocate/bce-named-zone', 'relocate/dignities',
                     'relocate/local-space', 'relocate/stored-gauquelin', 'relocate/fold-first',
                     'relocate/fold-second', 'relocate/previous-day']:
            self.assertIn('result', source[case], case)
        self.assertEqual(source['iso/2023-13-01/UTC'], {
            'error': 'kerykeion.schemas.exceptions.KerykeionException', 'warnings': [], 'logs': [],
        })
        for case, outcome in source.items():
            with self.subTest(case=case):
                self.assertEqual(outcome, candidate[case])
        for case in ('current/UTC', 'current/Europe/Rome', 'current/America/New_York'):
            for output in (source, candidate):
                self.assertTrue(output[case]['result']['bounded'])
                self.assertTrue(output[case]['result']['same_instant'])
                self.assertTrue(output[case]['result']['calendar_consistent'])
        traces = run_children({
            'source': [str(source_python), '-B', str(Path(__file__).resolve()), '--trace', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--trace'],
        }, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
        source_trace, candidate_trace = [json.loads(traces[name]) for name in ('source', 'candidate')]
        self.assertEqual(source_trace, candidate_trace)
        # Source starts a trace only for LibEphemeris. Keep each engine's
        # explicit callback contract as well as the complete paired snapshot.
        expected_events = (['start', ['body', True, True], 'end']
                           if real_backend() == 'libephemeris'
                           else [['body', False, False]])
        self.assertEqual(source_trace['trace/(False, False, False)']['events'],
                         expected_events)
        self.assertTrue(all(value['inactive_after'] for value in source_trace.values()))


class LibPublicSubjectsDifferential(PublicSubjectsDifferential):
    def test_public_time_facade_matches_reference(self):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        outputs = run_children({
            'source': [str(SOURCE_PYTHON), '-B', str(Path(__file__).resolve()), '--time-lib', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--time-lib'],
        }, dict(os.environ, KERYKEION_BACKEND='libephemeris',
                KERYKEION_TEST_BACKEND='libephemeris'), parallel=False)
        expected, actual = [json.loads(outputs[name]) for name in ('source', 'candidate')]
        self.assertEqual(set(expected), set(actual))

        def same(left, right):
            if type(left) is not type(right):
                return False
            if isinstance(left, float):
                return left.hex() == right.hex()
            if isinstance(left, list):
                return len(left) == len(right) and all(same(a, b) for a, b in zip(left, right))
            return left == right

        for case in expected:
            with self.subTest(case=case):
                self.assertTrue(same(expected[case], actual[case]),
                                'selected-Lib public time outcome/signature differs: ' + case)


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] in ('--snapshot', '--trace', '--facade', '--composite', '--time', '--time-lib', '--scopes'):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import verify_source
        if len(sys.argv) > 2:
            verify_source(Path(sys.argv[2]), SOURCE_REPOSITORY)
            sys.path.insert(0, sys.argv[2])
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion
            if len(sys.argv) == 2:
                from installed_differential import snapshot_package_root
                assert Path(kerykeion.__file__).resolve().is_relative_to(snapshot_package_root(ROOT))
            value = (scope_snapshot() if sys.argv[1] == '--scopes' else
                     lib_time_facade_snapshot() if sys.argv[1] == '--time-lib' else
                     time_facade_snapshot() if sys.argv[1] == '--time' else
                     composite_snapshot() if sys.argv[1] == '--composite' else
                     trace_snapshot() if sys.argv[1] == '--trace' else
                     facade_snapshot() if sys.argv[1] == '--facade' else snapshot())
        if len(sys.argv) > 2:
            verify_source(Path(sys.argv[2]), SOURCE_REPOSITORY)
        print(json.dumps(value, ensure_ascii=False))
    else:
        unittest.main()
