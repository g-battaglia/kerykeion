"""Canonical cartography declarations and the public typed boundary."""
import ast
import inspect
import subprocess
import unittest
from pathlib import Path
from unittest.mock import patch

from kerykeion import _native
from compatibility_paths import SOURCE_REPOSITORY
from kerykeion.astro_cartography import factory

ROOT = Path(__file__).resolve().parents[2]
PIN = 'f7608a1dee404afc16a440e4bf565eeeec46bcbd'


class NativeCartographyTests(unittest.TestCase):
    def test_source_models_signature_and_docstring_unchanged(self):
        source = subprocess.check_output(['git', '-C', SOURCE_REPOSITORY, 'show',
                                         PIN + ':kerykeion/astro_cartography/factory.py'], text=True)
        old, current = ast.parse(source), ast.parse((ROOT / 'python/kerykeion/astro_cartography/factory.py').read_text())
        for name in ['ACGLinePointModel', 'ACGLineModel']:
            models = [next(n for n in t.body if isinstance(n, ast.ClassDef) and n.name == name)
                      for t in [old, current]]
            self.assertEqual(ast.dump(models[0]), ast.dump(models[1]))
        methods = [next(n for n in next(c for c in t.body if isinstance(c, ast.ClassDef) and c.name == 'AstroCartographyFactory').body
                        if isinstance(n, ast.FunctionDef) and n.name == 'compute') for t in [old, current]]
        self.assertEqual(ast.dump(methods[0].args), ast.dump(methods[1].args))
        self.assertEqual(ast.get_docstring(methods[0]), ast.get_docstring(methods[1]))
        self.assertTrue(inspect.isfunction(factory.AstroCartographyFactory.compute))

    def test_public_entry_passes_explicit_inputs_and_models(self):
        marker = object()
        subject = object()
        with patch.object(_native, 'astro_cartography', return_value=marker) as native:
            self.assertIs(factory.AstroCartographyFactory.compute(subject, step=2., planets=['Moon']), marker)
            native.assert_called_once_with(
                subject=subject, step=2.0, tolerance=None, lat_range=(-66, 66),
                selected_planets=['Moon'], default_planets=factory.AstroCartographyFactory.PLANETS,
                max_projected_points=1_000_000, point_class=factory.ACGLinePointModel,
                line_class=factory.ACGLineModel,
            )

    def test_mutable_public_settings_are_read_at_entry(self):
        with patch.object(factory.AstroCartographyFactory, 'PLANETS', ['Moon']), \
             patch.object(factory.AstroCartographyFactory, 'MAX_PROJECTED_POINTS', 1234), \
             patch.object(_native, 'astro_cartography') as native:
            factory.AstroCartographyFactory.compute(object())
            self.assertEqual(native.call_args.kwargs['default_planets'], ['Moon'])
            self.assertEqual(native.call_args.kwargs['max_projected_points'], 1234)


if __name__ == '__main__':
    unittest.main()
