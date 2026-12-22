"""Check public heliacal declarations and distinguish CPython's private field inventory."""

import ast
import dis
import hashlib
import importlib
import inspect
import json
import subprocess
import types
import unittest
from pathlib import Path
from unittest.mock import patch

from compatibility_paths import SOURCE_REPOSITORY
from documentation_additions_support import expected_product_wording, reference_docstring

ROOT = Path(__file__).resolve().parents[2]
PIN = json.loads((ROOT / "validation/source/source-pin.json").read_text(encoding="utf-8"))
SOURCE_PATH = "kerykeion/heliacal/factory.py"
SOURCE_SHA = "63bff762c06a5039eaa6d7c4f42fac8f61a038b4415cf1034ab3dd6396d88f57"
SOURCE_CLASS_SHA = "03f25ce97a9e918a759955cc5b5b01b1ac0f1a948f39ca10480810fbad8b7c24"


def pinned_source():
    """Verify both Git blob and class text without executing the reference module."""
    raw = subprocess.check_output([
        "git", "--no-replace-objects", "-C", SOURCE_REPOSITORY, "show", PIN["commit"] + ":" + SOURCE_PATH,
    ])
    if hashlib.sha256(raw).hexdigest() != SOURCE_SHA:
        raise AssertionError("Source heliacal module identity changed")
    text = raw.decode("utf-8")
    segment = ast.get_source_segment(text, factory_declaration(text))
    if hashlib.sha256(segment.encode()).hexdigest() != SOURCE_CLASS_SHA:
        raise AssertionError("Source heliacal class body identity changed")
    return text


def factory_declaration(text):
    """Require a single ordinary factory definition in the module."""
    factory, = (node for node in ast.parse(text).body
                if isinstance(node, ast.ClassDef) and node.name == "HeliacalFactory")
    return factory


def compiler_inventory(text):
    """Read the class's compiler-generated assignment tuple, absent before CPython 3.13."""
    module = compile(text, "<heliacal-compiler-inventory>", "exec", dont_inherit=True)
    factory, = (value for value in module.co_consts
                if isinstance(value, types.CodeType) and value.co_name == "HeliacalFactory")
    instructions = list(dis.get_instructions(factory))
    stores = [index for index, item in enumerate(instructions)
              if item.opname == "STORE_NAME" and item.argval == "__static_attributes__"]
    if not stores:
        return None
    if len(stores) != 1 or stores[0] == 0:
        raise AssertionError("Unknown reserved compiler inventory declaration")
    value = instructions[stores[0] - 1]
    if value.opname != "LOAD_CONST" or type(value.argval) is not tuple:
        raise AssertionError("Compiler inventory is not a literal tuple")
    return value.argval


def public_methods(declaration):
    """Keep the constructor, parameter kinds, defaults, annotations and method order."""
    return [node for node in declaration.body if isinstance(node, ast.FunctionDef)
            and (node.name == "__init__" or not node.name.startswith("_"))]


class HeliacalCompilerMetadataTests(unittest.TestCase):
    def test_actual_class_matches_unexecuted_source_compiler_inventory(self):
        factory = importlib.import_module("kerykeion.heliacal.factory")
        source = expected_product_wording('heliacal/factory.py', pinned_source())
        installed = Path(factory.__file__).read_text(encoding="utf-8")
        original, current = map(factory_declaration, (source, installed))
        self.assertIs(type(factory.HeliacalFactory), type)
        self.assertEqual(ast.get_docstring(original, clean=False), ast.get_docstring(current, clean=False))
        for old, new in zip(public_methods(original), public_methods(current), strict=True):
            with self.subTest(method=old.name):
                self.assertEqual(old.name, new.name)
                self.assertEqual(ast.dump(old.args), ast.dump(new.args))
                self.assertEqual(ast.dump(old.returns), ast.dump(new.returns))
                method = getattr(factory.HeliacalFactory, new.name)
                self.assertTrue(inspect.isfunction(method))
                document = reference_docstring(
                    "python/" + SOURCE_PATH, "HeliacalFactory." + new.name, ast.get_docstring(new, clean=False),
                )
                self.assertEqual(ast.get_docstring(old, clean=False), document)

        # The native constructor owns the path in its state. Do not rewrite the
        # compiler's inventory to claim a Python field that is no longer assigned.
        expected = compiler_inventory(source)
        actual = compiler_inventory(installed)
        fields = vars(factory.HeliacalFactory)
        if expected is None:
            self.assertIsNone(actual)
            self.assertNotIn("__static_attributes__", fields)
        else:
            self.assertEqual(expected, ("_ephe_path",))
            self.assertEqual(actual, ("_state",))
            self.assertIs(type(fields["__static_attributes__"]), tuple)
            self.assertEqual(fields["__static_attributes__"], actual)

    def test_binding_preserves_absence_foreign_owners_and_altered_values(self):
        """Real construction must not replace metadata on the factory or its subclasses."""
        from kerykeion import HeliacalFactory

        class Custom(HeliacalFactory):
            pass

        absent = object()
        key = "__static_attributes__"
        original = vars(HeliacalFactory).get(key, absent)
        inherited = vars(Custom).get(key, absent)
        for value in (("caller_field",), [], object()):
            with self.subTest(value_type=type(value).__name__), patch.object(Custom, key, value, create=True):
                instance = Custom(ephe_path="caller directory")
                self.assertIs(instance.next_heliacal_rising.__self__, instance)
                self.assertIs(instance.search_events.__self__, instance)
                self.assertIs(vars(Custom)[key], value)
                self.assertIs(vars(HeliacalFactory).get(key, absent), original)
        HeliacalFactory()
        self.assertIs(vars(Custom).get(key, absent), inherited)
        self.assertIs(vars(HeliacalFactory).get(key, absent), original)


if __name__ == "__main__":
    unittest.main()
