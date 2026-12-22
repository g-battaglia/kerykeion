"""Pinned report declarations and imported aliases without generating a report.

Only Source-owned annotations, signatures, compiled documentation and canonical
aliases are compared. Native report policies and implementation inventories
remain independent obligations; no application or annotation callback is called.
"""
import __future__
import ast
import copy
import hashlib
import importlib
import importlib.util
import subprocess
import types
import unittest
from unittest.mock import patch
from contextlib import ExitStack

from compatibility_paths import ROOT, SOURCE_REPOSITORY

PIN = 'f7608a1dee404afc16a440e4bf565eeeec46bcbd'
SOURCE_SHA = 'b1871b2d25233678239a78a1f4afdf895490b2b098787dfdb7a4277ea7e4e892'
ALIASES = ('ChartDataModel', 'DominantScoreModel', 'MutualReceptionModel',
           'RelationshipScoreModel', 'ZRPeriodModel')
HEADERS = ('__init__',)
PUBLIC_DOC_METHODS = ('generate_report', 'print_report')

def source_declarations(module, models):
    """Compile only pinned declarations with their original future flags.

    Defaults, decorators and annotation syntax remain verbatim AST nodes. Each
    reference body contains only its original docstring and pass. Canonical
    model objects come from the installed declaration owner, without loading
    the Source application or invoking its report, backend or annotation code.
    """
    text = subprocess.check_output(
        ['git', '-C', SOURCE_REPOSITORY, 'show',
         PIN + ':kerykeion/report/generator.py'], text=True,
    )
    if hashlib.sha256(text.encode()).hexdigest() != SOURCE_SHA:
        raise AssertionError('pinned report source identity differs')
    tree = ast.parse(text)
    futures = [copy.deepcopy(node) for node in tree.body
               if isinstance(node, ast.ImportFrom) and node.module == '__future__']
    # Private module annotations are not public declarations.
    annotations = [copy.deepcopy(node) for node in tree.body
                   if isinstance(node, ast.AnnAssign)
                   and isinstance(node.target, ast.Name)
                   and not node.target.id.startswith('_')]
    for annotation in annotations:
        annotation.value = None
    owner = next(node for node in tree.body if isinstance(node, ast.ClassDef)
                 and node.name == 'ReportGenerator')
    originals = {node.name: node for node in owner.body
                 if isinstance(node, ast.FunctionDef)
                 and node.name in (*HEADERS, *PUBLIC_DOC_METHODS)}
    if set(originals) != set((*HEADERS, *PUBLIC_DOC_METHODS)):
        raise AssertionError('all public report method declarations are required')
    methods = []
    for original in originals.values():
        method = copy.deepcopy(original)
        doc = method.body[:1] if (isinstance(method.body[0], ast.Expr)
              and isinstance(method.body[0].value, ast.Constant)
              and type(method.body[0].value.value) is str) else []
        method.body = [*doc, ast.Pass()]
        methods.append(method)
    reference_owner = copy.deepcopy(owner)
    reference_owner.body = [copy.deepcopy(owner.body[0]), *methods]
    reference = ast.fix_missing_locations(ast.Module(
        body=[copy.deepcopy(tree.body[0]), *futures, *annotations, reference_owner],
        type_ignores=[],
    ))
    namespace = vars(module).copy()
    namespace.pop('__annotations__', None)
    namespace.update({name: vars(models)[name] for name in ALIASES})
    exec(compile(reference, '<pinned-report-declarations>', 'exec',
                 flags=0, dont_inherit=True), namespace)
    return tree, originals, namespace


def projector():
    """Load the existing nonexecuting declaration projector unchanged."""
    path = ROOT / 'tools/rust_core/declarative_classes.py'
    spec = importlib.util.spec_from_file_location('report_declaration_projection', path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def raw_function(owner, name):
    """Read the stored function without invoking a caller descriptor."""
    value = vars(owner)[name]
    return value.__func__ if type(value) is staticmethod else value


class PublicReportDeclarations(unittest.TestCase):
    def test_pinned_public_declarations_and_canonical_aliases_without_report_calls(self):
        module = importlib.import_module('kerykeion.report.generator')
        models = importlib.import_module('kerykeion.schemas.models')
        native = importlib.import_module('kerykeion._native')
        declaration = projector()
        calls = []

        def no_body(*args, **kwargs):
            calls.append('native report body')
            raise AssertionError('declaration control invoked report policy')

        with ExitStack() as active:
            for name in ('report_initialize', 'report_generate', 'report_print'):
                active.enter_context(patch.object(native, name, no_body))
            tree, originals, reference = source_declarations(module, models)
            expected_owner = reference['ReportGenerator']
            actual_owner = vars(module)['ReportGenerator']
            # `originals` retains the full pinned class AST's declaration order,
            # independently of the pass-body reference used for annotations.
            with self.subTest(contract='source-class-member-order'):
                fields = type.__dict__['__dict__'].__get__(actual_owner, type(actual_owner))
                self.assertEqual(tuple(name for name in fields if name in originals),
                                 tuple(originals))
            with self.subTest(contract='module-annotation-names-and-text'):
                self.assertEqual(vars(module).get('__annotations__', {}),
                                 reference.get('__annotations__', {}))
            for name in ALIASES:
                with self.subTest(contract='canonical-import-identity', name=name):
                    self.assertIs(vars(module).get(name), vars(models)[name])
            for name in (*HEADERS, *PUBLIC_DOC_METHODS):
                expected_slot = vars(expected_owner)[name]
                actual_slot = vars(actual_owner)[name]
                with self.subTest(contract='source-decorator-kind', method=name):
                    self.assertIs(type(actual_slot), type(expected_slot))
                expected = raw_function(expected_owner, name)
                actual = raw_function(actual_owner, name)
                self.assertIs(type(expected), types.FunctionType)
                self.assertIs(type(actual), types.FunctionType)
                before = declaration.function(expected)
                after = declaration.function(actual)
                with self.subTest(contract='signature-defaults-and-kinds', method=name):
                    self.assertEqual(after['parameters'], before['parameters'])
                with self.subTest(contract='source-future-policy', method=name):
                    self.assertTrue(expected.__code__.co_flags & __future__.annotations.compiler_flag)
                    self.assertEqual(actual.__code__.co_flags & __future__.annotations.compiler_flag,
                                     expected.__code__.co_flags & __future__.annotations.compiler_flag)
                if name in HEADERS:
                    with self.subTest(contract='exact-source-annotations', method=name):
                        self.assertEqual(before['annotations']['kind'], 'dict')
                        self.assertEqual(after['annotations'], before['annotations'])
                if name in PUBLIC_DOC_METHODS:
                    with self.subTest(contract='public-method-doc', method=name):
                        self.assertEqual(actual.__doc__, expected.__doc__)
            with self.subTest(contract='module-doc'):
                self.assertEqual(module.__doc__, reference['__doc__'])
            with self.subTest(contract='class-doc'):
                self.assertEqual(actual_owner.__doc__, expected_owner.__doc__)
            with self.subTest(contract='constructor-canonical-defaults'):
                before = raw_function(expected_owner, '__init__').__kwdefaults__
                after = raw_function(actual_owner, '__init__').__kwdefaults__
                self.assertIs(after['include_aspects'], before['include_aspects'])
                self.assertIs(after['max_aspects'], before['max_aspects'])
        self.assertEqual(calls, [])


if __name__ == '__main__':
    unittest.main()
