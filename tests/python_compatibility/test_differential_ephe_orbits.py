"""Raw orbital words against pinned Source Swiss; all results remain in RAM."""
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
from compatibility_paths import real_backend, select_real_backend, EPHE_DIR, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

ROOT = Path(__file__).resolve().parents[2]

DATA = EPHE_DIR


def snapshot():
    from kerykeion.ephemeris_backend import backend
    candidate = len(sys.argv) == 2
    if candidate:
        select_real_backend(backend.ephe)
    if real_backend() == 'libephemeris':
        # Keep the admitted directory across changes of clock and frame.
        backend.ephe.set_ephe_path(DATA)
    results = {}
    frames = [
        ('tropical', {}, 2),
        ('lahiri', {'zodiac_type': 'Sidereal', 'sidereal_mode': 'LAHIRI'}, 2 | 65536),
        ('user', {'zodiac_type': 'Sidereal', 'sidereal_mode': 'USER',
                  'custom_ayanamsa_t0': 2451545., 'custom_ayanamsa_ayan_t0': 23.5}, 2 | 65536),
        ('observer', {'perspective_type': 'Topocentric', 'topo': (12.5, 41.9, 100.)}, 2 | 32768),
        ('equatorial', {}, 2 | 2048),
    ]
    for day in [2451545., 2460310.5]:
        for body in [1, 4]:
            for label, options, flags in frames:
                for operation in ['pheno', 'pheno_ut', 'nod_aps', 'nod_aps_ut']:
                    for method in ([1, 2] if operation.startswith('nod_aps') else [None]):
                        key = repr((day, body, label, operation, method))
                        try:
                            with backend.ephemeris_session(ephe_path=DATA, **options):
                                callback = getattr(backend.ephe, operation)
                                values = callback(day, body, flags) if method is None else callback(day, body, method, flags)
                            results[key] = {'value': values}
                        except Exception as error:
                            results[key] = {'error': qualified_exception_class(type(error))}
    return results


class EpheOrbitsDifferential(unittest.TestCase):
    def test_every_raw_word_matches_source_swiss_without_stored_vectors(self):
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
                # Assert a scalar predicate only: diagnostics never print coordinates.
                self.assertTrue(same(expected[key]['value'], actual[key]['value']),
                                'raw orbital component mismatch: ' + key)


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
            if len(sys.argv) == 2:
                sys.path.insert(0, str(ROOT))
                from tools.run_python_tests import installed_native
                if installed_native() is None:
                    assert Path(kerykeion.__file__).resolve().is_relative_to(ROOT / 'python')
        print(json.dumps(snapshot()))
    else:
        unittest.main()
