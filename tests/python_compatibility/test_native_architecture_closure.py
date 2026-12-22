"""Narrow retained Python protocols and aliases must stay noncomputational."""

import ast
import json
from pathlib import Path
import sys
import textwrap
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from tools.rust_core.architecture import (  # noqa: E402 - test-only source guard
    inspect_python,
)


ALIASES = {
    "python/kerykeion/schemas/exceptions.py": ("KerykeionException.__init__",),
    "python/kerykeion/schemas/models.py": (
        "SubscriptableBaseModel.__getitem__", "SubscriptableBaseModel.__setitem__",
        "SubscriptableBaseModel.__delitem__", "SubscriptableBaseModel.get",
    ),
}


class NativeArchitectureClosure(unittest.TestCase):
    def test_exact_alias_and_protocol_records_reject_changed_bodies(self):
        records = json.loads((ROOT / "validation/manifests/rust-core/bridge-allowlist.json").read_text())
        for path, names in ALIASES.items():
            for symbol in names:
                with self.subTest(path=path, symbol=symbol):
                    record = records[path + ":" + symbol]
                    self.assertTrue(record["exact_template"])
                    template = record["template"]
                    allowance = {path + ":" + symbol: record}
                    code = template
                    if "." in symbol:
                        code = "class " + symbol.split(".")[0] + ":\n" + textwrap.indent(code, "    ")
                    findings = inspect_python(code, path, allowance)
                    self.assertFalse([r for r in findings if r["symbol"] == symbol])
                    tree = ast.parse(code)
                    node = next(n for n in ast.walk(tree) if isinstance(n, ast.FunctionDef)
                                and n.name == symbol.rsplit(".", 1)[-1])
                    node.body.append(ast.Return(value=ast.Constant(42)))
                    self.assertTrue(inspect_python(ast.unparse(tree), path, allowance))


    def test_retained_model_and_exception_protocols_use_current_objects(self):
        from kerykeion.schemas.exceptions import KerykeionException
        from kerykeion.schemas.models import SubscriptableBaseModel

        class Model(SubscriptableBaseModel):
            value: object

        original, replacement, missing = object(), object(), object()
        model = Model(value=original)
        self.assertIs(model["value"], original)
        model["value"] = replacement
        self.assertIs(model.get("value"), replacement)
        self.assertIs(model.get("missing", missing), missing)
        del model["value"]
        with self.assertRaises(AttributeError):
            model["value"]
        with self.assertRaises(TypeError):
            model[object()]
        error = KerykeionException(original)
        self.assertEqual(error.args, (original,))
        self.assertIsInstance(error, Exception)
