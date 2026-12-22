"""Pinned public drawer declarations without constructing or rendering a chart.

Inspect signatures and annotations through public introspection APIs. Explicitly
quoted annotations stay strings; compiler thunks, bytecode and private native
packing routes are outside the declaration contract.
"""

import ast
import copy
import dataclasses
import hashlib
import importlib
import inspect
from pathlib import Path
import subprocess
import types
import typing
import unittest

from compatibility_paths import SOURCE_REPOSITORY

PIN = '6ed3438f9ac9bb5b3bef1d3e1386923b3caef292'
SOURCE_SHA = '4effc24faf0e5298637b2f78a7a57c8226cd13dabf15a54f23a7882f01884e76'
METHODS = ('__init__', 'generate_svg_string', 'save_svg',
           'generate_wheel_only_svg_string', 'save_wheel_only_svg_file',
           'generate_aspect_grid_only_svg_string', 'save_aspect_grid_only_svg_file',
           'set_up_theme')
DATACLASSES = {'VerticalOffsetsConfig': 9, 'ChartDimensionsConfig': 6,
               'CircleRadiiConfig': 7, 'GridPositionsConfig': 9}
RENDERER_CLASSES = ('BaseChartRenderer', 'NatalChartRenderer', 'CompositeChartRenderer',
                    'SynastryChartRenderer', 'TransitChartRenderer', 'DualReturnChartRenderer',
                    'SingleReturnChartRenderer', 'ProgressionChartRenderer', 'InfoSectionBuilder',
                    'VerticalOffsetsConfig')


def callable_declaration(node):
    """Keep a pinned method's public declaration and omit its executable body."""
    declaration = copy.deepcopy(node)
    doc = declaration.body[:1] if (isinstance(declaration.body[0], ast.Expr)
          and isinstance(declaration.body[0].value, ast.Constant)
          and type(declaration.body[0].value.value) is str) else []
    declaration.body = [*doc, ast.Pass()]
    return declaration


def source_declarations(module):
    """Compile only pinned signatures, docs and dataclass field declarations.

    The public method declarations retain their annotations, defaults and
    decorators, but have pass bodies that are never called. Anonymous omission
    defaults are reconstructed locally from their source declarations, without
    requiring their private source names to exist in the installed package.
    """
    text = subprocess.check_output(
        ['git', '-C', SOURCE_REPOSITORY, 'show',
         PIN + ':kerykeion/charts/drawer.py'], text=True,
    )
    if hashlib.sha256(text.encode()).hexdigest() != SOURCE_SHA:
        raise AssertionError('pinned drawer source identity differs')
    tree = ast.parse(text)
    futures = [node for node in tree.body if isinstance(node, ast.ImportFrom)
               and node.module == '__future__']
    owner = next(node for node in tree.body if isinstance(node, ast.ClassDef)
                 and node.name == 'ChartDrawer')
    originals = {node.name: node for node in owner.body if isinstance(node, ast.FunctionDef)
                 and node.name in METHODS}
    if set(originals) != set(METHODS):
        raise AssertionError('the pinned public drawer method declarations are required')
    methods = [callable_declaration(original) for original in originals.values()]
    # The native renderer documents the SVG transformations it implements.
    corrections_by_method = {
        '__init__': ('model fields change. Defaults to False; absent notes add nothing.',
                     'ephemeris requests are made to produce these notes. Defaults to False.'),
        'save_svg': ('for full SVG optimization.', 'for compact output.'),
    }
    for name in ('generate_svg_string', 'generate_wheel_only_svg_string',
                 'generate_aspect_grid_only_svg_string'):
        corrections_by_method[name] = ('Run the full SVG optimizer for compact output.',
                                       'Remove whitespace and quotes for compactness.')
    for method in methods:
        if method.name in corrections_by_method:
            before, after = corrections_by_method[method.name]
            doc = method.body[0].value
            if doc.value.count(before) != 1:
                raise AssertionError('the exact approved method clause is required')
            doc.value = doc.value.replace(before, after, 1)
    classes = []
    for node in tree.body:
        if isinstance(node, ast.ClassDef) and (node.name in DATACLASSES or node.name in RENDERER_CLASSES):
            declaration = copy.deepcopy(node)
            declaration.body = [
                callable_declaration(item) if isinstance(item, ast.FunctionDef) else item
                for item in declaration.body
                if isinstance(item, ast.AnnAssign)
                or isinstance(item, ast.Expr) and isinstance(item.value, ast.Constant)
                and type(item.value.value) is str
                or isinstance(item, ast.FunctionDef) and node.name in RENDERER_CLASSES
            ]
            classes.append(declaration)
    class_doc = copy.deepcopy(owner.body[0])
    if not (isinstance(class_doc, ast.Expr) and isinstance(class_doc.value, ast.Constant)
            and type(class_doc.value.value) is str):
        raise AssertionError('the pinned class docstring is required')
    # Apply the reviewed annotation substitution to the raw literal before compilation.
    # Each interpreter then applies its own docstring whitespace policy.
    corrections = (
        ('    1. **Configuration (Dataclasses)**: Immutable configuration for dimensions, radii, and\n       positions is managed through dataclasses defined at module level:',
         '    1. **Configuration (Dataclasses)**: Configuration for dimensions, radii, and\n       positions is managed through dataclasses defined at module level;\n       VerticalOffsetsConfig is mutable:'),
        ('       specific logic is handled through explicit if/elif branches for maximum clarity.',
         '       specific rendering is delegated to the renderer selected by the registry.'),
    )
    for before, after in corrections:
        if class_doc.value.value.count(before) != 1:
            raise AssertionError('the exact approved Source clause is required')
        class_doc.value.value = class_doc.value.value.replace(before, after, 1)
    classes.append(ast.ClassDef(name='ChartDrawer', bases=[], keywords=[],
                                body=[class_doc, *methods], decorator_list=[]))
    namespace = vars(module).copy()
    default_names = {
        default.id for method in originals.values()
        for default in (*method.args.defaults, *method.args.kw_defaults)
        if isinstance(default, ast.Name)
    }
    sentinels = []
    for node in tree.body:
        if not isinstance(node, (ast.Assign, ast.AnnAssign)):
            continue
        value = node.value
        if not (isinstance(value, ast.Call) and isinstance(value.func, ast.Name)
                and value.func.id == 'object' and not value.args and not value.keywords):
            continue
        targets = node.targets if isinstance(node, ast.Assign) else [node.target]
        names = [target.id for target in targets
                 if isinstance(target, ast.Name) and target.id in default_names]
        if names:
            # One source assignment supplies one shared omission default. Only
            # its public parameter positions and sharing matter, not its name.
            sentinel = object()
            sentinels.append(sentinel)
            for name in names:
                namespace[name] = sentinel
    reference = ast.fix_missing_locations(ast.Module(body=[*copy.deepcopy(futures), *classes], type_ignores=[]))
    exec(compile(reference, '<pinned-drawer-declarations>', 'exec', flags=0, dont_inherit=True), namespace)
    return originals, namespace, sentinels


class PublicChartDrawerDeclarations(unittest.TestCase):
    def attest_method(self, actual, expected, method_name, sentinels, actual_sentinels):
        """Compare public declarations, including shared omission defaults.

        Public annotation inspection evaluates canonical declarations but does
        not resolve quoted strings or execute any chart method. Private omission
        marker classes are not pinned; present opaque defaults and their sharing
        are checked separately from exact ordinary default types/values.
        """
        before = inspect.signature(expected, eval_str=False)
        after = inspect.signature(actual, eval_str=False)
        with self.subTest(contract='signature-parameter-order', method=method_name):
            self.assertEqual(tuple(after.parameters), tuple(before.parameters))
        for name, parameter in before.parameters.items():
            with self.subTest(contract='signature-defaults-and-kinds', method=method_name, parameter=name):
                candidate = after.parameters[name]
                self.assertIs(candidate.kind, parameter.kind)
                self.assertEqual(candidate.annotation, parameter.annotation)
                if any(parameter.default is sentinel for sentinel in sentinels):
                    # The private marker's implementation class is not public
                    # API. Preserve an opaque, present omission default and its
                    # sharing across generate/save, not its CPython class name.
                    self.assertIsNot(candidate.default, inspect.Parameter.empty)
                    self.assertIsNotNone(candidate.default)
                    self.assertNotIsInstance(
                        candidate.default,
                        (bool, int, float, str, bytes, list, tuple, dict, set, frozenset),
                    )
                    actual_sentinels.setdefault(parameter.default, candidate.default)
                    self.assertIs(candidate.default, actual_sentinels[parameter.default])
                else:
                    self.assertIs(type(candidate.default), type(parameter.default))
                    self.assertEqual(candidate.default, parameter.default)
        with self.subTest(contract='public-annotation-declarations', method=method_name):
            self.assertEqual(after.return_annotation, before.return_annotation)
            annotations = inspect.get_annotations(actual, eval_str=False)
            self.assertEqual(annotations, inspect.get_annotations(expected, eval_str=False))
        return after

    def test_module_declarations_match_the_pinned_source_without_rendering(self):
        module = importlib.import_module('kerykeion.charts.drawer')
        originals, reference, sentinels = source_declarations(module)
        with self.subTest(contract='approved-class-doc-two-accuracy-clauses'):
            self.assertEqual(vars(module.ChartDrawer)['__doc__'],
                             vars(reference['ChartDrawer'])['__doc__'])
        signatures = {}
        actual_sentinels = {}
        for method_name in METHODS:
            expected = vars(reference['ChartDrawer'])[method_name]
            actual = vars(module.ChartDrawer)[method_name]
            with self.subTest(contract='source-decorator-kind', method=method_name):
                self.assertIs(type(actual), type(expected))
                self.assertIs(type(actual), types.FunctionType)
            signatures[method_name] = self.attest_method(
                actual, expected, method_name, sentinels, actual_sentinels,
            )
        for method_name in METHODS[1:]:
            with self.subTest(contract='public-drawer-method-doc', method=method_name):
                self.assertEqual(
                    vars(module.ChartDrawer)[method_name].__doc__,
                    vars(reference['ChartDrawer'])[method_name].__doc__,
                )
        source_constructor = originals['__init__']
        expected = vars(reference['ChartDrawer'])['__init__']
        actual = vars(module.ChartDrawer)['__init__']
        constructor = signatures['__init__']
        with self.subTest(contract='constructor-doc'):
            self.assertEqual(actual.__doc__, expected.__doc__)
        with self.subTest(contract='canonical-default-identities'):
            before = inspect.signature(expected, eval_str=False).parameters
            after = constructor.parameters
            for key in ('colors_settings', 'celestial_points_settings', 'aspects_settings'):
                self.assertIs(after[key].default, before[key].default, key)
        for name, literal in (('style', 'KerykeionChartStyle'), ('glyph_size', 'KerykeionGlyphSize')):
            with self.subTest(contract='quoted-annotation', name=name):
                original = next(arg.annotation for arg in source_constructor.args.kwonlyargs if arg.arg == name)
                self.assertIs(type(original), ast.Constant)
                self.assertEqual(original.value, literal)
                self.assertIs(type(constructor.parameters[name].annotation), str)
                self.assertEqual(constructor.parameters[name].annotation, literal)
        total = 0
        for name, count in DATACLASSES.items():
            expected_fields = dataclasses.fields(reference[name])
            actual_fields = dataclasses.fields(vars(module)[name])
            self.assertEqual(len(expected_fields), count)
            self.assertEqual([field.name for field in actual_fields], [field.name for field in expected_fields])
            for before, after in zip(expected_fields, actual_fields, strict=True):
                with self.subTest(contract='actual-dataclass-field-type', owner=name, field=before.name):
                    self.assertTrue(before.type is int or before.type is float)
                    self.assertIs(after.type, before.type)
                with self.subTest(contract='dataclass-field-default', owner=name, field=before.name):
                    self.assertIs(type(after.default), type(before.default))
                    self.assertEqual(after.default, before.default)
                    self.assertIs(after.default_factory, before.default_factory)
            total += len(expected_fields)
        self.assertEqual(total, 31)

    def test_renderer_and_builder_methods_keep_declarations_and_inheritance(self):
        module = importlib.import_module('kerykeion.charts.drawer')
        _, reference, _ = source_declarations(module)

        def public_methods(cls):
            return {name for name in dir(cls) if not name.startswith('_')
                    and inspect.isfunction(inspect.getattr_static(cls, name))}

        inherited = 0
        for name in RENDERER_CLASSES:
            expected, actual = reference[name], vars(module)[name]
            with self.subTest(owner=name, contract='public-class-bases'):
                self.assertEqual(tuple(cls.__name__ for cls in actual.__bases__),
                                 tuple(cls.__name__ for cls in expected.__bases__))
            methods = public_methods(expected)
            self.assertEqual(public_methods(actual), methods, name)
            for method in sorted(methods):
                with self.subTest(owner=name, method=method):
                    expected_owner = next(cls for cls in expected.__mro__ if method in vars(cls))
                    actual_owner = next(cls for cls in actual.__mro__ if method in vars(cls))
                    self.assertEqual(actual_owner.__name__, expected_owner.__name__)
                    candidate = inspect.getattr_static(actual, method)
                    self.assertIs(candidate, vars(actual_owner)[method])
                    self.attest_method(candidate, vars(expected_owner)[method], method, (), {})
                    inherited += actual_owner is not actual
        self.assertGreater(inherited, 0)


class DefaultDeclarationControls(unittest.TestCase):
    """Scope narrowing must not accept changed public values or missing defaults."""

    def test_literal_and_opaque_defaults_fail_closed(self):
        def declaration(default):
            def method(value=default):
                pass
            return method

        def comparison(expected, actual, sentinels=(), sharing=None):
            class Probe(PublicChartDrawerDeclarations):
                def runTest(self):
                    self.attest_method(
                        actual, expected, 'synthetic', sentinels,
                        {} if sharing is None else sharing,
                    )
            result = unittest.TestResult()
            Probe().run(result)
            return result.wasSuccessful()

        # Ordinary public defaults still require exact type and value.
        self.assertTrue(comparison(declaration(3), declaration(3)))
        self.assertFalse(comparison(declaration(3), declaration(4)))
        self.assertFalse(comparison(declaration(3), declaration(3.0)))

        class OmissionMarker:
            pass

        source_marker, actual_marker = object(), OmissionMarker()
        expected = declaration(source_marker)
        sharing = {}
        self.assertTrue(comparison(expected, declaration(actual_marker),
                                   (source_marker,), sharing))
        self.assertTrue(comparison(expected, declaration(actual_marker),
                                   (source_marker,), sharing))
        # A different private class is allowed; losing opacity/presence or
        # changing the source-defined sharing between calls is not.
        for changed in (None, False, '', [], inspect.Parameter.empty):
            with self.subTest(changed_type=type(changed).__name__):
                self.assertFalse(comparison(expected, declaration(changed), (source_marker,)))
        self.assertFalse(comparison(expected, declaration(OmissionMarker()),
                                    (source_marker,), sharing))


class PublicChartRendererProtocolDeclarations(unittest.TestCase):
    def test_public_protocol_keeps_pinned_declaration_and_inherited_stubs(self):
        from kerykeion.charts.drawer import ChartRendererProtocol

        module = importlib.import_module('kerykeion.charts.drawer')
        source = subprocess.check_output(
            ['git', '-C', SOURCE_REPOSITORY, 'show',
             PIN + ':kerykeion/charts/drawer.py'], text=True,
        )
        self.assertEqual(hashlib.sha256(source.encode()).hexdigest(), SOURCE_SHA)
        expected = next(node for node in ast.parse(source).body
                        if isinstance(node, ast.ClassDef)
                        and node.name == 'ChartRendererProtocol')
        candidate = next(node for node in ast.parse(Path(module.__file__).read_text()).body
                         if isinstance(node, ast.ClassDef)
                         and node.name == 'ChartRendererProtocol')
        self.assertEqual(ast.dump(candidate, include_attributes=False),
                         ast.dump(expected, include_attributes=False))
        self.assertIs(module.Protocol, typing.Protocol)
        self.assertEqual(ChartRendererProtocol.__bases__, (typing.Protocol,))
        self.assertEqual(
            (ChartRendererProtocol.__name__, ChartRendererProtocol.__qualname__,
             ChartRendererProtocol.__module__),
            ('ChartRendererProtocol', 'ChartRendererProtocol', 'kerykeion.charts.drawer'),
        )
        names = ('setup_wheel', 'setup_circles', 'setup_aspects', 'setup_info_sections',
                 'setup_grids', 'setup_house_comparison', 'render')
        self.assertEqual(
            tuple(name for name, value in vars(ChartRendererProtocol).items()
                  if not name.startswith('_') and isinstance(value, types.FunctionType)),
            names,
        )
        for name in names:
            with self.subTest(contract='public-method-signature', method=name):
                method = vars(ChartRendererProtocol)[name]
                signature = inspect.signature(method, eval_str=False)
                parameters = ('self', 'template_dict')
                annotations = {'template_dict': dict, 'return': None}
                if name == 'render':
                    parameters += ('include_classic_wheel',)
                    annotations['include_classic_wheel'] = bool
                    flag = signature.parameters['include_classic_wheel']
                    self.assertIs(flag.kind, inspect.Parameter.KEYWORD_ONLY)
                    self.assertIs(flag.default, True)
                self.assertEqual(tuple(signature.parameters), parameters)
                for parameter in parameters[:2]:
                    self.assertIs(signature.parameters[parameter].kind, inspect.Parameter.POSITIONAL_OR_KEYWORD)
                    self.assertIs(signature.parameters[parameter].default, inspect.Parameter.empty)
                self.assertIs(signature.parameters['self'].annotation, inspect.Parameter.empty)
                self.assertIs(signature.parameters['template_dict'].annotation, dict)
                self.assertIsNone(signature.return_annotation)
                self.assertEqual(inspect.get_annotations(method, eval_str=False), annotations)

        class ConcreteRenderer(ChartRendererProtocol):
            pass

        marker = object()
        template = {'retained': marker}
        renderer = ConcreteRenderer()
        for name in names:
            with self.subTest(contract='inherited-stub', method=name):
                self.assertIs(getattr(ConcreteRenderer, name), vars(ChartRendererProtocol)[name])
                self.assertIsNone(getattr(renderer, name)(template))
                self.assertEqual(template, {'retained': marker})
                self.assertIs(template['retained'], marker)
        self.assertIsNone(renderer.render(template_dict=template, include_classic_wheel=False))
        with self.assertRaises(TypeError):
            ChartRendererProtocol()


if __name__ == '__main__':
    unittest.main()
