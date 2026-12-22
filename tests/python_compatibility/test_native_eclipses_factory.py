"""Public eclipse declarations and the typed entry boundary."""
import ast
import inspect
import subprocess
import unittest
from pathlib import Path
from unittest.mock import patch

from kerykeion import _native
from documentation_additions_support import expected_product_wording
from compatibility_paths import SOURCE_REPOSITORY
from kerykeion.eclipses import factory

ROOT = Path(__file__).resolve().parents[2]
PIN = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"


class NativeEclipseFactoryTests(unittest.TestCase):
    def test_canonical_models_retain_source_declarations(self):
        source = subprocess.check_output([
            'git', '-C', SOURCE_REPOSITORY, 'show',
            PIN + ':kerykeion/eclipses/factory.py'], text=True)
        source = expected_product_wording("eclipses/factory.py", source)
        old, current = ast.parse(source), ast.parse((ROOT / 'python/kerykeion/eclipses/factory.py').read_text())
        for name in ['SolarEclipseModel', 'LunarEclipseModel', 'EclipseSearchResultModel']:
            nodes = [next(n for n in tree.body if isinstance(n, ast.ClassDef) and n.name == name)
                     for tree in [old, current]]
            self.assertEqual(ast.dump(nodes[0]), ast.dump(nodes[1]))
        for name in ['search_global', 'search_from_location']:
            methods = [next(n for n in next(c for c in tree.body if isinstance(c, ast.ClassDef)
                            and c.name == 'EclipseFactory').body if isinstance(n, ast.FunctionDef)
                            and n.name == name) for tree in [old, current]]
            self.assertEqual(ast.dump(methods[0].args), ast.dump(methods[1].args))
            self.assertEqual(ast.get_docstring(methods[0]), ast.get_docstring(methods[1]))

    def test_both_public_entries_pass_explicit_typed_inputs(self):
        marker = object()
        with patch.object(_native, 'eclipses_search', return_value=marker) as entry:
            self.assertIs(factory.EclipseFactory.search_global(2000, 2), marker)
            entry.assert_called_once_with(
                year=2000, count=2, zodiac='Tropical', mode=None, location=None,
                masks=(4, 32, 8, 16, 64), solar_class=factory.SolarEclipseModel,
                lunar_class=factory.LunarEclipseModel, result_class=factory.EclipseSearchResultModel,
            )
            self.assertIs(factory.EclipseFactory.search_from_location(41., 12., 2001, 3, 'Sidereal', 'LAHIRI'), marker)
            actual = entry.call_args.kwargs
            self.assertEqual({name: actual[name] for name in ('year', 'count', 'zodiac', 'mode', 'location')},
                             dict(year=2001, count=3, zodiac='Sidereal', mode='LAHIRI', location=(41.0, 12.0)))

    def test_public_masks_are_read_at_entry(self):
        with patch.object(factory, 'ECL_TOTAL', 512), patch.object(_native, 'eclipses_search') as entry:
            factory.EclipseFactory.search_global(2000, 1)
            self.assertEqual(entry.call_args.kwargs['masks'], (512, 32, 8, 16, 64))
        self.assertEqual(inspect.signature(factory.EclipseFactory.search_global).parameters['count'].default, 10)


if __name__ == '__main__':
    unittest.main()
