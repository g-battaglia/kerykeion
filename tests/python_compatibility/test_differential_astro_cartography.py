"""Public cartography against the selected source with identical equatorial services."""
from __future__ import annotations

import contextlib
import importlib
import json
import os
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from installed_differential import installed_observations
from test_differential_moon_phase_details import print_snapshot
from compatibility_paths import real_backend, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

from test_differential_moon_phase_details import ROOT, EventEphe, normalized, synthetic


class StopCartography(BaseException):
    """A documented provider can abort without an ordinary Exception wrapper."""


class Geometry(EventEphe):
    def __init__(self, mode='ordinary'):
        super().__init__()
        self.mode = mode
        self.calls = []
        self.marker = None
        self.resets = 0

    def sidtime(self, jd):
        self.calls.append(['sidtime', jd])
        if self.mode == 'sidtime-error':
            self.marker = KeyError('synthetic sidereal refusal')
            raise self.marker
        return 2.0

    def calc_ut(self, jd, body, flags=2):
        self.calls.append(['calc_ut', jd, body, flags])
        # A valid outer record is read inside the session. Its coordinates are
        # not consumed until every selected body has returned and cleanup ran.
        if self.mode in ('short-then-refusal', 'infinite-then-refusal', 'infinite-then-cleanup'):
            if body == 0:
                coordinates = () if self.mode == 'short-then-refusal' else (50.0, float('inf'))
                return coordinates, flags
            if self.mode.endswith('-refusal'):
                self.marker = LookupError('second body refused')
                raise self.marker
        if body == 1 and self.mode in ['provider_failure', 'key', 'value', 'base', 'cleanup-with-error']:
            kind = {'provider_failure': LookupError, 'key': KeyError, 'value': ValueError, 'base': StopCartography, 'cleanup-with-error': LookupError}[self.mode]
            self.marker = kind('geometry failure')
            raise self.marker
        if self.mode == 'tuple':
            return ()
        if self.mode == 'coordinates':
            return ((), flags)
        declination = float('inf') if self.mode == 'domain' else (float('nan') if self.mode == 'nan' else 10.0 + body * 20.0)
        return (50.0 + body * 20.0, declination, 1.0, 0.0, 0.0, 0.0), flags

    def reset_session(self):
        self.resets += 1
        if self.mode in ['cleanup', 'cleanup-with-error', 'infinite-then-cleanup']:
            self.marker = KeyError('synthetic cleanup refusal')
            raise self.marker


@contextlib.contextmanager
def geometry(provider, *, cleanup=False):
    backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
    with contextlib.ExitStack() as stack, synthetic(provider):
        stack.enter_context(patch.object(backend.ephe, 'sidtime', provider.sidtime))
        if cleanup:
            stack.enter_context(patch.object(backend.ephe, 'reset_session', provider.reset_session, create=True))
        yield


def snapshot():
    from kerykeion.astro_cartography import factory
    from kerykeion.schemas.models import AstrologicalSubjectModel, KerykeionPointModel

    def subject(jd=2451545.0, *, moon=True, sun=True):
        return AstrologicalSubjectModel.model_construct(
            julian_day=jd,
            sun=KerykeionPointModel.model_construct(name='Sun') if sun else None,
            moon=KerykeionPointModel.model_construct(name='Moon') if moon else None,
        )

    results = {}

    def observe(label, *, mode='ordinary', current=None, options=None, cleanup=False, settings=None):
        provider = Geometry(mode)
        with contextlib.ExitStack() as stack, geometry(provider, cleanup=cleanup):
            for name, value in (settings or {}).items():
                stack.enter_context(patch.object(factory.AstroCartographyFactory, name, value))
            try:
                result = factory.AstroCartographyFactory.compute(current if current is not None else subject(), **(options or {}))
                value = {'result': normalized(result)}
            except BaseException as error:
                value = {'error': qualified_exception_class(type(error))}
                if cleanup:
                    value['original'] = error is provider.marker
                    if mode == 'infinite-then-cleanup':
                        value['has_context'] = error.__context__ is not None
            value['calls'] = provider.calls
            if cleanup:
                value['cleanup_count'] = provider.resets
            results[label] = value

    # These 72 original public geometry cases previously lived inside a test
    # that executed source text and replaced its private session namespace.
    # Use the real public entry and the same ephe seam in isolated processes.
    for mode in ['ordinary', 'provider_failure', 'domain', 'nan']:
        for planets in [None, [], ['Sun', 'Moon', 'Sun'], ['Moon', 'Sun'], ['Bogus'], [123]]:
            for step, lat_range in [(1.0, (0.0, 1.0)), (0.03125, (0.0, 0.0625)), (0.1, (89.0, 90.0))]:
                observe('geometry/' + repr((mode, planets, step, lat_range)), mode=mode,
                        options={'planets': planets, 'step': step, 'lat_range': lat_range})
    for options in [
        {'step': True}, {'step': 0}, {'step': -1.0}, {'step': float('nan')},
        {'step': float('inf')}, {'step': '2'}, {'step': 1e-9},
        {'lat_range': None}, {'lat_range': (0,)}, {'lat_range': (False, 1)},
        {'lat_range': (float('inf'), 1)}, {'lat_range': (-91, 1)}, {'lat_range': (1, 0)},
        {'planets': 'Sun'}, {'planets': b'Sun'}, {'planets': ['Bogus', 1]},
        {'planets': []}, {'planets': ['Moon', 'Sun', 'Moon']},
    ]:
        observe('invalid/' + repr(options), options=options)
    observe('subject/missing-jd', current=subject(None))
    observe('subject/nonfinite-jd', current=subject(float('nan')))
    observe('subject/no-active-points', current=subject(moon=False, sun=False))
    observe('subject/moon-only', current=subject(sun=False), options={'step': 15., 'lat_range': (-30., 30.)})
    for mode in ['ordinary', 'sidtime-error', 'key', 'value', 'base', 'tuple', 'coordinates', 'cleanup', 'cleanup-with-error']:
        observe('callback/' + mode, mode=mode, cleanup=True,
                options={'planets': ['Sun', 'Moon'], 'lat_range': (0.0, 1.0)})
    for mode in ('short-then-refusal', 'infinite-then-refusal', 'infinite-then-cleanup'):
        observe('precedence/' + mode, mode=mode, cleanup=True,
                options={'planets': ['Sun', 'Moon'], 'lat_range': (0.0, 1.0)})
    observe('settings/planets-rebound', settings={'PLANETS': ['Moon', 'Sun', 'Moon', 'Unknown']},
            options={'lat_range': (0.0, 1.0)})
    observe('settings/safety-limit', settings={'MAX_PROJECTED_POINTS': 1},
            options={'planets': ['Sun'], 'lat_range': (0.0, 1.0)})
    observe('tolerance/ignored', options={'planets': ['Sun'], 'tolerance': 0.5, 'lat_range': (0.0, 1.0)})
    return results


class CartographyDifferential(unittest.TestCase):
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
        for name in source:
            with self.subTest(case=name):
                self.assertEqual(source[name], candidate[name])


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--snapshot":
        print_snapshot(snapshot)
    else:
        unittest.main()
