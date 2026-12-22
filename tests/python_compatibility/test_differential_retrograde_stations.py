"""Public stations and retrograde periods with the same synthetic ephemeris."""

from __future__ import annotations

import contextlib
import dataclasses
import json
import logging
import os
import sys
import unittest
import warnings
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from installed_differential import installed_observations
from compatibility_paths import real_backend, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT


from test_differential_moon_phase_details import (
    BASE, ROOT, EventEphe, normalized, print_snapshot, synthetic,
)


class StationEphe(EventEphe):
    """Polynomial longitude has retrograde and direct roots at days two/four."""

    def __init__(self, **options):
        super().__init__(**options)
        self.call_trace = []

    def calc_ut(self, jd, body, flags=2):
        self.call_trace.append([body, flags])
        self.calculations += 1
        if self.fail:
            raise RuntimeError('synthetic station unavailable')
        t = jd - BASE
        longitude = (body * 40.0 + t ** 3 / 3 - 3 * t ** 2 + 8 * t) % 360
        speed = 1.0 if self.missing else (t - 2) * (t - 4)
        if flags & self.FLG_SIDEREAL:
            longitude = (longitude - 24.0) % 360
        return (longitude, 0.0, 1.25, speed, 0.0, 0.0), flags


def snapshot():
    from kerykeion.retrograde_stations.factory import RetrogradeStationFactory as Factory

    result = {}

    def observe(label, invoke, *, fail=False, missing=False, trace=False):
        provider = StationEphe(fail=fail, missing=missing)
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
                elif isinstance(value, list):
                    value = [dataclasses.asdict(item) if dataclasses.is_dataclass(item) else item for item in value]
                value = {'result': normalized(value)}
            except Exception as error:
                value = {'error': qualified_exception_class(type(error))}
            value['warnings'] = [[type(item.message).__name__, str(item.message)] for item in caught]
            value['logs'] = logs
        if trace:
            value['calls'] = provider.call_trace
        result[label] = value

    for periods in [False, True]:
        method = Factory.retrograde_periods_from_julian_day if periods else Factory.from_julian_day
        iso_method = Factory.retrograde_periods_from_iso_range if periods else Factory.from_iso_range
        for start, end in [(BASE, BASE + 6), (BASE + 2.5, BASE + 3.5),
                           (BASE + 2, BASE + 4), (BASE, BASE), (BASE + 1, BASE)]:
            observe('julian/' + repr((periods, start, end)), lambda method=method, start=start, end=end:
                    method(start, end, ['Mercury', 'Venus', 'Mercury']))
        observe('iso/' + str(periods), lambda method=iso_method:
                method('2000-01-01', '2000-01-07', ['Mercury']))
        observe('iso/offset/' + str(periods), lambda method=iso_method:
                method('2000-01-01T01:00:00+01:00', '2000-01-07T00:00:00Z', ['Mercury']))
        observe('no-event/' + str(periods), lambda method=method:
                method(BASE, BASE + 6, ['Mercury']), missing=True)
        observe('provider/failure/' + str(periods), lambda method=method:
                method(BASE, BASE + 6, ['Mercury']), fail=True)
        observe('sidereal/' + str(periods), lambda method=method:
                method(BASE, BASE + 6, ['Mercury'], 'Sidereal', 'LAHIRI'))
        for zodiac, mode in [('Tropical', None), ('Sidereal', 'LAHIRI')]:
            observe('projection/' + str(periods) + '/' + zodiac,
                    lambda method=iso_method, zodiac=zodiac, mode=mode:
                    method('2000-01-01', '2000-01-03', ['Mercury'], zodiac, mode),
                    trace=True)
        observe('empty-planets/' + str(periods), lambda method=method:
                method(BASE, BASE + 6, []))
        observe('default-planets/' + str(periods), lambda method=method:
                method(BASE, BASE + 6))
        observe('invalid/iso/' + str(periods), lambda method=iso_method:
                method('bad-date', '2000-01-07', ['Mercury']))
    for zodiac, mode in [('Bad', None), ('Sidereal', None), ('Sidereal', 'USER'), ('Sidereal', 'BAD')]:
        observe('invalid/zodiac/' + repr((zodiac, mode)), lambda zodiac=zodiac, mode=mode:
                Factory.from_julian_day(BASE, BASE + 6, ['Mercury'], zodiac, mode))
    observe('invalid/planet', lambda: Factory.from_julian_day(BASE, BASE + 6, ['Moon', 'Unknown']))
    return result


class StationDifferential(unittest.TestCase):
    def test_public_group_matches_reference(self):
        observed = installed_observations(self, Path(__file__))
        if observed is None:
            sys.path.insert(0, str(ROOT))
            from tools.rust_core.differential import run_children, verify_source

            file = str(Path(__file__).resolve())
            commands = {
                "source": [str(SOURCE_PYTHON), "-I", "-B", file, "--snapshot", str(SOURCE_ROOT)],
                "candidate": [sys.executable, "-I", "-B", file, "--snapshot"],
            }
            verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)
            outputs = run_children(commands, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
            verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)
            observed = [json.loads(outputs[name]) for name in ("source", "candidate")]
        source, candidate = observed
        self.assertEqual(set(source), set(candidate))
        for case in source:
            with self.subTest(case=case):
                self.assertEqual(source[case], candidate[case])
                if case.startswith('projection/'):
                    calls = source[case]['calls']
                    self.assertTrue(calls)
                    self.assertEqual({body for body, _ in calls}, {2})
                    flags = {mask for _, mask in calls}
                    speed_flags = StationEphe.FLG_SWIEPH | StationEphe.FLG_SPEED
                    expected_flags = {speed_flags}
                    if case.endswith('/Sidereal'):
                        expected_flags.add(speed_flags | StationEphe.FLG_SIDEREAL)
                    self.assertEqual(flags, expected_flags)


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] == '--snapshot':
        print_snapshot(snapshot)
    else:
        unittest.main()
