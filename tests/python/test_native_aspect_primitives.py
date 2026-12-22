"""Shared aspect glyph/degree primitives over raw current object protocols."""

import ast
import inspect
import json
import os
import sys
from pathlib import Path
from unittest import TestCase, main
from unittest.mock import patch

from kerykeion.charts import utils as u
if __name__ != "<run_path>":
    from oracle_inputs import candidate_root, oracle_python, oracle_source, verify_oracle_source

HELPERS = ("_resolve_point_glyph_id", "convert_decimal_to_degree_string")


def envelope(function):
    """Capture the exact ordinary result or error without a numerical provider."""
    try:
        return ["return", function()]
    except Exception as error:  # noqa: BLE001 -- exact callback envelope
        return [
            "error",
            type(error).__name__,
            str(error),
            None if error.__cause__ is None else type(error.__cause__).__name__,
            None if error.__context__ is None else type(error.__context__).__name__,
            error.__suppress_context__,
        ]


def glyph_case(mode):
    """Current get/isinstance/str/resolver effects and original override identity."""
    events = []

    class Name:
        def __str__(self):
            events.append(["str-name"])
            return "RAW\ud800"

    class Glyph(str):
        def __bool__(self):
            events.append(["truth-glyph"])
            if mode == "truth_error":
                raise ValueError("glyph truth")
            return mode != "empty"

    glyph = Glyph("OVERRIDE")

    class Setting:
        def get(self, key):
            events.append(["get", key])
            if mode == "getter_error":
                raise ValueError("glyph getter")
            return glyph if mode not in ("nonstring", "raw_name") else 37

    def resolve(name):
        events.append(["resolve", name])
        return "RESOLVED"

    def current_isinstance(value, kind):
        events.append(["isinstance", type(value).__name__, kind.__name__])
        return isinstance(value, kind)

    with patch.multiple(
        u, create=True, resolve_glyph_id=resolve, isinstance=current_isinstance
    ):
        name = Name() if mode == "raw_name" else "Sun"
        result = envelope(
            lambda: u._resolve_point_glyph_id(
                name, None if mode == "none" else Setting()
            )
        )
    if result[0] == "return":
        result.extend([result[1] is glyph, events])
    else:
        result.append(events)
    return result


def degree_callback(token, mode):
    """Capture primitive order, bound aliases and raw integer formatting."""
    events = []

    class Number:
        def __del__(self):
            if mode == "lifetime":
                events.append(["drop", "number"])

        def __mul__(self, other):
            events.append(["multiply", other])
            if mode == "multiply_error":
                raise ValueError("degree multiply")
            return "PRODUCT"

    class Integer:
        def __init__(self, name):
            self.name = name

        def __del__(self):
            if mode == "lifetime":
                events.append(["drop", self.name])

        def __format__(self, spec):
            events.append(["format", self.name, spec])
            if mode == "format_error":
                raise ValueError("degree format")
            return f"{self.name}:{spec}\ud800"

    def divide(value, divisor):
        events.append(["divmod", getattr(value, "name", value), divisor])
        if mode == "unpack_error":
            return (1,)
        if divisor == 3600:
            return Integer("D"), Integer("R")
        return Integer("D" if token == "2" else "M"), Integer(
            "M" if token == "2" else "S"
        )

    def floor(value):
        events.append(["floor", "number" if isinstance(value, Number) else value])
        if mode == "floor_error":
            raise ValueError("degree floor")
        if mode == "alias":
            u.divmod = lambda *_: (Integer("NEW"), Integer("NEW"))
        return Integer("F")

    def convert(value):
        events.append(["float", value])
        if mode == "float_error":
            raise ValueError("degree float")
        return Number()

    with (
        patch.object(u.math, "floor", floor),
        patch.multiple(u, create=True, float=convert, divmod=divide),
    ):
        result = envelope(lambda: u.convert_decimal_to_degree_string("INPUT", token))
    return [result, events]


def snapshot():
    """Pinned application-only cases; nothing evaluates astronomical models."""
    cases = [
        glyph_case(mode)
        for mode in (
            "override",
            "empty",
            "nonstring",
            "raw_name",
            "none",
            "truth_error",
            "getter_error",
        )
    ]
    cases.extend(
        envelope(
            lambda value=value, token=token: u.convert_decimal_to_degree_string(
                value, token
            )
        )
        for value in (15.9, -0.1, -15.9, 29.9999, "12.25", 1e25)
        for token in ("1", "2", "3", "OTHER")
    )
    cases.extend(
        degree_callback(token, mode)
        for token in ("1", "2", "3")
        for mode in (
            "normal",
            "lifetime",
            "alias",
            "float_error",
            "floor_error",
            "format_error",
            "unpack_error",
        )
    )
    cases.extend(degree_callback(token, "multiply_error") for token in ("2", "3"))
    cases.extend(
        envelope(lambda value=value: u.convert_decimal_to_degree_string(value))
        for value in (None, "bad", float("nan"), float("inf"))
    )
    return cases


class NativeAspectPrimitives(TestCase):
    def test_glyph_override_is_returned_by_identity(self):
        class Glyph(str):
            pass

        glyph = Glyph("CURRENT")
        self.assertIs(u._resolve_point_glyph_id(object(), {"glyph_id": glyph}), glyph)

    def test_current_primitive_order_and_alias_capture(self):
        result, events = degree_callback("2", "alias")
        self.assertEqual(result[0], "return")
        self.assertIn(["divmod", "F", 60], events)
        self.assertEqual(
            [event[0] for event in events],
            ["float", "multiply", "floor", "divmod", "format", "format"],
        )

    def test_thin_delegates_keep_source_signatures_and_native_sentinel(self):
        root = Path(__file__).resolve().parents[2]
        sys.path.insert(0, str(root))
        from tools.rust_core.architecture import inspect_python

        source = oracle_source() / "kerykeion/charts/utils.py"
        declarations = {
            node.name: node
            for node in ast.parse(source.read_text()).body
            if isinstance(node, ast.FunctionDef)
        }
        for name in HELPERS:
            function = getattr(u, name)
            current = ast.parse(inspect.getsource(function)).body[0]
            original = declarations[name]
            with self.subTest(name=name):
                self.assertEqual(ast.dump(current.args), ast.dump(original.args))
                self.assertEqual(ast.dump(current.returns), ast.dump(original.returns))
                self.assertEqual(
                    inspect_python(inspect.getsource(function), str(source)), []
                )
                self.assertTrue(inspect_python(ast.unparse(original), str(source)))
                marker = RuntimeError("native aspect primitive sentinel")
                with (
                    patch.object(u._native, "drawer_operation", side_effect=marker),
                    self.assertRaises(RuntimeError) as caught,
                ):
                    function(object())
                self.assertIs(caught.exception, marker)

    def test_isolated_source_primitives(self):
        root = Path(__file__).resolve().parents[2]
        sys.path.insert(0, str(root))
        from tools.rust_core.differential import run_children

        source = oracle_source()
        verify_oracle_source(source)
        script = "import sys,runpy,json;sys.path.insert(0,sys.argv[1]);n=runpy.run_path(sys.argv[2]);print(json.dumps(n['snapshot'](),ensure_ascii=True))"
        env = dict(os.environ)
        env.pop("PYTHONPATH", None)
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        results = run_children(
            {
                "source": [
                    oracle_python(),
                    "-B",
                    "-c",
                    script,
                    str(source),
                    str(Path(__file__).resolve()),
                ],
                "candidate": [
                    sys.executable,
                    "-B",
                    "-c",
                    script,
                    str(candidate_root()),
                    str(Path(__file__).resolve()),
                ],
            },
            env,
            parallel=True,
        )
        old, new = [json.loads(results[name]) for name in ("source", "candidate")]
        self.assertEqual(len(old), 58)
        for index, values in enumerate(zip(old, new, strict=True)):
            with self.subTest(case=index):
                self.assertEqual(*values)


if __name__ == "__main__":
    main()
