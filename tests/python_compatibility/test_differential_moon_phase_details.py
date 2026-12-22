"""Public lunar details against 6.0.3 with identical nonastronomical ephe.

Run in the lane's current development environment. Source and candidate execute
in independent children; no actual position/event calculation is requested.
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
from datetime import datetime, timedelta, timezone
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class

from compatibility_paths import EPHE_DIR
from installed_differential import differential

ROOT = Path(__file__).resolve().parents[2]
EPOCH = datetime(2000, 1, 1, tzinfo=timezone.utc)
BASE = 2451544.5


class EventEphe:
    """Fixed synthetic positions and next-event tuples, never real astronomy."""

    SUN, MOON = 0, 1
    FLG_SWIEPH, FLG_SPEED, FLG_EQUATORIAL = 2, 256, 2048
    FLG_SIDEREAL, GREG_CAL = 65536, 1
    CALC_RISE, CALC_SET, CALC_MTRANSIT = 1, 2, 4
    SE_CALC_RISE, SE_CALC_SET, SE_CALC_MTRANSIT = 1, 2, 4
    ECL_TOTAL, ECL_ANNULAR, ECL_PARTIAL, ECL_ANNULAR_TOTAL, ECL_PENUMBRAL = 4, 8, 16, 32, 64
    SE_ECL_TOTAL, SE_ECL_ANNULAR, SE_ECL_PARTIAL = 4, 8, 16
    SE_ECL_ANNULAR_TOTAL, SE_ECL_PENUMBRAL = 32, 64
    AUNIT = 149597870.7
    Error = RuntimeError

    def __init__(self, *, missing=False, fail=False, declination=0.0):
        self.missing, self.fail, self.declination = missing, fail, declination
        self.calculations = 0

    def julday(self, year, month, day, hour=0.0, calendar=1):
        moment = datetime(year, month, day, tzinfo=timezone.utc) + timedelta(hours=hour)
        return BASE + (moment - EPOCH).total_seconds() / 86400

    def revjul(self, jd, calendar=1):
        moment = EPOCH + timedelta(days=jd - BASE)
        hour = moment.hour + moment.minute / 60 + moment.second / 3600 + moment.microsecond / 3600000000
        return moment.year, moment.month, moment.day, hour

    def calc_ut(self, jd, body, flags=2):
        self.calculations += 1
        if self.fail:
            raise RuntimeError('synthetic position unavailable')
        longitude = ((jd - BASE) * 12.0) % 360 if body == self.MOON and not self.missing else 0.0
        if flags & self.FLG_EQUATORIAL:
            longitude = 0.0
        declination = self.declination if flags & self.FLG_EQUATORIAL else 0.0
        return (longitude, declination, 1.25, 12.0 if body else 0.0, 0.0, 0.0), flags

    def rise_trans(self, jd, body, mask, geopos, **_kwargs):
        self.calculations += 1
        if self.fail:
            raise RuntimeError('synthetic event unavailable')
        if self.missing or abs(geopos[1]) > 66:
            return -2, (0.0,) * 10
        offset = 0.25 if mask & self.CALC_RISE else 0.75 if mask & self.CALC_SET else 0.5
        event = math.floor(jd - BASE) + BASE + offset
        if event < jd:
            event += 1
        return 0, (event,) + (0.0,) * 9

    def sol_eclipse_when_glob(self, jd, flags):
        self.calculations += 1
        if self.fail:
            raise RuntimeError('synthetic eclipse unavailable')
        return (0, ()) if self.missing else (self.ECL_TOTAL, (jd + 20.0,) + (0.0,) * 9)

    def lun_eclipse_when(self, jd, flags):
        self.calculations += 1
        if self.fail:
            raise RuntimeError('synthetic eclipse unavailable')
        return (0, ()) if self.missing else (self.ECL_PARTIAL, (jd + 10.0,) + (0.0,) * 9)


def normalized(value):
    """Keep public serialized fields, container ordering and primitive values."""
    if hasattr(type(value), 'model_fields'):
        return {'model': type(value).__module__ + '.' + type(value).__qualname__,
                'fields': {name: normalized(getattr(value, name)) for name in type(value).model_fields},
                'fields_set': sorted(value.model_fields_set)}
    if isinstance(value, dict):
        return {name: normalized(item) for name, item in value.items()}
    if isinstance(value, (list, tuple)):
        return [normalized(item) for item in value]
    if isinstance(value, datetime):
        return value.isoformat()
    if isinstance(value, timedelta):
        return value.total_seconds()
    return value


@contextlib.contextmanager
def synthetic(provider):
    """Patch supported raw operations; retain the real shared session owner."""
    backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
    with contextlib.ExitStack() as stack:
        for name in ('julday', 'revjul', 'calc_ut', 'rise_trans',
                     'sol_eclipse_when_glob', 'lun_eclipse_when'):
            stack.enter_context(patch.object(backend.ephe, name, getattr(provider, name)))
        yield


def snapshot():
    from kerykeion.moon_phase_details import factory, utils
    from kerykeion.schemas.models import AstrologicalSubjectModel, KerykeionPointModel, LunarPhaseModel

    result = {}

    def observe(label, invoke, *, missing=False, fail=False):
        provider = EventEphe(missing=missing, fail=fail)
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
                value = {'result': normalized(invoke())}
            except Exception as error:
                value = {'error': qualified_exception_class(type(error))}
            value['warnings'] = [[type(item.message).__name__, str(item.message)] for item in caught]
            value['logs'] = logs
        result[label] = value

    for value in ['2000-01-01T00:00:00Z', '2000-01-01T01:00:00+01:00', '2000-01-01T00:00:00', '', None, 'not-a-date']:
        observe('parse/' + repr(value), lambda value=value: utils.safe_parse_iso_datetime(value))
    for flag in [0, 4, 8, 16, 32, 64, 4 | 16]:
        observe('solar-kind/' + str(flag), lambda flag=flag: utils.describe_solar_eclipse_type(flag))
        observe('lunar-kind/' + str(flag), lambda flag=flag: utils.describe_lunar_eclipse_type(flag))
    for jd in [BASE, 2451545.0, -1000.0, 2440587.5]:
        observe('gmst/' + str(jd), lambda jd=jd: utils.greenwich_mean_sidereal_time(jd))
    for ra, dec, lat, lon in [(0.0, 0.0, 0.0, 0.0), (360.0, 0.0, 0.0, 0.0), (15.0, 20.0, 45.0, 12.5)]:
        observe('horizontal/' + repr((ra, dec, lat, lon)),
                lambda ra=ra, dec=dec, lat=lat, lon=lon: utils.equatorial_to_horizontal(ra, dec, BASE, lat, lon))
    observe('configuration/path', utils.configure_ephemeris_path)
    def eclipse_error(operation, public):
        backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
        with patch.object(backend.ephe, operation, side_effect=IndexError('owned eclipse failure')):
            return public(BASE)
    for operation, public in [('sol_eclipse_when_glob', utils.compute_next_solar_eclipse_jd),
                              ('lun_eclipse_when', utils.compute_next_lunar_eclipse_jd)]:
        observe('eclipse-error/' + operation,
                lambda operation=operation, public=public: eclipse_error(operation, public))
    for state in ['ordinary', 'missing', 'failure']:
        kwargs = {'missing': state == 'missing', 'fail': state == 'failure'}
        for name, args in [('compute_next_solar_eclipse_jd', (BASE,)),
                           ('compute_next_lunar_eclipse_jd', (BASE,)),
                           ('compute_rise_set_ephe', (BASE, 0.0, 0.0, 1)),
                           ('compute_sun_rise_set_ephe', (BASE, 0.0, 0.0)),
                           ('compute_sun_transit_ephe', (BASE, 0.0, 0.0)),
                           ('compute_sun_position', (BASE, 0.0, 0.0))]:
            observe(state + '/' + name, lambda name=name, args=args: getattr(utils, name)(*args), **kwargs)
    for angle, forward in [(0.0, True), (360.0, True), (180.0, True), (90.0, False)]:
        observe('phase/' + repr((angle, forward)), lambda angle=angle, forward=forward:
                utils.compute_lunar_phase_jd(BASE + 2, angle, forward))
    observe('phase/no-event', lambda: utils.compute_lunar_phase_jd(BASE + 2, 180.0), missing=True)
    for no_phase, latitude, tz in [(False, 0.0, 'UTC'), (True, 0.0, 'UTC'), (False, 80.0, 'Europe/Oslo')]:
        lunar = None if no_phase else LunarPhaseModel.model_construct(
            degrees_between_s_m=90.0, moon_phase_name='First Quarter', moon_emoji='🌗')
        subject = AstrologicalSubjectModel.model_construct(
            name='Manual', iso_formatted_utc_datetime='2000-01-03T00:00:00+00:00',
            iso_formatted_local_datetime='2000-01-03T00:00:00+00:00',
            lat=latitude, lng=0.0, tz_str=tz, lunar_phase=lunar,
            sun=KerykeionPointModel.model_construct(sign='Ari'),
            moon=KerykeionPointModel.model_construct(sign='Can'))
        observe('overview/' + repr((no_phase, latitude, tz)),
                lambda subject=subject: factory.MoonPhaseDetailsFactory.from_subject(
                    subject, using_default_location=True, location_precision=3))
    def manual(degrees=90.0,clock='2000-01-03T00:00:00+00:00',missing_point=None):
        lunar=LunarPhaseModel.model_construct(degrees_between_s_m=degrees,moon_phase_name='First Quarter',moon_emoji='🌗')
        subject=AstrologicalSubjectModel.model_construct(name='Manual',iso_formatted_utc_datetime=clock,iso_formatted_local_datetime=clock,lat=0.0,lng=0.0,tz_str='UTC',lunar_phase=lunar,sun=KerykeionPointModel.model_construct(sign='Ari'),moon=KerykeionPointModel.model_construct(sign='Can'))
        if missing_point is not None:setattr(subject,missing_point,None)
        return subject
    for degrees in (0.0,22.5,45.0,90.0,180.0,270.0,359.9):
        observe('metrics/'+str(degrees),lambda degrees=degrees:factory.MoonPhaseDetailsFactory.from_subject(manual(degrees)))
    for clock in ('2000-01-03T12:00:00+00:00','2000-01-03T18:00:00+00:00'):
        observe('rounding/'+clock,lambda clock=clock:factory.MoonPhaseDetailsFactory.from_subject(manual(clock=clock)))
    for missing_point in ('sun','moon'):
        observe('missing-point/'+missing_point,lambda missing_point=missing_point:factory.MoonPhaseDetailsFactory.from_subject(manual(missing_point=missing_point)))
    def month_config():
        with patch.object(factory,'SYNODIC_MONTH_DAYS',30.0):return factory.MoonPhaseDetailsFactory.from_subject(manual())
    observe('settings/synodic-month',month_config,missing=True)
    def au_config():
        with patch.object(utils,'AU_KM',150000000.):return factory.MoonPhaseDetailsFactory.from_subject(manual())
    observe('settings/au',au_config)
    def flags_config():
        with patch.object(utils,'ECL_TOTAL',128):return factory.MoonPhaseDetailsFactory.from_subject(manual())
    observe('settings/eclipse-flags',flags_config)
    return result


def compare_snapshot(test, file):
    """Select the same site path for both synthetic application snapshots."""
    with patch.dict(os.environ, KERYKEION_EPHE_PATH=EPHE_DIR, SWISSEPH_EPHE_DIR=EPHE_DIR):
        differential(test, file)


def print_snapshot(capture):
    """Use the explicitly selected Source, checkout or admitted installed package."""
    library = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else ROOT / "python"
    sys.path.insert(0, str(library))
    with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
        import kerykeion

        assert Path(kerykeion.__file__).resolve().is_relative_to(library)
        value = capture()
    print(json.dumps(value, ensure_ascii=False))


class MoonPhaseDetailsDifferential(unittest.TestCase):
    def test_public_group_matches_reference(self):
        compare_snapshot(self, Path(__file__))


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--snapshot":
        print_snapshot(snapshot)
    else:
        unittest.main()
