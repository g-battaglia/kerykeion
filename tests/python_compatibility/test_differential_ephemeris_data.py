"""Public ephemeris series against 6.0.3 using identical synthetic raw data."""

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
from datetime import datetime, timedelta, timezone
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import real_backend, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT


from test_differential_moon_phase_details import (
    ROOT, EventEphe, normalized, synthetic,
)


class SeriesEphe(EventEphe):
    """Equal houses and fixed obliquity supplement the shared synthetic positions."""

    def houses_ex2(self, *args, **kwargs):
        self.calculations += 1
        return (tuple(i * 30.0 for i in range(12)),
                (0.0, 270.0, 0.0, 180.0, 0.0, 0.0, 0.0, 0.0),
                (1.0,) * 12, (1.0,) * 8)

    def azalt(self, *args):
        if self.fail:
            raise RuntimeError('synthetic position unavailable')
        return 0.0, 5.0, 5.0

    def sun_altitude(self, *args):
        if self.fail:
            raise RuntimeError('synthetic position unavailable')
        return 5.0

    def get_ayanamsa_ut(self, *args):
        return 24.0

    def get_ayanamsa_ex_ut(self, *args):
        return 2, 24.0


@contextlib.contextmanager
def series_provider(provider):
    with contextlib.ExitStack() as cleanup, synthetic(provider):
        ephe = importlib.import_module('kerykeion.ephemeris_backend.backend').ephe
        for name in ('houses_ex2', 'get_ayanamsa_ut', 'get_ayanamsa_ex_ut', 'azalt', 'sun_altitude'):
            cleanup.enter_context(patch.object(ephe, name, getattr(provider, name), create=True))
        yield


def snapshot():
    from kerykeion.ephemeris_data.factory import EphemerisDataFactory as Factory

    result = {}

    def observe(label, invoke, **state):
        logs = []

        class Capture(logging.Handler):
            def emit(self, record):
                if record.levelno >= logging.WARNING:
                    logs.append([record.levelname, record.getMessage()])
                elif record.name == 'kerykeion.utilities' and record.levelno == logging.INFO:
                    logs.append([record.name, record.levelname, record.getMessage()])

        handler = Capture()
        logger = logging.getLogger('kerykeion')
        clock_logger = logging.getLogger('kerykeion.utilities')
        prior_level = clock_logger.level
        clock_logger.setLevel(logging.INFO)
        logger.addHandler(handler)
        with contextlib.ExitStack() as cleanup, series_provider(SeriesEphe(**state)), warnings.catch_warnings(record=True) as caught:
            cleanup.callback(logger.removeHandler, handler)
            cleanup.callback(clock_logger.setLevel, prior_level)
            warnings.simplefilter('always')
            try:
                value = {'result': normalized(invoke())}
            except Exception as error:
                value = {'error': qualified_exception_class(type(error))}
            value['warnings'] = [[type(item.message).__name__, str(item.message)] for item in caught]
            value['logs'] = logs
        result[label] = value

    start = datetime(2000, 1, 1)
    def make(end=None, **kwargs):
        return Factory(start, start + timedelta(days=1) if end is None else end,
                       active_points=['Sun', 'Moon'], **kwargs)
    def setup(**kwargs):
        instance = make(**kwargs)
        return {'dates': normalized(instance.dates_list), 'step_type': instance.step_type,
                'step': instance.step, 'zodiac_type': instance.zodiac_type}
    for step_type, end in [('days', start + timedelta(days=2)), ('hours', start + timedelta(hours=2)),
                            ('minutes', start + timedelta(minutes=2))]:
        observe('constructor/' + step_type, lambda step_type=step_type, end=end: setup(end=end, step_type=step_type))
    for method, options in [('get_ephemeris_data', {}), ('get_ephemeris_data', {'as_model': True}),
                             ('get_ephemeris_data_as_astrological_subjects', {}),
                             ('get_ephemeris_data_as_astrological_subjects', {'as_model': True})]:
        observe(method + '/' + repr(options), lambda method=method, options=options:
                getattr(make(), method)(**options))
    observe('sidereal', lambda: make(zodiac_type='Sidereal', sidereal_mode='LAHIRI').get_ephemeris_data())
    for options in [{'step_type': 'bad'}, {'step': 0}, {'step': -1}, {'max_days': 1},
                    {'end': start - timedelta(days=1)}, {'tz_str': 'bad/zone'}]:
        observe('invalid/' + repr(options), lambda options=options: setup(**options))
    observe('provider/failure', lambda: make().get_ephemeris_data(), fail=True)

    def local_series(kind, start, end, changed_zone=None, *, is_dst=False):
        instance = Factory(start, end, step_type=kind, tz_str='Europe/Rome',
                           lat=41.9, lng=12.5, active_points=['Sun', 'Moon'], is_dst=is_dst)
        dates = normalized(instance.dates_list)
        if changed_zone is not None:
            instance.tz_str = changed_zone
        return {'dates': dates, 'is_dst': instance.is_dst, 'subjects': normalized(
            instance.get_ephemeris_data_as_astrological_subjects())}
    observe('timezone/daily-spring', lambda: local_series(
        'days', datetime(2024, 3, 30, 12), datetime(2024, 4, 1, 12)))
    observe('timezone/hourly-fold', lambda: local_series(
        'hours', datetime(2024, 10, 27, 1), datetime(2024, 10, 27, 3)))
    observe('timezone/mutated-factory', lambda: local_series(
        'days', datetime(2024, 3, 30, 12), datetime(2024, 4, 1, 12), 'America/New_York'))
    for kind in ('days', 'hours', 'minutes'):
        for label, wall in (
            ('ordinary', datetime(2024, 1, 1, 12)),
            ('gap', datetime(2024, 3, 31, 2, 30)),
            ('fold', datetime(2024, 10, 27, 2, 30)),
            ('aware', datetime(2024, 10, 27, 1, 30, tzinfo=timezone.utc)),
        ):
            observe(f'timezone/explicit-null/{kind}/{label}',
                    lambda kind=kind, wall=wall: local_series(kind, wall, wall, is_dst=None))

    historical = datetime(1883, 11, 18, 12, 0, 0, 123456)
    for kind in ('days', 'hours', 'minutes'):
        observe(f'timezone/explicit-null/{kind}/pre-1902', lambda kind=kind: Factory(
            historical, historical, step_type=kind, tz_str='America/New_York',
            lat=40.7128, lng=-74.006, is_dst=None,
        ).dates_list)
    observe('timezone/explicit-null/subsecond-fold', lambda: local_series(
        'days', datetime(2024, 10, 27, 2, 30, 0, 123456),
        datetime(2024, 10, 27, 2, 30, 0, 123456), is_dst=None))
    observe('timezone/explicit-null/end-fold-beyond-stride', lambda: Factory(
        datetime(2024, 10, 26, 12), datetime(2024, 10, 27, 2, 30),
        step_type='days', step=2, tz_str='Europe/Rome', is_dst=None,
    ).dates_list)

    def replaced_dates(as_model):
        instance = make()
        instance.dates_list = [
            datetime(2000, 1, 1, 3, 4, 5, tzinfo=timezone(timedelta(hours=3))),
            datetime(2000, 1, 2, 3, 4, 5),
        ]
        return instance.get_ephemeris_data(as_model)
    for as_model in (False, True):
        observe('dates/public-list/' + str(as_model),
                lambda as_model=as_model: replaced_dates(as_model))
    def replaced_date_null_choice(wall, tz_str='Europe/Rome'):
        instance = make(tz_str=tz_str)
        instance.is_dst = None
        instance.dates_list = [wall]
        return instance.get_ephemeris_data(as_model=True)
    for label, wall in (
        ('ordinary', datetime(2024, 1, 1, 12)),
        ('fold', datetime(2024, 10, 27, 2, 30)),
    ):
        observe(f'dates/public-null-choice/{label}',
                lambda wall=wall: replaced_date_null_choice(wall))
    observe('dates/public-null-choice/pre-1902',
            lambda: replaced_date_null_choice(historical, 'America/New_York'))
    for options in ({'max_days': 0}, {'max_days': -1},
                    {'step_type': 'bad', 'tz_str': 'bad/zone'}):
        observe('limits/' + repr(options), lambda options=options: setup(**options))
    return result


class EphemerisDataDifferential(unittest.TestCase):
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
        for case in ['constructor/days', 'get_ephemeris_data/{}', 'get_ephemeris_data_as_astrological_subjects/{}',
                     'timezone/daily-spring', 'timezone/hourly-fold', 'timezone/mutated-factory',
                     'timezone/explicit-null/days/ordinary', 'timezone/explicit-null/hours/aware',
                     'dates/public-null-choice/ordinary', 'dates/public-list/False',
                     'dates/public-list/True', "limits/{'max_days': 0}"]:
            self.assertIn('result', source[case], case)
        expected_notices = {
            'timezone/explicit-null/days/pre-1902': 3,
            'timezone/explicit-null/hours/pre-1902': 2,
            'timezone/explicit-null/minutes/pre-1902': 2,
            'dates/public-null-choice/pre-1902': 1,
        }
        for label, count in expected_notices.items():
            case = source[label]
            self.assertIn('result', case)
            if label.startswith('timezone/'):
                self.assertEqual(case['result'], ['1883-11-18T16:56:01.123456+00:00'])
            self.assertEqual(case['logs'], [[
                'kerykeion.utilities', 'INFO',
                '1883-11-18T12:00:00.123456 falls on a pre-1902 change of civil time in '
                'America/New_York; resolved to the offset in force before it (-1 day, 19:03:58).',
            ]] * count)
        for label in ('subsecond-fold', 'end-fold-beyond-stride'):
            self.assertEqual(source[f'timezone/explicit-null/{label}']['error'],
                             'kerykeion.schemas.exceptions.KerykeionException')
        for case in source:
            with self.subTest(case=case):
                self.assertEqual(source[case], candidate[case])


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] == '--snapshot':
        sys.path.insert(0, str(ROOT))
        if len(sys.argv) > 2:
            from tools.rust_core.differential import verify_source
            root = Path(sys.argv[2])
            verify_source(root, SOURCE_REPOSITORY)
            sys.path.insert(0, str(root))
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion
            if len(sys.argv) == 2:
                from installed_differential import snapshot_package_root
                assert Path(kerykeion.__file__).resolve().is_relative_to(snapshot_package_root(ROOT))
            importlib.import_module('kerykeion.ephemeris_data.factory')
        print(json.dumps(snapshot(), ensure_ascii=False))
    else:
        unittest.main()
