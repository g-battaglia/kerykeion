"""Borrowed aspect-grid selection/index/layout with current helper protocols."""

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

HELPERS = ("draw_aspect_grid", "draw_transit_aspect_grid")


def observe(function, events):
    """Retain full ordinary error envelopes and staged raw callback effects."""
    try:
        return ["return", function(), events]
    except Exception as error:  # noqa: BLE001 -- source callback envelope
        return [
            "error",
            type(error).__name__,
            str(error),
            None if error.__cause__ is None else type(error.__cause__).__name__,
            None if error.__context__ is None else type(error.__context__).__name__,
            error.__suppress_context__,
            events,
        ]


def ordinary(name, mode):
    """Same deterministic manual rows, including duplicate and unbounded IDs."""
    ids = (10**70, 10**70 + 1) if mode == "large_ids" else (0, 1)
    planets = [
        {"name": "Sun", "id": ids[0], "is_active": True},
        {"name": "Inactive", "id": 9, "is_active": False},
        {"name": "Moon", "id": ids[1], "is_active": True, "glyph_id": "CURRENT"},
    ]
    aspects = [
        {"aspect": "square", "p1": ids[1], "p2": ids[0], "aspect_degrees": 90},
        {"aspect": "square", "p1": ids[1], "p2": ids[0], "aspect_degrees": 91},
        {"aspect": "parallel", "p1": ids[0], "p2": ids[1], "aspect_degrees": 0},
    ]
    settings = (
        None if mode == "none" else [] if mode == "empty" else [{"name": "square"}]
    )
    return observe(
        lambda: getattr(u, name)("INK", planets, aspects, aspects_settings=settings), []
    )


def callbacks(name, mode):
    """Original raw row reads, current enumerate/glyph aliases and errors."""
    events = []

    class Row(dict):
        def __getitem__(self, key):
            events.append(["get", self.get("tag"), key])
            if mode == "getter_error" and key == "name":
                raise ValueError("current grid row")
            return super().__getitem__(key)

    planets = [
        Row(tag="Sun", name="Sun", id=0, is_active=True),
        Row(tag="Moon", name="Moon", id=1, is_active=True),
    ]
    aspects = [Row(tag="square", aspect="square", p1=1, p2=0, aspect_degrees=90)]
    settings = [Row(tag="setting", name="square")]

    class Glyph(str):
        def __del__(self):
            events.append(["drop-glyph", str(self)])

    def glyph(name, setting):
        events.append(["glyph", name, setting is planets[0], setting is planets[1]])
        if mode == "glyph_error":
            raise ValueError("current grid glyph")
        if mode == "alias":
            u._resolve_point_glyph_id = lambda name, _: "REPLACED_" + name
            planets[0]["name"] = "MUTATED"
        return Glyph("GLYPH_" + name) if mode == "glyph_lifetime" else "GLYPH_" + name

    def current_enumerate(values):
        events.append(["enumerate", [row["name"] for row in values]])
        if mode == "enumerate_error":
            raise ValueError("current grid enumerate")
        if mode == "enumerate_pair":
            return [(0, values[0], "extra")]
        return enumerate(values)

    with patch.multiple(
        u, create=True, _resolve_point_glyph_id=glyph, enumerate=current_enumerate
    ):
        return observe(
            lambda: getattr(u, name)(
                "INK", planets, aspects, aspects_settings=settings
            ),
            events,
        )


def raw_keys(name, mode):
    """Hash/ordering callbacks retain the original endpoint objects untouched."""
    events = []

    class Key:
        def __init__(self, value):
            self.value = value

        def __le__(self, other):
            events.append(["le", self.value, other.value])
            if mode == "compare_error":
                raise ValueError("current endpoint compare")
            return self.value <= other.value

        def __hash__(self):
            events.append(["hash", self.value])
            if mode == "hash_error":
                raise ValueError("current endpoint hash")
            return self.value

        def __eq__(self, other):
            events.append(["equal", self.value, other.value])
            return self.value == other.value

    first, second = Key(0), Key(1)
    planets = [
        {"name": "Sun", "id": first, "is_active": True},
        {"name": "Moon", "id": second, "is_active": True},
    ]
    aspects = [{"aspect": "square", "p1": Key(1), "p2": Key(0), "aspect_degrees": 90}]
    return observe(lambda: getattr(u, name)("INK", planets, aspects), events)


def raw_coordinates(name, mode):
    """In-place coordinate operations and raw f-string formatting stay current."""
    events = []

    class Number:
        def __init__(self, label):
            self.label = label

        def operation(self, op, other):
            value = other.label if isinstance(other, Number) else other
            events.append([op, self.label, value])
            return Number(f"({self.label}{op}{value})")

        def __add__(self, other):
            return self.operation("+", other)

        def __sub__(self, other):
            return self.operation("-", other)

        def __mul__(self, other):
            return self.operation("*", other)

        def __iadd__(self, other):
            if mode == "inplace_error":
                raise ValueError("current in-place add")
            return self.operation("+=", other)

        def __isub__(self, other):
            return self.operation("-=", other)

        def __format__(self, spec):
            events.append(["format", self.label, spec])
            if mode == "format_error":
                raise ValueError("current coordinate format")
            return self.label + "\ud800"

    planets = [
        {"name": "Sun", "id": 0, "is_active": True},
        {"name": "Moon", "id": 1, "is_active": True},
    ]
    with patch.object(u, "_resolve_point_glyph_id", lambda *_: "GLYPH"):
        return observe(
            lambda: getattr(u, name)(
                Number("INK"), planets, [], Number("X"), Number("Y")
            ),
            events,
        )


def snapshot():
    """Finite default/error/current-alias proof without model or provider access."""
    cases = [
        ordinary(name, mode)
        for name in HELPERS
        for mode in ("none", "empty", "known", "large_ids")
    ]
    cases.extend(
        callbacks(name, mode)
        for name in HELPERS
        for mode in (
            "normal",
            "glyph_lifetime",
            "alias",
            "getter_error",
            "glyph_error",
            "enumerate_error",
            "enumerate_pair",
        )
    )
    cases.extend(
        raw_keys(name, mode)
        for name in HELPERS
        for mode in ("normal", "compare_error", "hash_error")
    )
    cases.extend(
        raw_coordinates(name, mode)
        for name in HELPERS
        for mode in ("normal", "inplace_error", "format_error")
    )
    return cases


class NativeAspectGrids(TestCase):
    def test_default_and_unbounded_keys_render_same_cells(self):
        for name in HELPERS:
            self.assertEqual(ordinary(name, "known"), ordinary(name, "large_ids"))

    def test_original_rows_reach_the_current_glyph_helper(self):
        for name in HELPERS:
            result = callbacks(name, "normal")
            self.assertEqual(result[0], "return")
            calls = [event for event in result[-1] if event[0] == "glyph"]
            self.assertTrue(calls)
            self.assertTrue(all(event[2] != event[3] for event in calls))

    def test_public_signatures_are_thin_native_delegates(self):
        root = Path(__file__).resolve().parents[2]
        sys.path.insert(0, str(root))
        from tools.rust_core.architecture import inspect_native, inspect_python

        source = oracle_source() / "kerykeion/charts/utils.py"
        declarations = {
            node.name: node
            for node in ast.parse(source.read_text()).body
            if isinstance(node, ast.FunctionDef)
        }
        for name in HELPERS:
            body = inspect.getsource(getattr(u, name))
            current = ast.parse(body).body[0]
            old = declarations[name]
            self.assertEqual(ast.dump(current.args), ast.dump(old.args))
            self.assertEqual(ast.dump(current.returns), ast.dump(old.returns))
            self.assertEqual(inspect_python(body, str(source)), [])
            self.assertTrue(inspect_python(ast.unparse(old), str(source)))
            marker = RuntimeError("native grid sentinel")
            with (
                patch.object(u._native, "drawer_operation", side_effect=marker),
                self.assertRaises(RuntimeError) as caught,
            ):
                getattr(u, name)(object(), object(), object())
            self.assertIs(caught.exception, marker)
        path = root / "crates/python/src/drawer_bridge.rs"
        self.assertEqual(inspect_native(path.read_text(), str(path)), [])

    def test_isolated_source_grids(self):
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
        self.assertEqual(len(old), 34)
        for index, values in enumerate(zip(old, new, strict=True)):
            with self.subTest(case=index):
                self.assertEqual(*values)


if __name__ == "__main__":
    main()
