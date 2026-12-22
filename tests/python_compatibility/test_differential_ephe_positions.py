"""TT raw positions and planet-centric positions against pinned Source Swiss."""
from __future__ import annotations
import contextlib
import io
import json
import math
import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import prepare_differential_candidate, real_backend, select_real_backend, EPHE_DIR, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

ROOT = Path(__file__).resolve().parents[2]
SOURCE = SOURCE_ROOT
DATA = EPHE_DIR


def snapshot():
    from kerykeion.ephemeris_backend import backend
    if len(sys.argv) == 2:
        select_real_backend(backend.ephe)
    backend.ephe.set_ephe_path(DATA)
    backend.ephe.set_sid_mode(1)
    backend.ephe.set_topo(12.5, 41.9, 100.0)
    results = {}
    def read(method, *values):
        try:
            return {'value': method(*values)}
        except Exception as error:
            return {'error': qualified_exception_class(type(error))}
    flags = (258, 260, 258 | 65536, 258 | 32768, 258 | 2048, 258 | 4096, 258 | 8192)
    for day in (2451545.0, 2460310.5):
        for body in (0, 1, 4):
            for mask in flags:
                results[repr(('tt', day, body, mask))] = read(backend.ephe.calc, day, body, mask)
        for center in (0, 5):
            for mask in flags:
                results[repr(('center', day, center, mask))] = read(backend.ephe.calc_pctr, day, 4, center, mask)
    for mode in ('LAHIRI', 'USER'):
        options = dict(zodiac_type='Sidereal', sidereal_mode=mode)
        if mode == 'USER':
            options.update(custom_ayanamsa_t0=2451545.0, custom_ayanamsa_ayan_t0=23.5)
        with backend.ephemeris_session(ephe_path=DATA, **options):
            results['active-tt/' + mode] = read(backend.ephe.calc, 2451545.0, 4, 258 | 65536)
            results['active-center/' + mode] = read(backend.ephe.calc_pctr, 2451545.0, 4, 5, 258 | 65536)
            backend.ephe.set_sid_mode(0)
            results['raw-after-active-tt/' + mode] = read(backend.ephe.calc, 2451545.0, 4, 258 | 65536)
            results['raw-after-active-center/' + mode] = read(backend.ephe.calc_pctr, 2451545.0, 4, 5, 258 | 65536)
    with backend.ephemeris_session(ephe_path=DATA, perspective_type='Topocentric', topo=(12.5, 41.9, 100.0)):
        results['active-site-tt'] = read(backend.ephe.calc, 2451545.0, 4, 258 | 32768)
        results['active-site-center'] = read(backend.ephe.calc_pctr, 2451545.0, 4, 5, 258 | 32768)
        backend.ephe.set_topo(-70.0, -33.0, 1200.0)
        results['raw-after-active-site-tt'] = read(backend.ephe.calc, 2451545.0, 4, 258 | 32768)
        results['raw-after-active-site-center'] = read(backend.ephe.calc_pctr, 2451545.0, 4, 5, 258 | 32768)
    results['default-tt'] = read(backend.ephe.calc, 2451545.0, 4)
    results['default-center'] = read(backend.ephe.calc_pctr, 2451545.0, 4, 5)
    return results


class EphePositionsDifferential(unittest.TestCase):
    def test_raw_tt_words_flags_and_configuration_match_source_swiss(self):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        source_python = SOURCE_PYTHON
        output = run_children({
            'source': [str(source_python), '-I', '-B', str(Path(__file__).resolve()), '--snapshot', str(SOURCE)],
            'candidate': [sys.executable, '-I', '-B', str(Path(__file__).resolve()), '--snapshot'],
        }, dict(os.environ, KERYKEION_BACKEND=real_backend(), KERYKEION_EPHE_PATH=DATA, SWISSEPH_EPHE_DIR=DATA), parallel=False)
        expected, actual = (json.loads(output[name]) for name in ('source', 'candidate'))
        self.assertEqual(set(expected), set(actual))
        self.assertEqual(len(expected), 84)
        def same(left, right):
            if isinstance(left, dict):
                return isinstance(right, dict) and set(left) == set(right) and all(same(value, right[key]) for key, value in left.items())
            if isinstance(left, list):
                return isinstance(right, list) and len(left) == len(right) and all(same(a, b) for a, b in zip(left, right))
            if isinstance(left, float):
                return isinstance(right, float) and ((math.isnan(left) and math.isnan(right)) or left.hex() == right.hex())
            return type(left) is type(right) and left == right
        for label in expected:
            with self.subTest(case=label):
                self.assertTrue(same(expected[label], actual[label]), 'raw TT position mismatch: ' + label)


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] == '--snapshot':
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import verify_source
        source = Path(sys.argv[2]) if len(sys.argv) > 2 else None
        if source is not None:
            verify_source(source, SOURCE_REPOSITORY)
            sys.path.insert(0, str(source))
        else:
            prepare_differential_candidate()
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            result = snapshot()
        if source is not None:
            verify_source(source, SOURCE_REPOSITORY)
        print(json.dumps(result))
    else:
        unittest.main()
