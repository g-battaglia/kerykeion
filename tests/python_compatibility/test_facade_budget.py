"""Facade inspection tests that exercise source without importing Kerykeion."""

import ast
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import textwrap
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from tools.checks import facade_budget as budget
from tools.rust_core.architecture import inspect_python, shared_bridge_records


def register_stub(root, name):
    source = root / "crates/python/src/lib.rs"
    source.parent.mkdir(parents=True, exist_ok=True)
    source.write_text(f"""
#[pyfunction]
#[pyo3(signature = (*, value, mode=None))]
fn {name}(value: f64, mode: Option<String>) {{}}
fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {{
    module.add_function(wrap_pyfunction!({name}, module)?)
}}
""")


class NativeArchitectureTests(unittest.TestCase):
    def test_direct_factories_reject_extra_statements(self):
        records = shared_bridge_records()
        for module, names in {
            "charts/drawer.py": {"ChartDrawer.__init__"},
            "relationship_score/factory.py": {
                "RelationshipScoreFactoryV1.__init__", "RelationshipScoreFactoryV1.get_relationship_score",
                "RelationshipScoreFactory.__init__", "RelationshipScoreFactory.get_relationship_score",
            },
            "relationship_score/v2/factory.py": {
                "RelationshipScoreFactoryV2.__init__", "RelationshipScoreFactoryV2.get_relationship_score",
                "RelationshipScoreFactoryV2.first_subject", "RelationshipScoreFactoryV2.second_subject",
            },
        }.items():
            path = f"python/kerykeion/{module}"
            source = (ROOT / path).read_text()
            with self.subTest(module=module):
                self.assertFalse(names.intersection(row["symbol"] for row in inspect_python(source, path, records)))
                tree = ast.parse(source)
                for cls in (node for node in tree.body if isinstance(node, ast.ClassDef)):
                    for method in cls.body:
                        if isinstance(method, ast.FunctionDef) and f"{cls.name}.{method.name}" in names:
                            method.body.append(ast.parse("old_algorithm()").body[0])
                findings = inspect_python(ast.unparse(tree), path, records)
                self.assertEqual({r["symbol"] for r in findings if r["kind"] == "delegate_shape_mismatch"}, names)


class FacadeKeywordTests(unittest.TestCase):
    def test_registered_function_requires_exact_keywords(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            register_stub(root, "calculate")
            contract = budget.scan_native(root, budget.rust_view)
            path = "python/kerykeion/sample.py"
            for call, expected in (
                ("calculate(value=value)", set()),
                ("calculate(mode=mode, value=value)", set()),
                ("calculate(value)", {"explicit_keywords"}),
                ("calculate(VALUE=value)", {"missing_keyword", "unknown_keyword"}),
                ("calculate(**options)", {"explicit_keywords"}),
                ("calculate()", {"missing_keyword"}),
                ("unregistered(value=value)", {"native_signature"}),
            ):
                with self.subTest(call=call):
                    source = ("from kerykeion import _native as core\n"
                              f"def sample(value, mode, options): return core.{call}\n")
                    report = budget.inspect_python(source, path, native_signatures=contract)
                    self.assertEqual({row["rule"] for row in report}, expected)


class PythonBindingBudgetTests(unittest.TestCase):
    def rules(self, text, **kwargs):
        return {row["rule"] for row in budget.inspect_python(textwrap.dedent(text), "python/kerykeion/demo.py", **kwargs)}

    def test_public_explicit_delegate_and_docstring_pass(self):
        self.assertEqual(self.rules('''
            from kerykeion import _native as kernel
            def calculate(value, mode=None, *args, **kwargs):
                """Public declaration preserved."""
                return kernel.calculate(value, mode, args, kwargs)
        '''), set())
        self.assertEqual(self.rules("from . import _native\ndef go(value): return _native.go(value)"), set())
        self.assertEqual(self.rules("import kerykeion._native\ndef go(value): return kerykeion._native.go(value)"), set())

    def test_hidden_comparison_width_only_forwards_the_initial_width_hook(self):
        path = "python/kerykeion/charts/drawer.py"
        source = ("class BaseChartRenderer:\n"
                  "    def get_width_without_comparison(self) -> float:\n"
                  "        return self.get_initial_width()\n")
        self.assertFalse(budget.inspect_python(source, path))
        for changed in (
            source.replace("BaseChartRenderer", "TransitChartRenderer"),
            source.replace("get_initial_width()", "get_initial_width() + 1"),
            source.replace("get_initial_width()", "get_minimum_width(0)"),
        ):
            with self.subTest(changed=changed):
                self.assertTrue(budget.inspect_python(changed, path))

    def test_data_setup_console_boundary_is_exact_and_read_once(self):
        path = "python/kerykeion/swisseph_setup/download.py"
        source = ("import sys\nfrom kerykeion import _native\n"
                  "def main():\n    return _native.data_setup_main(sys.argv, DEFAULT_SWEPH_DOWNLOAD_DIR, sys.stdin, sys.stdout)\n")
        self.assertFalse(budget.inspect_python(source, path))
        for changed in (
            source.replace("sys.argv", "sys.modules"),
            source.replace("sys.stdout", "sys"),
            source.replace("sys.stdin", "sys.stdin.read()"),
            source.replace("sys.stdout", "(sys.stdout, sys.stdout)"),
            source.replace("sys.argv", "sys.argv[1:]"),
        ):
            with self.subTest(changed=changed):
                self.assertTrue(budget.inspect_python(changed, path))
        self.assertTrue(budget.inspect_python(source, "python/kerykeion/unrelated.py"))

    def test_data_setup_module_launcher_is_one_exact_native_delegate(self):
        path = "python/kerykeion/swisseph_setup/__main__.py"
        template = budget.ALLOWLIST[(path, "<module>", "python_control_or_state")]["template"]
        source = "import sys\nfrom kerykeion import _native\n" + template
        self.assertFalse(budget.inspect_python(source, path))
        for changed in (
            source.replace("__name__ == '__main__'", "True"),
            source.replace("_native.data_setup_main", "main"),
            source.replace("sys.argv", "sys.argv[1:]"),
            source + "\n    print('extra')\n",
            source + "\nelse:\n    main()\n",
        ):
            with self.subTest(changed=changed):
                self.assertTrue(budget.inspect_python(changed, path))
        self.assertTrue(budget.inspect_python(source, "python/kerykeion/unrelated.py"))

    def test_pydantic_enum_exception_and_protocol_declarations_pass(self):
        self.assertEqual(self.rules('''
            from pydantic import BaseModel, ConfigDict, Field, field_validator
            from typing import Protocol, Literal
            from enum import Enum
            from kerykeion import _native
            __all__ = ["Model", "Mode", "Renderer", "PublicError"]
            Options = Literal["a", "b"]
            TABLE = {"a": [1, 2], "b": (3, 4)}
            class Mode(Enum):
                A = "a"
            class Model(BaseModel):
                model_config = ConfigDict(frozen=True)
                items: list[int] = Field(default_factory=list)
                @field_validator("items")
                @classmethod
                def validate_items(cls, value):
                    return _native.validate_items(value)
            class Renderer(Protocol):
                def render(self, data: Model) -> str: ...
            class PublicError(Exception):
                pass
        '''), set())

    def test_pydantic_configuration_does_not_admit_initialization_helpers(self):
        self.assertIn("initialization_logic", self.rules('''
            from pydantic import BaseModel, ConfigDict
            class Model(BaseModel):
                model_config = ConfigDict(frozen=calculate())
        '''))

    def test_public_field_docstrings_do_not_admit_executable_class_bodies(self):
        source = '''
            from pydantic import BaseModel, Field
            class Event(BaseModel):
                stamp: str = Field(...)
                """UTC stamp of the public event."""
        '''
        self.assertFalse(self.rules(source))
        for changed in (
            source.replace('"""UTC stamp of the public event."""', 'describe_field()'),
            source.replace('"""UTC stamp of the public event."""', 'f"UTC {compute()}"'),
            source.replace('Field(...)', 'compute()'),
            source.replace('stamp:', '_stamp:'),
            source.replace('stamp: str = Field(...)', 'pass'),
        ):
            with self.subTest(changed=changed):
                self.assertTrue(self.rules(changed))

    def test_canonical_node_alias_validator_has_only_an_exact_exception(self):
        path = "python/kerykeion/planetary_nodes/factory.py"
        key = (path, "PlanetaryNodeModel._derive_generic_apsides", "private_function")
        template = budget.ALLOWLIST[key]["template"]
        template = template.replace("\n    return", '\n    """Expose the generic apsis aliases."""\n    return', 1)
        source = ("from kerykeion import _native\n"
                  "from pydantic import BaseModel, model_validator\n"
                  "class PlanetaryNodeModel(BaseModel):\n" + textwrap.indent(template, "    "))
        self.assertFalse(budget.inspect_python(source, path))
        for changed in (source.replace("_native.nodes_derive_aliases(_class=cls, value=data)", "_native.nodes_derive_aliases(_class=cls, value=data + 1)"),
                        source.replace("_native.nodes_derive_aliases", "another_helper"),
                        source.replace("mode='before'", "mode='after'")):
            self.assertTrue(budget.inspect_python(changed, path))
        self.assertTrue(budget.inspect_python(source, "python/kerykeion/unrelated.py"))

    def test_exact_schema_type_only_exports_do_not_admit_executable_branches(self):
        path = "python/kerykeion/schemas/__init__.py"
        key = (path, "<module>", "python_control_or_state")
        template = budget.ALLOWLIST[key]["template"]
        source = "from typing import TYPE_CHECKING\n" + template
        self.assertFalse(budget.inspect_python(source, path))
        self.assertTrue(budget.inspect_python(source, "python/kerykeion/unrelated.py"))
        for changed in (
            source.replace("if TYPE_CHECKING:", "if True:"),
            source.replace("if TYPE_CHECKING:", "if calculate():"),
            source + "\nelse:\n    calculate()\n",
            source + "\n    calculate()\n",
            source.replace("LunationModel, LunationsCollectionModel", "LunationModel, _private"),
        ):
            with self.subTest(changed=changed):
                self.assertTrue(budget.inspect_python(changed, path))

    def test_canonical_model_validators_have_exact_declaration_exceptions(self):
        import ast
        path = "python/kerykeion/schemas/models.py"
        entries = [(key, entry) for key, entry in budget.ALLOWLIST.items()
                   if key[0] == path and key[2] == "private_function"]
        self.assertEqual(len(entries), 9)
        for key, entry in entries:
            template = entry["template"]
            method = ast.parse(template).body[0]
            source = ("from kerykeion import _native\nfrom pydantic import BaseModel, field_validator, model_validator\n"
                      + "class " + key[1].split(".")[0] + "(BaseModel):\n" + textwrap.indent(template, "    "))
            with self.subTest(symbol=key[1]):
                self.assertFalse(budget.inspect_python(source, path))
                self.assertTrue(budget.inspect_python(source, "python/kerykeion/unrelated.py"))
                native_call = next(node.func.attr for node in ast.walk(method)
                                   if isinstance(node, ast.Call)
                                   and isinstance(node.func, ast.Attribute)
                                   and isinstance(node.func.value, ast.Name)
                                   and node.func.value.id == "_native")
                self.assertTrue(budget.inspect_python(source.replace("_native." + native_call, "calculate"), path))
                self.assertTrue(budget.inspect_python(source + "\n    def _extra(self): return _native.other(self)\n", path))

    def test_literal_public_constant_documentation_keeps_independent_checks(self):
        for declaration in ("TABLE = {'Sun': 0}", "OPTION: Literal['a'] = 'a'", "A = B = 1"):
            source = declaration + '\n"Documented public data."\n'
            self.assertFalse(self.rules(source))
            for changed in (source.replace('"Documented public data."', 'describe()'),
                            source.replace('"Documented public data."', 'f"{compute()}"'),
                            source.replace(declaration, 'pass'),
                            source.replace(declaration, '_PRIVATE = 1'),
                            source.replace(declaration, 'VALUE = compute()')):
                self.assertTrue(self.rules(changed))

    def test_private_function_class_and_state_are_independent_findings(self):
        rules = self.rules('''
            from kerykeion import _native
            _CACHE = {}
            class _Helper: pass
            def _helper(value): return _native.helper(value)
        ''')
        self.assertTrue({"private_function", "private_class", "private_state"} <= rules)

    def test_exact_settings_annotations_do_not_admit_private_executors(self):
        path = "python/kerykeion/settings/chart_defaults.py"
        entries = [(key, entry) for key, entry in budget.ALLOWLIST.items()
                   if key[0] == path and key[2] == "private_class"]
        self.assertEqual(len(entries), 4)
        for key, entry in entries:
            source = entry["template"]
            with self.subTest(symbol=key[1]):
                self.assertFalse(budget.inspect_python(source, path))
                self.assertTrue(budget.inspect_python(source, "python/kerykeion/unrelated.py"))
                self.assertTrue(budget.inspect_python(source + "\n    value = calculate()\n", path))
                self.assertTrue(budget.inspect_python(source + "\n    def run(self): return 1\n", path))
                self.assertTrue(budget.inspect_python(source.replace("TypedDict", "RuntimeBase"), path)
                                if "TypedDict" in source else
                                budget.inspect_python(source.replace("total=False", "total=True"), path))

    def test_exact_subject_public_tables_do_not_admit_python_computation(self):
        path = "python/kerykeion/astrological_subject/factory.py"
        entries = [(key, entry) for key, entry in budget.ALLOWLIST.items()
                   if key[0] == path and key[2] in {"initialization_logic", "private_import"}]
        self.assertEqual(len(entries), 2)
        for key, entry in entries:
            source = "from kerykeion import _native\n" + entry["template"]
            with self.subTest(symbol=key[1]):
                self.assertFalse(budget.inspect_python(source, path))
                self.assertTrue(budget.inspect_python(source, "python/kerykeion/unrelated.py"))
                self.assertTrue(budget.inspect_python(source + "\n_PRIVATE = calculate()", path))
        native_table = "from kerykeion import _native\nARABIC_PARTS_CONFIG = {'day_formula': _native.arabic_fortune_day}"
        self.assertFalse(budget.inspect_python(native_table, path))
        self.assertTrue(budget.inspect_python(native_table.replace("_native.arabic_fortune_day", "lambda asc, sun, moon: asc + moon - sun"), path))

    def test_canonical_planet_alias_is_used_only_for_the_single_public_declaration(self):
        path = "python/kerykeion/astrological_subject/factory.py"
        imported = budget.ALLOWLIST[(path, "_STANDARD_PLANETS_CANONICAL", "private_import")]["template"]
        declaration = "STANDARD_PLANETS = dict(_STANDARD_PLANETS_CANONICAL)"
        source = imported + "\n" + declaration
        self.assertFalse(budget.inspect_python(source, path))
        for extra in ("\nOTHER = _STANDARD_PLANETS_CANONICAL",
                      "\ndef run(): return _STANDARD_PLANETS_CANONICAL",
                      "\nSTANDARD_PLANETS = dict(_STANDARD_PLANETS_CANONICAL)"):
            self.assertIn("private_import_runtime_use", {
                row["rule"] for row in budget.inspect_python(source + extra, path)})
        self.assertTrue(budget.inspect_python(source.replace(declaration,
            "STANDARD_PLANETS = mutate(_STANDARD_PLANETS_CANONICAL)"), path))

    def test_private_imports_and_shadow_native_objects_do_not_pass(self):
        self.assertIn("private_import", self.rules("from typing import Protocol as _Protocol"))
        self.assertIn("not_native_delegate", self.rules("def go(_native, value): return _native.go(value)"))
        self.assertIn("not_native_delegate", self.rules("from kerykeion import _native\ndef go(_native, value): return _native.go(value)"))
        self.assertIn("native_handle_rebind", self.rules("from kerykeion import _native as kernel\nkernel = replacement"))

    def test_private_pydantic_validator_needs_an_exact_exception(self):
        self.assertIn("private_function", self.rules('''
            from pydantic import BaseModel, field_validator
            from kerykeion import _native
            class Model(BaseModel):
                @field_validator("value")
                def _validate(value): return _native.validate(value)
        '''))

    def test_python_computation_and_multiple_statements_fail(self):
        for body in ("return value + 1", "value += 1; return _native.go(value)",
                     "if value: return _native.go(value)", "pass"):
            with self.subTest(body=body):
                self.assertIn("not_native_delegate", self.rules("from kerykeion import _native\ndef go(value):\n    " + body))

    def test_native_arguments_cannot_hide_calls_arithmetic_or_field_reads(self):
        for argument in ("int(value)", "value + 1", "value.field", "[x for x in value]", "lambda: value"):
            with self.subTest(argument=argument):
                self.assertIn("computed_native_argument", self.rules(
                    "from kerykeion import _native\ndef go(value): return _native.go(" + argument + ")"))

    def test_namespace_and_imported_modules_cannot_be_native_operands(self):
        self.assertIn("namespace_argument", self.rules('''
            from kerykeion import _native
            def go(value): return _native.go(globals(), value)
        '''))
        self.assertIn("module_argument", self.rules('''
            import math as arithmetic
            from kerykeion import _native
            def go(value): return _native.go(arithmetic, value)
        '''))

    def test_resolvable_from_imported_module_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "kerykeion/utilities").mkdir(parents=True)
            (root / "kerykeion/utilities/__init__.py").write_text("")
            self.assertIn("module_argument", self.rules('''
                from kerykeion import _native, utilities
                def go(value): return _native.go(value, utilities)
            ''', package_root=root))

    def test_cache_nested_executor_and_module_control_fail(self):
        self.assertIn("python_cache", self.rules('''
            from functools import lru_cache
            from kerykeion import _native
            @lru_cache(maxsize=4)
            def go(value): return _native.go(value)
        '''))
        self.assertIn("nested_executor", self.rules('''
            def go(value):
                def nested(): return value
                return nested()
        '''))
        self.assertIn("python_control_or_state", self.rules("if ready:\n    TABLE = {}"))
        self.assertIn("decorator_logic", self.rules('''
            from kerykeion import _native
            @arbitrary_executor
            def go(value): return _native.go(value)
        '''))

    def test_public_native_constant_does_not_waive_namespace_inputs(self):
        self.assertIn("namespace_argument", self.rules('''
            from kerykeion import _native
            PUBLIC_DATA = _native.table(globals())
        '''))

    def test_allowlist_requires_exact_path_symbol_rule_reason_and_ast(self):
        entry = {("python/kerykeion/demo.py", "_TOKEN", "private_state"):
                 {"reason": "Exact immutable declaration needed by this fixture.", "template": "_TOKEN = 7"}}
        self.assertEqual(self.rules("_TOKEN = 7", allowlist=entry), set())
        self.assertIn("private_state", self.rules("_TOKEN = 8", allowlist=entry))
        entry[("python/kerykeion/demo.py", "_TOKEN", "private_state")]["reason"] = ""
        self.assertIn("invalid_allowlist", self.rules("_TOKEN = 7", allowlist=entry))
        wildcard = {("*", "_TOKEN", "private_state"): {"reason": "not exact", "template": "_TOKEN = 7"}}
        self.assertIn("invalid_allowlist", self.rules("_TOKEN = 7", allowlist=wildcard))

    def test_public_glyph_profiles_admit_only_the_exact_data_declaration(self):
        path = "python/kerykeion/charts/draw_modern.py"
        key = (path, "GLYPH_SIZE_PROFILES", "initialization_logic")
        template = budget.ALLOWLIST[key]["template"]
        self.assertFalse(budget.inspect_python(template, path))
        for changed in (
            template.replace("ClusterProfile(", "execute_policy(", 1),
            template.replace("0.163296", "calculate_scale()", 1),
        ):
            with self.subTest(changed=changed):
                self.assertTrue(budget.inspect_python(changed, path))

    def test_canonical_drawer_declarations_cannot_hide_changed_initialization(self):
        path = "python/kerykeion/charts/drawer.py"
        for key, entry in budget.ALLOWLIST.items():
            if key[0] != path or key[2] not in {"initialization_logic", "private_import"}:
                continue
            original = entry["template"]
            self.assertFalse(budget.inspect_python(original, path))
            changed = (original.replace("()", "(execute_policy())")
                       if "()" in original else original.replace(
                           "kerykeion.settings.chart_defaults", "kerykeion.private_executor"))
            self.assertTrue(budget.inspect_python(changed, path))

    def test_renderer_state_seam_cannot_add_a_python_call(self):
        path = "python/kerykeion/charts/drawer.py"
        source = (ROOT / path).read_text()
        self.assertFalse(budget.inspect_python(source, path))
        start = source.index("class BaseChartRenderer:")
        changed = source[:start] + source[start:].replace(
            "self.drawer = drawer", "self.drawer = custom_policy(drawer)", 1)
        self.assertEqual({row["symbol"] for row in budget.inspect_python(changed, path)},
                         {"BaseChartRenderer.__init__"})

    def test_public_qualified_configuration_is_exact_and_read_once(self):
        path = "python/kerykeion/chart_data/factory.py"
        field = "kerykeion.relationship_score.factory.DESTINY_SIGN_POINTS"
        source = ('from kerykeion import _native\nimport kerykeion.relationship_score.factory\n'
                  'def run(value): return _native.run(value, ' + field + ')\n')
        self.assertFalse(budget.inspect_python(source, path))
        self.assertFalse(budget.inspect_python(source.replace(field + ')', '(' + field + ',))'), path))
        for bad in (field.replace("DESTINY_SIGN_POINTS", "_state"),
                    field + "()", "kerykeion.relationship_score.factory"):
            with self.subTest(bad=bad):
                self.assertTrue(budget.inspect_python(source.replace(field, bad), path))
        duplicate = source.replace(field + ')', field + ', ' + field + ')')
        self.assertIn("repeated_configuration_read", {
            row["rule"] for row in budget.inspect_python(duplicate, path)})
        self.assertTrue(budget.inspect_python(source, "python/kerykeion/unrelated.py"))
        namespace = source.replace(field + ')', '(kerykeion.relationship_score.factory,))')
        self.assertIn("module_argument", {row["rule"] for row in budget.inspect_python(namespace, path)})

    def test_source_private_annotation_alias_cannot_cross_native_boundary(self):
        path = "python/kerykeion/aspects/utils.py"
        entry = budget.ALLOWLIST[(path, "_CelestialPointSetting", "private_import")]
        source = ('from kerykeion import _native\n' + entry["template"] + '\n'
                  'def points(value: list[_CelestialPointSetting]): return _native.points(value)\n')
        self.assertFalse(budget.inspect_python(source, path))
        changed = source.replace('_native.points(value)', '_native.points(value, _CelestialPointSetting)')
        self.assertIn("private_import_runtime_use", {row["rule"] for row in budget.inspect_python(changed, path)})
        wrong_import = source.replace('kerykeion.settings.chart_defaults', 'kerykeion.private_executor')
        self.assertIn("private_import", {row["rule"] for row in budget.inspect_python(wrong_import, path)})

    def test_datetime_annotation_alias_is_exact_and_never_runtime_data(self):
        path = "python/kerykeion/utilities/core.py"
        declaration = "from datetime import datetime, timedelta, timezone, tzinfo as _tzinfo"
        source = ("from kerykeion import _native\n" + declaration + "\n"
                  "def parse(value, zone: _tzinfo = None) -> datetime:\n"
                  "    return _native.parse(value, zone)\n")
        self.assertFalse(budget.inspect_python(source, path))
        for changed in (
            source.replace("_native.parse(value, zone)", "_native.parse(value, zone, _tzinfo)"),
            source.replace("tzinfo as _tzinfo", "datetime as _tzinfo"),
            source.replace("from datetime import", "from private_executor import"),
        ):
            with self.subTest(source=changed):
                self.assertTrue(budget.inspect_python(changed, path))
        self.assertTrue(budget.inspect_python(source, "python/kerykeion/unrelated.py"))

    def test_predictive_configuration_reads_are_exact_and_single(self):
        for path in ("python/kerykeion/secondary_progressions/factory.py",
                     "python/kerykeion/secondary_progressions/solar_arc.py"):
            for field in budget.PUBLIC_CONFIGURATION_ARGUMENTS[path]["paths"]:
                with self.subTest(path=path, field=field):
                    module = field.rsplit(".", 1)[0]
                    source = ("from kerykeion import _native\nimport " + module + "\n"
                              "def run(value): return _native.run(value, " + field + ")\n")
                    self.assertFalse(budget.inspect_python(source, path))
                    for bad in (field + "()", module, module + "._state"):
                        self.assertTrue(budget.inspect_python(source.replace(field, bad), path))
                    duplicate = source.replace(field + ")", field + ", " + field + ")")
                    self.assertIn("repeated_configuration_read", {
                        row["rule"] for row in budget.inspect_python(duplicate, path)})
                    self.assertTrue(budget.inspect_python(source, "python/kerykeion/unrelated.py"))

    def test_void_of_course_configuration_is_exact_and_read_once(self):
        path = "python/kerykeion/void_of_course_moon/factory.py"
        for field in ("voc_utils.VOC_BODIES", "voc_utils.PTOLEMAIC_ASPECTS"):
            with self.subTest(field=field):
                source = ("from kerykeion import _native\n"
                          "from kerykeion.void_of_course_moon import utils as voc_utils\n"
                          "def run(value): return _native.run(value, " + field + ")\n")
                self.assertFalse(budget.inspect_python(source, path))
                for bad in ("voc_utils", "voc_utils._state", field + "()", field + ", " + field):
                    self.assertTrue(budget.inspect_python(source.replace(field + ")", bad + ")"), path))
                self.assertTrue(budget.inspect_python(source, "python/kerykeion/unrelated.py"))

    def test_return_public_body_table_is_a_single_leaf_read(self):
        path = "python/kerykeion/planetary_returns/factory.py"
        source = ("from kerykeion import _native\n"
                  "import kerykeion.astrological_subject.factory as astrological_subject_factory\n"
                  "def run(value): return _native.run(value, astrological_subject_factory.STANDARD_PLANETS)\n")
        self.assertFalse(budget.inspect_python(source, path))
        for replacement in ("astrological_subject_factory", "astrological_subject_factory._state",
                            "astrological_subject_factory.STANDARD_PLANETS()",
                            "astrological_subject_factory.STANDARD_PLANETS, astrological_subject_factory.STANDARD_PLANETS"):
            self.assertTrue(budget.inspect_python(source.replace(
                "astrological_subject_factory.STANDARD_PLANETS)", replacement + ")"), path))
        self.assertTrue(budget.inspect_python(source, "python/kerykeion/unrelated.py"))

    def test_source_return_sentinel_requires_the_exact_declaration(self):
        path = "python/kerykeion/planetary_returns/factory.py"
        source = "from typing import Any\n_UNSET: Any = object()\n"
        self.assertFalse(budget.inspect_python(source, path))
        for changed in (source.replace("object()", "object(1)"),
                        source.replace("object()", "[]"), source.replace("_UNSET", "_OTHER")):
            self.assertTrue(budget.inspect_python(changed, path))
        self.assertTrue(budget.inspect_python(source, "python/kerykeion/unrelated.py"))

    def test_direction_public_tables_are_exact_single_entry_reads(self):
        path = "python/kerykeion/primary_directions/factory.py"
        prefix = ("from kerykeion import _native\n"
                  "from kerykeion.primary_directions.factory import PrimaryDirectionsFactory\n"
                  "import kerykeion.astrological_subject.factory as astrological_subject_factory\n")
        for field in budget.PUBLIC_CONFIGURATION_ARGUMENTS[path]["paths"]:
            source = prefix + "def run(value): return _native.run(value, " + field + ")\n"
            self.assertFalse(budget.inspect_python(source, path))
            for changed in (field + "()", field.rsplit(".", 1)[0] + "._state",
                            field + ", " + field):
                self.assertTrue(budget.inspect_python(source.replace(field + ")", changed + ")"), path))
            self.assertTrue(budget.inspect_python(source, "python/kerykeion/unrelated.py"))

    def test_midpoint_public_settings_are_exact_single_entry_reads(self):
        path = "python/kerykeion/midpoints/factory.py"
        prefix = ("from kerykeion import _native\n"
                  "from kerykeion.predictive import utils as predictive_utils\n")
        for field in budget.PUBLIC_CONFIGURATION_ARGUMENTS[path]["paths"]:
            source = prefix + "def run(value): return _native.run(value, " + field + ")\n"
            self.assertFalse(budget.inspect_python(source, path))
            for changed in (field + "()", "predictive_utils", "predictive_utils._state",
                            field + ", " + field):
                self.assertTrue(budget.inspect_python(source.replace(field + ")", changed + ")"), path))
            self.assertTrue(budget.inspect_python(source, "python/kerykeion/unrelated.py"))

    def test_moon_public_configuration_is_exact_single_entry_reads(self):
        path = "python/kerykeion/moon_phase_details/factory.py"
        prefix = ("from kerykeion import _native\n"
                  "from kerykeion.moon_phase_details import utils as moon_utils\n")
        for field in budget.PUBLIC_CONFIGURATION_ARGUMENTS[path]["paths"]:
            source = prefix + "def run(value): return _native.run(value, " + field + ")\n"
            self.assertFalse(budget.inspect_python(source, path))
            for changed in (field + "()", "moon_utils", "moon_utils._state",
                            field + ", " + field):
                self.assertTrue(budget.inspect_python(source.replace(field + ")", changed + ")"), path))
            self.assertTrue(budget.inspect_python(source, "python/kerykeion/unrelated.py"))

    def test_sun_public_configuration_is_exact_single_entry_reads(self):
        prefix = ("from kerykeion import _native\n"
                  "from kerykeion.moon_phase_details import utils as moon_utils\n")
        for path in ("python/kerykeion/sun_times/factory.py",
                     "python/kerykeion/sun_times/utils.py",
                     "python/kerykeion/lunations/factory.py"):
            for field in budget.PUBLIC_CONFIGURATION_ARGUMENTS[path]["paths"]:
                with self.subTest(path=path, field=field):
                    source = prefix + "def run(value): return _native.run(value, " + field + ")\n"
                    self.assertFalse(budget.inspect_python(source, path))
                    for changed in (field + "()", "moon_utils", "moon_utils._state",
                                    field + ", " + field):
                        self.assertTrue(budget.inspect_python(
                            source.replace(field + ")", changed + ")"), path))
                    self.assertTrue(budget.inspect_python(source, "python/kerykeion/unrelated.py"))

    def test_planetary_hour_configuration_is_exact_single_entry_reads(self):
        path = "python/kerykeion/planetary_hours/factory.py"
        prefix = ("from kerykeion import _native\n"
                  "from kerykeion.planetary_hours import utils as hour_utils\n"
                  "from kerykeion.moon_phase_details import utils as moon_utils\n")
        for field in budget.PUBLIC_CONFIGURATION_ARGUMENTS[path]["paths"]:
            with self.subTest(field=field):
                source = prefix + "def run(value): return _native.run(value, " + field + ")\n"
                self.assertFalse(budget.inspect_python(source, path))
                module = field.split(".")[0]
                for changed in (field + "()", module, module + "._state", field + ", " + field):
                    self.assertTrue(budget.inspect_python(
                        source.replace(field + ")", changed + ")"), path))
                self.assertTrue(budget.inspect_python(source, "python/kerykeion/unrelated.py"))


class RustBindingBudgetTests(unittest.TestCase):
    def rules(self, text):
        return {r["rule"] for r in budget.inspect_pyo3(textwrap.dedent(text), "crates/python/src/demo.rs")}

    def test_timezone_configuration_exception_is_exact_and_single(self):
        path = "crates/python/src/host_timezone_bridge.rs"
        read = 'py.import("zoneinfo")?.getattr("TZPATH")?'
        allowed = 'fn python_paths(py: Python) { let paths = ' + read + '; }'
        self.assertFalse(budget.inspect_pyo3(allowed, path))
        for text, filename in (
            (allowed, "crates/python/src/demo.rs"),
            (allowed.replace("python_paths", "calculation"), path),
            (allowed.replace(read, 'object.getattr("TZPATH")?'), path),
            (allowed.replace("; }", "; let second = " + read + "; }"), path),
        ):
            with self.subTest(text=text, filename=filename):
                self.assertIn("public_configuration_read", {
                    row["rule"] for row in budget.inspect_pyo3(text, filename)})
        self.assertIn("private_python_read", self.rules('py.import("zoneinfo._tzpath")?;'))
        entry = budget.PUBLIC_CONFIGURATION_READS[(path, "python_paths", "zoneinfo.TZPATH")]
        self.assertEqual(entry["reason"], "OD-1 public configuration read at entry")

    def test_host_value_associated_type_and_alias_fail(self):
        for declaration in ("type Value = Bound<'py, PyAny>;", "type Object = Py<PyAny>; type Value = Object;"):
            with self.subTest(declaration=declaration):
                self.assertIn("host_object_trait_impl", self.rules("impl<'py> CorePolicy for Host<'py> {" + declaration + "}"))

    def test_host_value_in_inherited_trait_signature_fails(self):
        self.assertIn("host_object_trait_impl", self.rules('''
            impl CorePolicy for Host {
                fn field(&self, value: &Bound<'_, PyAny>) -> PyResult<Bound<'_, PyAny>> { value.clone() }
            }
        '''))

    def test_typed_backend_renderer_and_pyo3_conversions_pass(self):
        self.assertEqual(self.rules('''
            struct Adapter { callback: Py<PyAny> }
            impl Backend for Adapter {
                type Error = PyErr;
                fn position(&self, day: f64, body: Body) -> Result<Position, PyErr> {
                    let typed = Position::new(day, body);
                    Ok(typed)
                }
            }
            impl Renderer for Adapter { fn render(&self, value: &Chart) -> Result<String, Error> { typed::render(value) } }
            impl IntoPyObject<'_> for Position { type Output = Bound<'_, PyAny>; }
            fn native_algorithm(value: Vec<f64>) -> f64 { typed::sum(value) }
        '''), set())

    def test_embedded_source_and_executors_fail(self):
        for snippet in ('PyModule::from_code(py, code, name, name);', 'py.eval(code, None, None);',
                        'compile_declaration(py, source);', 'PyModule::from_code(py, c"def f():\\n return 1\\n", name, name);',
                        'object.getattr("exec")?;'):
            with self.subTest(snippet=snippet):
                self.assertIn("embedded_python", self.rules(snippet))

    def test_public_docs_error_prose_and_typed_set_population_pass(self):
        self.assertEqual(self.rules('''
            const DOC: &str = "class Foo represents a public object.\\nExample: def calculate(value)";
            fn convert(value: &Bound<'_, PyAny>) -> PyResult<Bound<'_, PySet>> {
                let output = PySet::empty(value.py())?;
                output.add(value)?;
                Ok(output)
            }
            fn error() -> Error { Error::new("expected class Foo, got a different type") }
        '''), set())

    def test_global_private_code_metadata_and_computation_import_fail(self):
        for snippet, rule in (
            ('source_global(&namespace, "value")?;', "python_global_read"),
            ('PyEval_GetGlobals();', "python_global_read"),
            ('module.dict();', "python_global_read"),
            ('value.getattr("_private")?;', "private_python_read"),
            ('value.getattr("__code__")?;', "python_code_metadata"),
            ('let name = "owner.<locals>.callback";', "python_code_metadata"),
            ('py.import("math")?;', "python_computation_import"),
            ('Objects::global(self, "min")?;', "python_computation_lookup"),
        ):
            with self.subTest(snippet=snippet): self.assertIn(rule, self.rules(snippet))

    def test_python_arithmetic_and_numeric_c_api_fail(self):
        self.assertIn("python_arithmetic", self.rules('''
            fn subtract(left: &Bound<'_, PyAny>, right: &Bound<'_, PyAny>) -> PyResult<Bound<'_, PyAny>> {
                left.sub(right)
            }
        '''))
        self.assertIn("python_arithmetic", self.rules("unsafe { PyNumber_Add(a, b) };"))
        self.assertNotIn("python_arithmetic", self.rules("unsafe { PyNumber_Check(a) };"))
        adapter = """fn utility_distribute_percentages_to_100() {
            unsafe { pyo3::ffi::PyNumber_ToBase(value.as_ptr(), 16) };
        }"""
        path = "crates/python/src/numeric_utilities.rs"
        self.assertFalse(budget.inspect_pyo3(adapter, path))
        self.assertTrue(budget.inspect_pyo3(adapter.replace("16", "10"), path))
        self.assertTrue(budget.inspect_pyo3(adapter.replace("percentages", "shares"), path))
        self.assertTrue(budget.inspect_pyo3(adapter, "crates/python/src/unrelated.rs"))

    def test_runtime_emulation_is_distinct_from_safe_callback_traversal(self):
        for snippet in ("value.get_refcnt(py);", "PyEval_GetFrame();", 'py.import("gc")?;', 'sys.getattr("getrefcount")?;',
                        "pyo3::ffi::PyErr_GetHandledException();", "pyo3::ffi::PyErr_SetHandledException(value);",
                        'pyo3::ffi::Py_EnterRecursiveCall(c"".as_ptr());', "pyo3::ffi::Py_LeaveRecursiveCall();"):
            with self.subTest(snippet=snippet): self.assertIn("python_runtime_emulation", self.rules(snippet))
        self.assertEqual(self.rules('''
            struct Callback { value: Py<PyAny> }
            impl Callback { fn __traverse__(&self, visit: PyVisit) -> Result<(), PyTraverseError> { visit.call(&self.value) } }
        '''), set())

    def test_comments_strings_and_cfg_test_cannot_spoof_production_code(self):
        self.assertEqual(self.rules('''
            // PyModule::from_code(py, source);
            /* nested /* source_global(...) */ comment */
            const URI: &str = r###"https://local.invalid/*not a comment*/"###;
            #[cfg(test)] mod tests { fn fixture() { py.eval(source, None, None); } }
        '''), set())
        self.assertIn("embedded_python", self.rules('''
            let value = r##" // /* "##;
            py.eval(source, None, None);
        '''))
        self.assertIn("embedded_python", self.rules('''
            #[cfg(any(test, feature = "production"))] mod owner { fn f() { py.eval(code, None, None); } }
        '''))


class CoreInventoryTests(unittest.TestCase):
    HOST = """pub trait Objects { type Value: Clone; type Error;
        fn global(&self, name: &str) -> Result<Self::Value, Self::Error>;
        fn truth(&self, value: &Self::Value) -> Result<bool, Self::Error>; }
    """

    def test_opaque_motion_arithmetic_and_comparisons_are_host_protocols(self):
        inventory = budget.core_inventory({"src/motion_policy.rs": """
            trait Access { type Value: Clone; type Error;
                fn abs(&self, value: &Self::Value) -> Result<Self::Value, Self::Error>;
                fn band(&self, value: &Self::Value, name: &str) -> Result<Self::Value, Self::Error>;
                fn less(&self, left: &Self::Value, right: &Self::Value) -> Result<bool, Self::Error>;
            }
        """})
        self.assertEqual([row["path"] for row in inventory], ["src/motion_policy.rs"])

    def test_actual_opaque_interface_inheritance_and_consumers_are_listed(self):
        inventory = budget.core_inventory({
            "src/lib.rs": '#[path="policy/base.rs"] pub mod base; pub mod child; pub mod consumer;',
            "src/policy/base.rs": self.HOST,
            "src/child.rs": "use crate::base::Objects; pub trait Details: Objects { fn finish(&self) -> Self::Value; }",
            "src/consumer.rs": "use crate::child::Details; pub fn run<P: Details>(p: &P) { p.finish(); }",
        })
        self.assertEqual({r["path"] for r in inventory}, {"src/policy/base.rs", "src/child.rs", "src/consumer.rs"})
        child = next(r for r in inventory if r["path"] == "src/child.rs")
        self.assertEqual(child["traits"][0]["via"], ["base::Objects"])

    def test_inherited_opaque_values_activate_child_lookup_primitives(self):
        inventory = budget.core_inventory({
            "src/lib.rs": "pub mod values; pub mod lookup; pub mod consumer;",
            "src/values.rs": "pub trait Values { type Value: Clone; type Error; }",
            "src/lookup.rs": """
                use crate::values::Values;
                pub trait Namespace: Values {
                    fn global(&self, name: &str) -> Result<Self::Value, Self::Error>;
                }
            """,
            "src/consumer.rs": """
                use crate::lookup::Namespace;
                pub fn run<P: Namespace>(host: &P) { host.global("math"); }
            """,
        })
        self.assertEqual({row["path"] for row in inventory},
                         {"src/lookup.rs", "src/consumer.rs"})
        lookup = next(row for row in inventory if row["path"] == "src/lookup.rs")
        self.assertEqual(lookup["traits"][0]["opaque_types"], ["Value"])

    def test_generic_typed_backends_extensions_and_models_are_not_host_policies(self):
        sources = {"src/typed.rs": """
            pub trait Backend { type Error; fn calc(&self, day: f64) -> Result<Position, Self::Error>; }
            pub trait Renderer { type Error; fn render(&self, data: &Chart) -> Result<String, Self::Error>; }
            pub fn run<B: Backend>(backend: &B) { backend.calc(1.0); }
            pub struct Vector<T> { value: T }
            pub trait Numeric { type Value; fn norm(&self) -> Self::Value; }
        """}
        self.assertEqual(budget.core_inventory(sources), [])

    def test_prelude_markers_do_not_resolve_to_unrelated_host_traits(self):
        sources = {
            "src/lib.rs": "pub mod host; pub mod typed; pub mod imported; pub mod local;",
            "src/host.rs": self.HOST.replace("Objects", "Copy"),
            "src/typed.rs": "pub fn copy<T: Copy>(values: &[T]) {} pub fn clone<T: std::clone::Clone>(value: T) {}",
            "src/imported.rs": "use crate::host::Copy; pub fn run<T: Copy>(host: &T) {}",
            "src/local.rs": self.HOST.replace("Objects", "Clone") + "pub fn run<T: Clone>(host: &T) {}",
        }
        rows = budget.core_inventory(sources)
        self.assertEqual({row["path"] for row in rows},
                         {"src/host.rs", "src/imported.rs", "src/local.rs"})

    def test_numeric_object_protocol_is_detected_without_a_policy_filename(self):
        rows = budget.core_inventory({"src/math.rs": """
            pub trait Numbers { type Number: Clone; type Error;
                fn add(&self, a: &Self::Number, b: &Self::Number) -> Self::Number;
                fn less(&self, a: &Self::Number, b: &Self::Number) -> bool; }
        """})
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["traits"][0]["opaque_types"], ["Number"])

    def test_comment_and_string_traits_do_not_enter_inventory(self):
        self.assertEqual(budget.core_inventory({"src/clean.rs": '''
            // pub trait Wrong { type Value; fn global(&self) -> Self::Value; }
            const TEXT: &str = "trait AlsoWrong { type Value; }";
        '''}), [])


class BindingBudgetCommandTests(unittest.TestCase):
    def test_charts_family_does_not_omit_new_typed_entry_files(self):
        for name in ("chart_helpers.rs", "chart_wheels.rs", "chart_utilities.rs"):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                entry = root / "crates/python/src/charts" / name
                entry.parent.mkdir(parents=True)
                entry.write_text('fn hidden(py: Python) { py.eval(c"1 + 1", None, None); }\n')
                report = budget.scan(root, ["charts"])
                self.assertGreater(report["metrics"]["static_binding_findings"], 0)
                self.assertEqual(report["findings"][0]["path"], str(entry.relative_to(root)))

    def test_analysis_families_include_singular_native_entry_paths(self):
        for family, relative in (
            ("swisseph_setup", "crates/python/src/ephe/calendar/data_setup.rs"),
            ("midpoints", "crates/python/src/analysis/midpoints.rs"),
            ("dignities", "crates/python/src/analysis/dignities.rs"),
            ("vedic", "crates/python/src/analysis/vedic.rs"),
            ("moon_phase_details", "crates/python/src/sky/moon_phase.rs"),
            ("sun_times", "crates/python/src/sky/sun_times.rs"),
            ("sun_times", "crates/python/src/sky/moon_phase.rs"),
            ("planetary_hours", "crates/python/src/sky/planetary_hours.rs"),
            ("lunations", "crates/python/src/sky/lunations.rs"),
            ("sign_ingresses", "crates/python/src/sky/ingresses/backend.rs"),
            ("retrograde_stations", "crates/python/src/sky/stations.rs"),
            ("mundane_aspects", "crates/python/src/sky/mundane_aspects.rs"),
            ("mundane_aspects", "crates/python/src/convert/ephe/positions.rs"),
            ("fixed_stars", "crates/python/src/sky/star_discovery.rs"),
            ("fixed_stars", "crates/python/src/catalog_bridge.rs"),
            ("planetary_returns", "crates/python/src/techniques/returns.rs"),
            ("primary_directions", "crates/python/src/techniques/primary_directions.rs"),
            ("zodiacal_releasing", "crates/python/src/techniques/zodiacal_releasing.rs"),
            ("secondary_progressions", "crates/python/src/techniques/progressions.rs"),
            ("aspects", "crates/python/src/analysis/aspects/entries.rs"),
            ("aspects", "crates/python/src/analysis/orbs.rs"),
        ):
            with self.subTest(family=family, path=relative), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                entry = root / relative
                entry.parent.mkdir(parents=True)
                entry.write_text('fn hidden(py: Python) { py.eval(c"1 + 1", None, None); }\n')
                report = budget.scan(root, [family])
                self.assertGreater(report["metrics"]["static_binding_findings"], 0)
                self.assertEqual(report["findings"][0]["path"], relative)

    def test_family_selection_includes_its_core_host_policy(self):
        for family, relative in (
            ("swisseph_setup", "src/backend/data_setup/installer.rs"),
            ("swisseph_setup", "src/backend/data_setup/native_io.rs"),
            ("chart_data", "src/subjects/chart_data/distribution.rs"),
            ("chart_data", "src/subjects/chart_data/percentages.rs"),
            ("firdaria", "src/techniques/firdaria.rs"),
            ("aspects", "src/analysis/aspects/factory_settings.rs"),
            ("profections", "src/techniques/profections.rs"),
            ("dominants", "src/analysis/dominants/scoring.rs"),
            ("dignities", "src/analysis/dignities/table_views.rs"),
            ("dignities", "src/subjects/subject/enrichment.rs"),
            ("vedic", "src/analysis/vedic/enrichment.rs"),
            ("vedic", "src/subjects/subject/enrichment.rs"),
            ("secondary_progressions", "src/techniques/progressions/recast.rs"),
            ("planetary_returns", "src/techniques/returns/chart.rs"),
            ("primary_directions", "src/techniques/primary_directions/placidus.rs"),
            ("zodiacal_releasing", "src/techniques/zodiacal_releasing/periods.rs"),
            ("midpoints", "src/analysis/midpoints.rs"),
            ("moon_phase_details", "src/sky/moon_phase/input_datetime.rs"),
            ("sun_times", "src/sky/sun_times.rs"),
            ("planetary_hours", "src/sky/planetary_hours.rs"),
            ("lunations", "src/sky/lunations/phase_search.rs"),
            ("sign_ingresses", "src/sky/ingresses/search.rs"),
            ("retrograde_stations", "src/sky/stations/search.rs"),
            ("mundane_aspects", "src/sky/mundane_aspects/search.rs"),
            ("fixed_stars", "src/sky/fixed_stars.rs"),
            ("relationship_score", "src/analysis/relationship/scoring.rs"),
            ("house_comparison", "src/analysis/house_comparison.rs"),
            ("horary", "src/analysis/horary.rs"),
            ("receptions", "src/analysis/receptions.rs"),
        ):
            with self.subTest(family=family), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                python = root / f"python/kerykeion/{family}/__init__.py"
                python.parent.mkdir(parents=True)
                python.write_text("from kerykeion import _native\ndef run(value): return _native.run(value=value)\n")
                register_stub(root, "run")
                core = root / relative
                core.parent.mkdir(parents=True)
                core.write_text(CoreInventoryTests.HOST)
                report = budget.scan(root, [family])
                self.assertEqual(report["metrics"]["static_binding_findings"], 0)
                self.assertEqual(report["metrics"]["host_generic_core_modules"], 1)
                self.assertEqual(report["host_generic_core"][0]["path"], relative)

    def test_strict_exit_summary_and_family_selection_keep_real_counts(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            p = root / "python/kerykeion/charts/demo.py"; p.parent.mkdir(parents=True)
            p.write_text("def _helper(value): return value + 1\n")
            clean = root / "python/kerykeion/subject.py"
            clean.write_text("from kerykeion import _native\ndef subject(value): return _native.subject(value=value)\n")
            register_stub(root, "subject")
            script = ROOT / "tools/checks/facade_budget.py"
            def run(*args):
                return subprocess.run([sys.executable, "-I", "-B", str(script), "--root", str(root), *args], capture_output=True, text=True)
            red = run("--strict", "--summary", "--family", "charts")
            self.assertEqual(red.returncode, 1, red.stderr)
            self.assertTrue(red.stdout, red.stderr)
            report = json.loads(red.stdout)
            self.assertEqual(report["metrics"]["static_binding_findings"], 2)
            self.assertIsNone(report["metrics"]["runtime_binding_findings"])
            self.assertNotIn("findings", report)
            self.assertEqual(run("--strict", "--family", "subject").returncode, 0)
            self.assertNotEqual(run("--strict", "--family", "absent").returncode, 0)


if __name__ == "__main__":
    unittest.main()
