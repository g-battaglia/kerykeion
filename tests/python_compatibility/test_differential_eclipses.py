"""Public eclipse searches against 6.0.3 using fixed synthetic raw events."""

from __future__ import annotations

import contextlib
import importlib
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
from installed_differential import installed_observations
from test_differential_moon_phase_details import print_snapshot
from compatibility_paths import real_backend, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT


from test_differential_moon_phase_details import (
    ROOT, EventEphe, normalized, synthetic,
)


class EclipseEphe(EventEphe):
    """Deterministic next eclipses with synthetic local and global metadata."""

    def __init__(self, *, kind=4, missing=False, fail=False):
        super().__init__(missing=missing, fail=fail)
        self.kind = kind

    def event(self, jd, offset):
        self.calculations += 1
        if self.fail:
            raise RuntimeError('synthetic eclipse unavailable')
        return self.kind, (0.0 if self.missing else jd + offset,) + (0.0,) * 9

    def sol_eclipse_when_glob(self, jd, *args):
        return self.event(jd, 20.0)

    def lun_eclipse_when(self, jd, *args):
        return self.event(jd, 10.0)

    def sol_eclipse_when_loc(self, jd, *args):
        flags, times = self.event(jd, 20.0)
        return flags, times, (1.1, 0.0, 0.9, 0.0, 0.0, 35.5)

    def lun_eclipse_when_loc(self, jd, *args):
        flags, times = self.event(jd, 10.0)
        return flags, times, (1.2, 2.3)

    def lun_eclipse_how(self, *args):
        return self.kind, (1.2, 2.3)

    def get_saros_number(self, jd, kind):
        return 100 if kind == 'solar' else 101

    def sol_eclipse_max_time(self, jd):
        return jd, 0.125

    def calc_solar_eclipse_duration(self, jd):
        return 2.5 if self.kind == 4 else 0.0


class StopEclipse(BaseException):
    """An extension can abort without an ordinary Exception wrapper."""


class CallbackEphe(EclipseEphe):
    def __init__(self, *, failure=None, **kwargs):
        super().__init__(**kwargs)
        self.failure = failure
        self.marker = None
        self.resets = 0
        self.calls = []

    def refuse(self, operation):
        self.calls.append(operation)
        categories = {'runtime': RuntimeError, 'value': ValueError, 'key': KeyError,
                      'index': IndexError, 'base': StopEclipse}
        if self.failure in categories and operation == 'solar-global':
            self.marker = categories[self.failure]('synthetic eclipse refusal')
            raise self.marker
        if self.failure == operation:
            self.marker = KeyError('synthetic ' + operation + ' refusal')
            raise self.marker

    def sol_eclipse_when_glob(self, jd, *args):
        self.refuse('solar-global')
        if self.failure == 'tuple':
            return ()
        if self.failure == 'contacts':
            return self.kind, ()
        return super().sol_eclipse_when_glob(jd, *args)

    def sol_eclipse_when_loc(self, jd, *args):
        self.refuse('solar-local')
        flags, contacts, attributes = super().sol_eclipse_when_loc(jd, *args)
        return flags, contacts, attributes[:1] if self.failure == 'short-attributes' else attributes

    def lun_eclipse_when(self, jd, *args):
        self.refuse('lunar-global')
        return super().lun_eclipse_when(jd, *args)

    def lun_eclipse_when_loc(self, jd, *args):
        self.refuse('lunar-local')
        flags, contacts, attributes = super().lun_eclipse_when_loc(jd, *args)
        return flags, contacts, attributes[:1] if self.failure == 'short-attributes' else attributes

    def lun_eclipse_how(self, *args):
        self.refuse('how')
        flags, attributes = super().lun_eclipse_how(*args)
        return flags, attributes[:1] if self.failure == 'short-how' else attributes

    def get_saros_number(self, jd, kind):
        self.refuse('saros')
        return -1 if self.failure == 'negative-saros' else super().get_saros_number(jd, kind)

    def sol_eclipse_max_time(self, jd):
        self.refuse('gamma')
        return super().sol_eclipse_max_time(jd)

    def calc_solar_eclipse_duration(self, jd):
        self.refuse('duration')
        return super().calc_solar_eclipse_duration(jd)

    def calc_ut(self, *args):
        self.refuse('position')
        return super().calc_ut(*args)

    def julday(self, *args):
        self.calls.append(['start-calendar-arity', len(args)])
        self.refuse('start-calendar')
        return super().julday(*args)

    def revjul(self, *args):
        self.refuse('calendar')
        return super().revjul(*args)

    def reset_session(self):
        self.resets += 1
        self.refuse('cleanup')


@contextlib.contextmanager
def eclipse_provider(provider):
    with contextlib.ExitStack() as cleanup, synthetic(provider):
        ephe = importlib.import_module('kerykeion.ephemeris_backend.backend').ephe
        for name in ('sol_eclipse_when_loc', 'lun_eclipse_when_loc', 'lun_eclipse_how',
                     'get_saros_number', 'sol_eclipse_max_time', 'calc_solar_eclipse_duration'):
            # Optional public backend extensions receive the same synthetic
            # implementation on each side, even if absent from that backend.
            cleanup.enter_context(patch.object(ephe, name, getattr(provider, name), create=True))
        yield


def snapshot():
    from kerykeion.eclipses.factory import EclipseFactory

    result = {}

    def observe(label, invoke, *, failure=None, **state):
        provider = CallbackEphe(failure=failure, **state)
        logs = []

        class Capture(logging.Handler):
            def emit(self, record):
                if record.levelno >= (logging.DEBUG if failure is not None else logging.WARNING):
                    logs.append([record.levelname, record.getMessage()])

        handler = Capture()
        logger = logging.getLogger('kerykeion')
        logger.addHandler(handler)
        previous_level = logger.level
        if failure is not None:
            logger.setLevel(logging.DEBUG)
        with contextlib.ExitStack() as cleanup, eclipse_provider(provider), warnings.catch_warnings(record=True) as caught:
            cleanup.callback(logger.removeHandler, handler)
            cleanup.callback(logger.setLevel, previous_level)
            if failure is not None:
                backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
                cleanup.enter_context(patch.object(backend.ephe, 'reset_session', provider.reset_session, create=True))
            warnings.simplefilter('always')
            try:
                value = {'result': normalized(invoke())}
            except BaseException as error:
                value = {'error': qualified_exception_class(type(error))}
            if failure is not None:
                value['cleanup_count'] = provider.resets
                value['calls'] = provider.calls
            value['warnings'] = [[type(item.message).__name__, str(item.message)] for item in caught]
            value['logs'] = logs
        result[label] = value

    for kind in [0, 4, 8, 16, 32, 64]:
        for local in [False, True]:
            observe('kind/' + repr((kind, local)), lambda local=local:
                    EclipseFactory.search_from_location(41.0, 12.0, start_year=2000, count=2)
                    if local else EclipseFactory.search_global(start_year=2000, count=2), kind=kind)
    for local in [False, True]:
        for state in ['missing', 'failure']:
            observe(state + '/' + str(local), lambda local=local:
                    EclipseFactory.search_from_location(80.0, -180.0, start_year=2000, count=1)
                    if local else EclipseFactory.search_global(start_year=2000, count=1),
                    missing=state == 'missing', fail=state == 'failure')
        observe('sidereal/' + str(local), lambda local=local:
                EclipseFactory.search_from_location(-90.0, 180.0, 2000, 1, 'Sidereal', 'LAHIRI')
                if local else EclipseFactory.search_global(2000, 1, 'Sidereal', 'LAHIRI'))
        observe('empty/default-year/' + str(local), lambda local=local:
                EclipseFactory.search_from_location(0.0, 0.0, count=0)
                if local else EclipseFactory.search_global(count=0))
    for count in [-1, 1001]:
        observe('invalid/count/' + str(count), lambda count=count:
                EclipseFactory.search_global(start_year=2000, count=count))
    for lat, lon in [(91.0, 0.0), (0.0, 181.0)]:
        observe('invalid/location/' + repr((lat, lon)), lambda lat=lat, lon=lon:
                EclipseFactory.search_from_location(lat, lon, start_year=2000, count=0))
    for zodiac, mode in [('Bad', None), ('Sidereal', None), ('Sidereal', 'USER'), ('Sidereal', 'BAD')]:
        observe('invalid/zodiac/' + repr((zodiac, mode)), lambda zodiac=zodiac, mode=mode:
                EclipseFactory.search_global(2000, 1, zodiac, mode))
    # All original observations remain unchanged; these cover the documented
    # captured provider, guarded enrichments, cleanup and public mutable masks.
    for failure in ['none', 'runtime', 'value', 'key', 'index', 'base', 'tuple', 'contacts',
                    'solar-local', 'lunar-global', 'lunar-local', 'position', 'calendar',
                    'start-calendar', 'saros', 'gamma', 'duration', 'how', 'short-how',
                    'short-attributes', 'negative-saros', 'cleanup']:
        for local in [False, True]:
            observe('callback/' + repr((failure, local)), lambda local=local:
                    EclipseFactory.search_from_location(41.0, 12.0, 2000, 1)
                    if local else EclipseFactory.search_global(2000, 1), failure=failure)

    def public_masks():
        factory = importlib.import_module('kerykeion.eclipses.factory')
        with patch.object(factory, 'ECL_TOTAL', 512):
            return EclipseFactory.search_global(2000, 1)

    observe('settings/public-masks', public_masks, kind=512)

    def no_extensions():
        ephe = importlib.import_module('kerykeion.ephemeris_backend.backend').ephe
        with contextlib.ExitStack() as cleanup:
            for name in ['get_saros_number', 'sol_eclipse_max_time', 'calc_solar_eclipse_duration']:
                cleanup.enter_context(patch.object(ephe, name, None, create=True))
            return EclipseFactory.search_global(2000, 1)

    observe('extensions/absent', no_extensions)
    return result


class EclipseDifferential(unittest.TestCase):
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
            results = run_children(commands, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
            verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)
            observed = [json.loads(results[side]) for side in ("source", "candidate")]
        source, candidate = observed
        self.assertEqual(set(source), set(candidate))
        for case in source:
            with self.subTest(case=case):
                self.assertEqual(source[case], candidate[case])


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--snapshot":
        print_snapshot(snapshot)
    else:
        unittest.main()
