"""Raw crossing clocks and frames against pinned Source Swiss, without vectors."""
from __future__ import annotations
import contextlib
import io
import json
import math
import os
from pathlib import Path
import hashlib
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import real_backend, select_real_backend, EPHE_DIR, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

ROOT = Path(__file__).resolve().parents[2]

DATA = EPHE_DIR
RAW = ['solcross_ut', 'solcross', 'mooncross_ut', 'mooncross',
       'mooncross_node_ut', 'mooncross_node', 'helio_cross_ut', 'helio_cross']


def snapshot():
    from kerykeion.ephemeris_backend import backend
    if len(sys.argv) == 2:
        select_real_backend(backend.ephe)
    if real_backend() == 'libephemeris':
        # Bind the same directory on both isolated children. Each case still
        # enters its own configured frame, with the selected images retained
        # between cases. Temporary directory switching has separate coverage.
        backend.ephe.set_ephe_path(DATA)
    results = {}
    frames = [
        ('tropical', {}, 2),
        ('lahiri', {'zodiac_type': 'Sidereal', 'sidereal_mode': 'LAHIRI'}, 2 | 65536),
        ('user', {'zodiac_type': 'Sidereal', 'sidereal_mode': 'USER',
                  'custom_ayanamsa_t0': 2451545., 'custom_ayanamsa_ayan_t0': 23.5}, 2 | 65536),
        ('observer', {'perspective_type': 'Topocentric', 'topo': (12.5, 41.9, 100.)}, 2 | 32768),
        ('radians', {}, 2 | 8192),
    ]
    for day in [2451545., 2460310.5]:
        for label, options, flags in frames:
            target = math.pi / 2.0 if label == 'radians' else 90.0
            for operation in RAW:
                for backwards in ([False, True] if operation.startswith('helio') else [None]):
                    key = repr((day, label, operation, backwards))
                    try:
                        with backend.ephemeris_session(ephe_path=DATA, **options):
                            method = getattr(backend.ephe, operation)
                            if operation.startswith('helio'):
                                value = method(2, target, day, flags, backwards)
                            elif operation.startswith('mooncross_node'):
                                value = method(day, flags)
                            else:
                                value = method(target, day, flags)
                        results[key] = {'value': value}
                    except Exception as error:
                        results[key] = {'error': qualified_exception_class(type(error))}
    return results


class EpheCrossingsDifferential(unittest.TestCase):
    def test_all_raw_clocks_frames_and_helio_directions_match_source_swiss(self):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        source_python = SOURCE_PYTHON
        outputs = run_children({
            'source': [str(source_python), '-B', str(Path(__file__).resolve()), '--snapshot', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--snapshot'],
        }, dict(os.environ, KERYKEION_BACKEND=real_backend(), KERYKEION_EPHE_PATH=DATA,
                SWISSEPH_EPHE_DIR=DATA), parallel=False)
        expected, actual = [json.loads(outputs[name]) for name in ['source', 'candidate']]
        self.assertEqual(set(expected), set(actual))
        self.assertEqual(len(expected), 100)

        def same(left, right):
            if isinstance(left, list):
                return (isinstance(right, list) and len(left) == len(right)
                        and all(same(a, b) for a, b in zip(left, right)))
            return isinstance(left, float) and isinstance(right, float) and (
                (math.isnan(left) and math.isnan(right)) or left.hex() == right.hex())

        for key in expected:
            with self.subTest(case=key):
                self.assertNotIn('error', expected[key], 'Source Swiss case failed: ' + key)
                self.assertNotIn('error', actual[key], 'candidate Swiss case failed: ' + key)
                self.assertTrue(same(expected[key]['value'], actual[key]['value']),
                                'raw crossing component mismatch: ' + key)


class LibEpheCrossingsDifferential(unittest.TestCase):
    def test_all_raw_clocks_frames_directions_and_errors_match_source_lib(self):
        """Keep every native outcome, including unsupported stored shapes.

        Failure cases compare the exact public exception class.
        """
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        outputs = run_children({
            'source': [str(SOURCE_PYTHON), '-B', str(Path(__file__).resolve()), '--snapshot', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--snapshot'],
        }, dict(os.environ, KERYKEION_BACKEND='libephemeris',
                KERYKEION_TEST_BACKEND='libephemeris', KERYKEION_EPHE_PATH=DATA,
                SWISSEPH_EPHE_DIR=DATA), parallel=False)
        expected, actual = [json.loads(outputs[name]) for name in ['source', 'candidate']]
        self.assertEqual(set(expected), set(actual))
        self.assertEqual(len(expected), 100)

        def same(left, right):
            if isinstance(left, list):
                return (isinstance(right, list) and len(left) == len(right)
                        and all(same(a, b) for a, b in zip(left, right)))
            return isinstance(left, float) and isinstance(right, float) and (
                (math.isnan(left) and math.isnan(right)) or left.hex() == right.hex())

        for key in expected:
            with self.subTest(case=key):
                self.assertEqual(set(expected[key]), set(actual[key]),
                                 'raw crossing success/error outcome differs: ' + key)
                if 'error' in expected[key]:
                    self.assertTrue(expected[key]['error'] == actual[key]['error'],
                                    'raw crossing error class/message differs: ' + key)
                else:
                    self.assertTrue(same(expected[key]['value'], actual[key]['value']),
                                    'raw crossing component mismatch: ' + key)


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] == '--snapshot':
        if len(sys.argv) > 2:
            sys.path.insert(0, str(ROOT))
            from tools.rust_core.differential import verify_source
            package = Path(sys.argv[2])
            verify_source(package, SOURCE_REPOSITORY)
            sys.path.insert(0, str(package))
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion
            if len(sys.argv) > 2 and (digest := os.environ.get("KERYKEION_TEST_SDK_NATIVE_SHA256")):
                if real_backend() == "swisseph":
                    import swisseph as sdk
                else:
                    from libephemeris import _core as sdk
                path = Path(sdk.__file__).resolve(strict=True)
                assert path.is_relative_to(Path(sys.prefix).resolve())
                assert hashlib.sha256(path.read_bytes()).hexdigest() == digest
            if len(sys.argv) == 2:
                sys.path.insert(0, str(ROOT))
                from tools.run_python_tests import installed_native
                if installed_native() is None:
                    assert Path(kerykeion.__file__).resolve().is_relative_to(ROOT / 'python')
        print(json.dumps(snapshot()))
    else:
        unittest.main()
