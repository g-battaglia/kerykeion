"""Public typed occultation routes, canonical declarations and callback errors."""
import ast
import importlib
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

from documentation_additions_support import expected_product_wording
from compatibility_paths import SOURCE_REPOSITORY
from test_differential_occultations import OccultationEphe, occultation_provider

ROOT = Path(__file__).resolve().parents[2]
PIN = 'f7608a1dee404afc16a440e4bf565eeeec46bcbd'
BASE = 2451544.5


class NativeOccultationFactory(unittest.TestCase):
    def test_public_methods_delegate_before_native_argument_admission(self):
        module = importlib.import_module('kerykeion.occultations.factory')
        marker = object()
        with patch.object(module._native, 'occultations_search', return_value=marker) as native:
            self.assertIs(module.OccultationFactory().search_global(object(), object()), marker)
            self.assertIs(module.OccultationFactory().search_local(object(), object(), object(), object()), marker)
        self.assertEqual(native.call_count, 2)
        self.assertIs(native.call_args_list[0].kwargs['planets'], module.STANDARD_PLANETS)
        self.assertIs(native.call_args_list[0].kwargs['model'], module.OccultationModel)

    def test_public_models_and_shared_ephemeris_callback_are_preserved(self):
        module = importlib.import_module('kerykeion.occultations.factory')
        with occultation_provider(OccultationEphe()):
            events = module.OccultationFactory().search_global(BASE, 'Venus', 2)
        self.assertEqual(len(events), 2)
        self.assertEqual([event.type for event in events], ['Total', 'Total'])
        self.assertTrue(all(type(event) is module.OccultationModel for event in events))
        self.assertTrue(all(event.model_fields_set == {'planet_name', 'type', 'maximum_jd', 'datestamp'}
                            for event in events))
        events[0].planet_name = 'mutable'
        self.assertEqual(events[0].planet_name, 'mutable')

    def test_actual_provider_error_is_the_original_explicit_cause(self):
        module = importlib.import_module('kerykeion.occultations.factory')
        backend = importlib.import_module('kerykeion.ephemeris_backend.backend')
        marker = ValueError('provider refused acquisition')
        with occultation_provider(OccultationEphe()), patch.object(backend.ephe, 'lun_occult_when_glob', side_effect=marker):
            with self.assertRaises(module.KerykeionException) as caught:
                module.OccultationFactory().search_global(BASE, 'Venus', 1)
        self.assertIs(caught.exception.__cause__, marker)
        self.assertIn('Global occultation search failed at JD', str(caught.exception))
        self.assertIn('provider refused acquisition', str(caught.exception))

    def test_public_signatures_docstrings_and_annotation_values_match_source(self):
        original = subprocess.check_output([
            'git', '-C', SOURCE_REPOSITORY, 'show',
            PIN + ':kerykeion/occultations/factory.py'], text=True)
        source = ast.parse(expected_product_wording("occultations/factory.py", original))
        current = ast.parse((ROOT / 'python/kerykeion/occultations/factory.py').read_text())
        self.assertEqual(ast.get_docstring(source, clean=False), ast.get_docstring(current, clean=False))
        def declarations(tree):
            return {node.name: node for node in tree.body if isinstance(node, ast.ClassDef)}
        expected, actual = declarations(source), declarations(current)
        self.assertEqual(set(expected), set(actual))
        for name in expected:
            self.assertEqual(ast.get_docstring(expected[name], clean=False), ast.get_docstring(actual[name], clean=False))
            methods = lambda owner: {node.name: node for node in owner.body if isinstance(node, ast.FunctionDef)}
            for method, declaration in methods(expected[name]).items():
                public = methods(actual[name])[method]
                self.assertEqual(ast.dump(declaration.args), ast.dump(public.args))
                self.assertEqual(ast.dump(declaration.returns), ast.dump(public.returns))
                self.assertEqual(ast.get_docstring(declaration, clean=False), ast.get_docstring(public, clean=False))
        module = importlib.import_module('kerykeion.occultations.factory')
        self.assertEqual(module.OccultationFactory.search_global.__annotations__, {
            'julian_day': float, 'planet_id': module.Union[int, str], 'count': int,
            'return': module.List[module.OccultationModel]})
        self.assertEqual(module.OccultationModel.__annotations__, {
            'planet_name': str, 'type': str, 'maximum_jd': float, 'datestamp': str})


if __name__ == '__main__':
    unittest.main()
