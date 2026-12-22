"""Public observer scalar configuration without Python numerical emulation.

Both processes select Swiss and only store observer configuration. No position,
observer geometry, ephemeris data or astronomical reference output is acquired.
Dependency-specific invalid dtype/broadcast errors and private stage timing are
outside this S1 application comparison.
"""

from __future__ import annotations

import contextlib
import importlib
import io
import json
import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import real_backend, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

ROOT = Path(__file__).resolve().parents[2]



def snapshot():
    from kerykeion.ephemeris_backend import backend

    results = {}

    def observe(name, arguments, keywords=None):
        try:
            value = backend.ephe.set_topo(*arguments, **(keywords or {}))
            results[name] = {'returned_none': value is None}
        except BaseException as error:
            results[name] = {'error': qualified_exception_class(type(error))}

    for name, values, keywords in [
        ('default-height', (12.5, 41.9), {}),
        ('metre-height', (12.5, 41.9, -20), {}),
        ('keywords', (), {'lon': -74, 'lat': 40.7, 'alt': 10}),
        ('coordinate-boundaries', (-180, -90, 0), {}),
        ('full-turn', (360, 90, 0), {}),
        ('swiss-retains-own-domain', (361, 91, 0), {}),
        ('negative-zero', (0, 0, -0.0), {}),
    ]:
        observe(name, values, keywords)
    return results


class TopoConfigurationDifferential(unittest.TestCase):
    def test_public_scalar_configuration_matches_reference(self):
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
        for name in source:
            with self.subTest(case=name):
                self.assertEqual(source[name], candidate[name])
        self.assertTrue(all(value == {'returned_none': True} for value in source.values()))


class LibTopoConfigurationDifferential(unittest.TestCase):
    def test_public_observer_outcomes_match_source_lib(self):
        """Compare all original scalar inputs, including native refusals.

        Compare the exact exception class for each rejected coordinate.
        """
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        outputs = run_children({
            'source': [str(SOURCE_PYTHON), '-B', str(Path(__file__).resolve()), '--snapshot', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--snapshot'],
        }, dict(os.environ, KERYKEION_BACKEND='libephemeris',
                KERYKEION_TEST_BACKEND='libephemeris'), parallel=False)
        source, candidate = [json.loads(outputs[name]) for name in ('source', 'candidate')]
        self.assertEqual(set(source), set(candidate))
        self.assertEqual(len(source), 7)
        for name in source:
            with self.subTest(case=name):
                self.assertTrue(source[name] == candidate[name],
                                'public observer outcome differs: ' + name)


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] == '--snapshot':
        if len(sys.argv) > 2:
            sys.path.insert(0, str(ROOT))
            from tools.rust_core.differential import verify_source

            root = Path(sys.argv[2])
            verify_source(root, SOURCE_REPOSITORY)
            sys.path.insert(0, str(root))
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion
            if len(sys.argv) == 2:
                sys.path.insert(0, str(ROOT))
                from installed_differential import snapshot_package_root
                assert Path(kerykeion.__file__).resolve().is_relative_to(snapshot_package_root(ROOT))
            importlib.import_module('kerykeion.ephemeris_backend.backend')
        print(json.dumps(snapshot(), ensure_ascii=False))
    else:
        unittest.main()
