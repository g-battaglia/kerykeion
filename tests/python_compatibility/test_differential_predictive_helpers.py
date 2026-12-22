"""Public predictive helpers with identical synthetic calendars in both children."""
from __future__ import annotations

import contextlib
import io
import json
import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import prepare_differential_candidate, real_backend, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

from test_differential_moon_phase_details import (
    BASE, ROOT, EventEphe, synthetic,
)


def snapshot():
    from kerykeion.predictive import utils
    rows = {}
    def observe(name, call):
        try:
            rows[name] = {'value': call()}
        except Exception as error:
            rows[name] = {'error': qualified_exception_class(type(error))}
    with synthetic(EventEphe()):
        for value in ['2000-01-01', '20000101', '2000-W01-1', '2000-02-30',
                      '2000-01-01T00:00:00', '', None, 4]:
            observe('date/' + repr(value), lambda value=value: utils.is_iso_date_only(value))
        for value in [BASE, float('nan'), float('inf'), 'bad']:
            observe('day/' + repr(value), lambda value=value: utils.validate_julian_day(value))
            observe('named/' + repr(value), lambda value=value:
                    utils.validate_julian_day(value, name='event_jd'))
            observe('bounds/start/' + repr(value), lambda value=value:
                    utils.validate_julian_bounds(value, BASE + 1))
            observe('bounds/end/' + repr(value), lambda value=value:
                    utils.validate_julian_bounds(BASE, value))
        observe('bounds/inverted', lambda: utils.validate_julian_bounds(BASE + 1, BASE))
        for value in [BASE, BASE + 0.5, BASE + 1 - 0.25 / 86400]:
            observe('iso/' + repr(value), lambda value=value: utils.jd_to_iso_utc(value))
    return rows


class PredictiveHelperDifferential(unittest.TestCase):
    def test_public_helpers_match_source(self):
        from tools.rust_core.differential import run_children
        source_python = SOURCE_PYTHON
        commands = {
            'source': [str(source_python), '-B', str(Path(__file__).resolve()), '--snapshot', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--snapshot'],
        }
        outputs = run_children(commands, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
        source, candidate = [json.loads(outputs[name]) for name in ('source', 'candidate')]
        self.assertEqual(set(source), set(candidate))
        for name in source:
            with self.subTest(case=name):
                self.assertEqual(source[name], candidate[name])


if __name__ == '__main__':
    if '--snapshot' in sys.argv:
        sys.path.insert(0, str(ROOT))
        if len(sys.argv) > 2:
            from tools.rust_core.differential import verify_source
            verify_source(Path(sys.argv[2]), SOURCE_REPOSITORY)
            sys.path.insert(0, sys.argv[2])
        else:
            prepare_differential_candidate()
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion
        print(json.dumps(snapshot(), ensure_ascii=False))
    else:
        unittest.main()
