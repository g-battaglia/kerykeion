"""Canonical backend public module annotation; no backend calculation is run."""

import ast
from functools import lru_cache
import importlib
import inspect
import json
import os
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PIN = json.loads((ROOT / 'validation/source/source-pin.json').read_text())


@lru_cache(maxsize=1)
def source_public_annotation():
    """Read the original declaration from the pin without importing Source."""
    text = subprocess.check_output(
        ['git', '-C', PIN['local_read_only_repository'], 'show',
         PIN['commit'] + ':kerykeion/ephemeris_backend/backend.py'], text=True,
    )
    node = next(node for node in ast.parse(text).body
                if isinstance(node, ast.AnnAssign) and isinstance(node.target, ast.Name)
                and node.target.id == 'BACKEND_NAME')
    return ast.unparse(node.annotation)


class PublicBackendModuleMetadata(unittest.TestCase):
    def test_public_backend_name_annotation_matches_pinned_declaration(self):
        backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
        self.assertEqual(inspect.get_annotations(backend, eval_str=False).get('BACKEND_NAME'),
                         source_public_annotation())

    def test_annotation_retains_actual_canonical_backend_label_and_namespace(self):
        backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
        public = importlib.import_module('kerykeion.ephemeris_backend')
        package = importlib.import_module('kerykeion')
        # The approved native API selects Lib by default and Swiss explicitly.
        # Test the actual public selection rather than a historical Swiss-only
        # fixture. Private `_backend_module` identity is not an API contract.
        self.assertEqual(backend.BACKEND_NAME, os.environ.get('KERYKEION_BACKEND', 'libephemeris'))
        self.assertIs(type(backend.BACKEND_NAME), str)
        self.assertIs(public.BACKEND_NAME, backend.BACKEND_NAME)
        self.assertIs(package.BACKEND_NAME, backend.BACKEND_NAME)
        self.assertIs(public.ephe, backend.ephe)


if __name__ == '__main__':
    unittest.main()
