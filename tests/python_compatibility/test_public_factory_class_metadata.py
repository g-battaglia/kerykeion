"""Pinned observable factory docs and annotations; no calculation is invoked."""

import __future__
import ast
from functools import lru_cache
import hashlib
import importlib
import inspect
import json
import subprocess
import types
import typing
import unittest
from pathlib import Path

from documentation_additions_support import expected_product_wording
from compatibility_paths import SOURCE_REPOSITORY, SUBJECT_FACTORY_BY_FACADE

ROOT = Path(__file__).resolve().parents[2]
PIN = json.loads((ROOT / 'validation/source/source-pin.json').read_text())
SUBJECT_MODULE = 'kerykeion/astrological_subject/factory.py'
DOC_CHANGES = {
    'AstrologicalSubjectFactory.from_birth_data': (
        'be3d125421098c7c4eb2f032fa2bfc11e8d6fafad4b97fe68ec4d4b67935387d',
        '3347fa084cddac530591581040cbed5c4cd8cf70283c496a599295c062a15e82',
    ),
    'RelocatedChartFactory.relocate': (
        '79f2e8060d604aa4016d8458c9522e2563fd376d91d9291c9b0cb6c37e774b1b',
        '6e3738f72bddac0e73aa358ce73752c8fd64459e522bc09cfa042101d8cb5464',
    ),
}


@lru_cache(maxsize=None)
def pinned_source(relative):
    """Read the pinned Git blob, independent of the reference checkout's working tree."""
    return subprocess.check_output(['git', '-C', SOURCE_REPOSITORY, 'show', PIN['commit'] + ':' + relative])


@lru_cache(maxsize=None)
def source_class(relative, name):
    """Read one class declaration from the immutable source without importing it."""
    text = pinned_source(relative)
    if relative == SUBJECT_MODULE:
        facade = hashlib.sha256(pinned_source('kerykeion/ephemeris_backend/backend.py')).hexdigest()
        if hashlib.sha256(text).hexdigest() != SUBJECT_FACTORY_BY_FACADE[facade]:
            raise AssertionError('Subject factory does not match the pinned facade')
    if relative in (SUBJECT_MODULE, 'kerykeion/heliacal/factory.py'):
        text = expected_product_wording(relative.removeprefix("kerykeion/"), text.decode())
    return next(node for node in ast.parse(text).body
                if isinstance(node, ast.ClassDef) and node.name == name)


def source_method(declaration, name):
    """Select the original method declaration while preserving its raw doc literal."""
    return next(node for node in declaration.body
                if isinstance(node, ast.FunctionDef) and node.name == name)


def source_doc(declaration):
    """Apply this interpreter's doc-literal compilation without executing Source.

    CPython may normalize doc indentation at compilation. A declaration-only
    function code object applies that exact primitive; no original body, default
    argument or annotation expression is compiled or invoked.
    """
    value = declaration.body[0].value.value
    function = ast.FunctionDef(
        name='source_doc', args=ast.arguments(posonlyargs=[], args=[],
            kwonlyargs=[], kw_defaults=[], defaults=[]),
        body=[ast.Expr(value=ast.Constant(value=value)), ast.Pass()],
        decorator_list=[],
    )
    code = compile(ast.fix_missing_locations(ast.Module(body=[function], type_ignores=[])),
                   '<source-doc-literal>', 'exec', dont_inherit=True)
    return next(item for item in code.co_consts if isinstance(item, types.CodeType)).co_consts[0]


def source_module_annotations(relative):
    """Evaluate only the pinned module's annotation expressions in source order.

    Preserve its actual future-import semantics and this interpreter's annotation
    evaluation through ModuleType/inspect; this source uses runtime typing
    objects. Names bind only canonical typing/builtin objects, ModuleType and four current
    Literal aliases. The aliases' definitions are independently covered by the
    schema declaration checks, not established by this module-metadata test.
    Assignment values, application imports/defaults and callable bodies are
    excluded. Reject any annotation expression outside the fixed type grammar.
    """
    text = pinned_source(relative)
    literals = importlib.import_module('kerykeion.schemas.literals')
    declaration = types.ModuleType('_pinned_factory_module_annotations')
    namespace = vars(declaration)
    namespace.update({'__builtins__': {}, 'Any': typing.Any, 'Dict': typing.Dict,
                      'Optional': typing.Optional, 'Tuple': typing.Tuple, 'types': types,
                      'str': str, 'int': int, 'float': float, 'tuple': tuple, 'dict': dict,
                      'type': type, 'BaseException': BaseException})
    literal_type = type(typing.Literal['annotation-metadata'])
    for name in ('HousesSystemIdentifier', 'ZodiacType', 'PerspectiveType', 'AstrologicalPoint'):
        alias = vars(literals)[name]
        if type(alias) is not literal_type or typing.get_origin(alias) is not typing.Literal:
            raise AssertionError('annotation namespace requires canonical Literal aliases')
        namespace[name] = alias
    nodes = []
    flags = 0
    for node in ast.parse(text).body:
        if isinstance(node, ast.ImportFrom) and node.module == '__future__':
            if any(alias.name != 'annotations' or alias.asname is not None for alias in node.names):
                raise AssertionError('unreviewed future declaration in annotation fixture')
            flags |= __future__.annotations.compiler_flag
        elif isinstance(node, ast.AnnAssign):
            if not isinstance(node.target, ast.Name) or node.simple != 1:
                raise AssertionError('annotation fixture requires a simple named target')
            if node.target.id.startswith('_'):
                continue
            for part in ast.walk(node.annotation):
                if type(part) not in (ast.Name, ast.Subscript, ast.Tuple, ast.Load,
                                      ast.Attribute, ast.Constant):
                    raise AssertionError('annotation fixture encountered an executable expression')
                if isinstance(part, ast.Name) and part.id not in namespace:
                    raise AssertionError('annotation fixture encountered an unreviewed type name')
                if isinstance(part, ast.Attribute) and not (
                        isinstance(part.value, ast.Name) and part.value.id == 'types'
                        and part.attr == 'ModuleType'):
                    raise AssertionError('annotation fixture encountered an unreviewed type attribute')
                if isinstance(part, ast.Constant) and part.value is not Ellipsis:
                    raise AssertionError('annotation fixture encountered an unreviewed type literal')
            nodes.append(ast.AnnAssign(target=node.target, annotation=node.annotation,
                                       value=None, simple=node.simple))
    exec(compile(ast.fix_missing_locations(ast.Module(body=nodes, type_ignores=[])),
                 '<source-module-annotations>', 'exec', flags=flags, dont_inherit=True), namespace)
    return inspect.get_annotations(declaration, eval_str=False)


class PublicFactoryClassMetadata(unittest.TestCase):
    def assert_public_doc(self, module, name, method, original):
        current = getattr(getattr(module, name), method)
        change = DOC_CHANGES.get(f'{name}.{method}')
        if change is None:
            self.assertEqual(current.__doc__, source_doc(original))
            return
        declaration = next(node for node in ast.parse(Path(module.__file__).read_text()).body
                           if isinstance(node, ast.ClassDef) and node.name == name)
        installed = source_method(declaration, method)
        self.assertEqual(current.__doc__, source_doc(installed))
        self.assertEqual(tuple(
            hashlib.sha256(ast.get_docstring(node, clean=False).encode()).hexdigest()
            for node in (original, installed)
        ), change)

    def test_subject_package_doc_export_and_relative_import_match_source(self):
        """Check the pinned package doc, export declaration and live class alias."""
        relative = 'kerykeion/astrological_subject/__init__.py'
        source = pinned_source(relative)
        self.assertEqual(hashlib.sha256(source).hexdigest(),
                         '4c3d5802e991b5ac31508cfaa699870f9392106641d37d273ca444b84a25af82')
        tree = ast.parse(source)
        self.assertEqual([type(node) for node in tree.body], [ast.Expr, ast.ImportFrom, ast.Assign])
        self.assertIs(type(tree.body[0].value), ast.Constant)
        self.assertIs(type(tree.body[0].value.value), str)
        package = importlib.import_module('kerykeion.astrological_subject')
        factory = importlib.import_module('kerykeion.astrological_subject.factory')
        doc_code = compile(ast.Module(body=[tree.body[0]], type_ignores=[]),
                           '<source-subject-package-doc>', 'exec', dont_inherit=True)
        self.assertEqual(package.__doc__, doc_code.co_consts[0])
        self.assertIs(package.AstrologicalSubjectFactory, factory.AstrologicalSubjectFactory)

        self.assertEqual(package.__all__, ast.literal_eval(tree.body[2].value))

    def test_source_doc_literals_survive_native_delegation(self):
        for dotted, name, methods, class_doc in (
            ('kerykeion.fixed_stars.factory', 'FixedStarDiscoveryFactory',
             ('find_prominent_stars',), False),
            ('kerykeion.heliacal.factory', 'HeliacalFactory',
             ('next_heliacal_rising', 'search_events'), True),
            ('kerykeion.relocated_chart.factory', 'RelocatedChartFactory',
             ('relocate',), False),
        ):
            original = source_class(dotted.replace('.', '/') + '.py', name)
            module = importlib.import_module(dotted)
            current = vars(module)[name]
            if class_doc:
                with self.subTest(target=dotted + '.' + name):
                    self.assertEqual(current.__doc__, source_doc(original))
            for method in methods:
                with self.subTest(target=dotted + '.' + name + '.' + method):
                    self.assert_public_doc(module, name, method, source_method(original, method))

    def test_subject_factory_class_and_sect_docs_preserve_pinned_literals(self):
        original = source_class(SUBJECT_MODULE, 'AstrologicalSubjectFactory')
        current = vars(importlib.import_module('kerykeion.astrological_subject.factory'))[
            'AstrologicalSubjectFactory']
        self.assertEqual(current.__doc__, source_doc(original))

    def test_subject_factory_four_docs_match_pinned_literals(self):
        """Check three public constructor doc literals and the exact seconds addition."""
        original = source_class(SUBJECT_MODULE, 'AstrologicalSubjectFactory')
        module = importlib.import_module('kerykeion.astrological_subject.factory')
        for name in (
            'from_birth_data', 'from_iso_utc_time', 'from_current_time',
        ):
            with self.subTest(target=name):
                self.assert_public_doc(module, 'AstrologicalSubjectFactory', name,
                                       source_method(original, name))

    def test_heliacal_raw_return_annotation_matches_original_declaration(self):
        declaration = source_class('kerykeion/heliacal/factory.py', 'HeliacalFactory')
        expected = ast.unparse(source_method(declaration, '_find_event').returns)
        current = vars(importlib.import_module('kerykeion.heliacal.factory'))['HeliacalFactory']
        self.assertEqual(inspect.get_annotations(current._find_event, eval_str=False)['return'], expected)

    def test_factory_module_annotations_preserve_source_order_and_types(self):
        expected = source_module_annotations('kerykeion/astrological_subject/factory.py')
        current = importlib.import_module('kerykeion.astrological_subject.factory')
        actual = {name: value for name, value in inspect.get_annotations(current, eval_str=False).items()
                  if not name.startswith('_')}
        self.assertEqual(list(actual), list(expected))
        self.assertEqual(actual, expected)


    def test_remaining_module_annotations_preserve_source_order_and_types(self):
        for dotted in ('kerykeion.heliacal.factory', 'kerykeion.mundane_aspects.factory',
                       'kerykeion.sun_times.utils', 'kerykeion.ephemeris_backend.backend'):
            with self.subTest(module=dotted):
                expected = source_module_annotations(dotted.replace('.', '/') + '.py')
                current = importlib.import_module(dotted)
                actual = {name: value for name, value in inspect.get_annotations(current, eval_str=False).items()
                          if not name.startswith('_')}
                self.assertEqual(list(actual), list(expected))
                self.assertEqual(actual, expected)


if __name__ == '__main__':
    unittest.main()
