"""Shared canvas numeric/label prerequisites over raw current object services.

Width reconciliation and the constructor auto-width stage remain a subsequent
required group. Source envelopes use manual objects without astronomical data.
"""

import ast
import builtins
import inspect
import json
import os
import sys
import weakref
from pathlib import Path
from unittest import TestCase, main
from unittest.mock import patch

from kerykeion.charts import drawer as d
if __name__ != "<run_path>":
    from oracle_inputs import candidate_root, oracle_python, oracle_source, verify_oracle_source


def envelope(call, events):
    try:
        return ["return", call(), events.copy()]
    except Exception as error:  # noqa: BLE001 -- exact Source object-protocol errors
        return [
            "error",
            type(error).__name__,
            str(error),
            None if error.__cause__ is None else type(error.__cause__).__name__,
            None if error.__context__ is None else type(error.__context__).__name__,
            error.__suppress_context__,
            events.copy(),
        ]


def receiver():
    result = d.ChartDrawer.__new__(d.ChartDrawer)
    result._ASPECT_LIST_ASPECTS_PER_COLUMN = 14
    return result


def numeric_case(kind, value):
    obj = receiver()
    events = []
    if kind == "capacity":
        return envelope(
            lambda: obj._calculate_full_height_column_capacity(value), events
        )
    if kind == "rough":
        return envelope(lambda: obj._estimate_text_width(value[0], value[1]), events)

    def capacity(height):
        events.append(["capacity", height])
        if value[2]:
            raise RuntimeError("current capacity")
        return 16

    obj._calculate_full_height_column_capacity = capacity
    return envelope(
        lambda: obj._calculate_double_chart_aspect_columns(value[0], value[1]), events
    )


def rough_alias_case(empty=False):
    obj = receiver()
    events = []

    def wrong(*args):
        raise AssertionError("late maximum lookup")

    def maximum(*args):
        events.append(["maximum", list(args)])
        return builtins.max(*args)

    def floating(value):
        events.append(["float", value])
        if len(events) == 2:
            d.max = wrong
        return builtins.float(value)

    def length(value):
        events.append(["len", value])
        return builtins.len(value)

    with (
        patch.object(d, "float", floating, create=True),
        patch.object(d, "max", maximum, create=True),
        patch.object(d, "len", length, create=True),
    ):
        return envelope(
            lambda: obj._estimate_text_width("" if empty else "Sun", "10"), events
        )


def minimum_case(kind, fail=False):
    events = []

    class Fields:
        def __getattr__(self, name):
            events.append(["field", name])
            if fail:
                raise RuntimeError("baseline getter")
            return {
                "_DEFAULT_NATAL_WIDTH": 870,
                "_DEFAULT_SYNASTRY_WIDTH": 1570,
                "_DEFAULT_ULTRA_WIDE_WIDTH": 1320,
            }[name]

    renderer = getattr(d, kind).__new__(getattr(d, kind))
    renderer.drawer = Fields()

    def maximum(*args):
        events.append(["maximum", list(args)])
        return builtins.max(*args)

    def integer(value):
        events.append(["int", value])
        d.max = lambda *args: (_ for _ in ()).throw(AssertionError("late max"))
        return builtins.int(value)

    with (
        patch.object(d, "max", maximum, create=True),
        patch.object(d, "int", integer, create=True),
    ):
        return envelope(lambda: renderer.get_minimum_width(600.5), events)


def renderer_labels_case(kind):
    obj = receiver()
    events = []
    obj._translate = lambda key, default: (
        events.append([key, default]) or [key, default]
    )
    renderer = getattr(d, kind).__new__(getattr(d, kind))
    renderer.drawer = obj
    return envelope(
        lambda: [
            renderer.get_comparison_point_label(),
            renderer.get_comparison_cusp_label(),
        ],
        events,
    )


def minimum_raw_identity_case():
    events = []

    class Baseline:
        def __gt__(self, other):
            events.append(["greater", other])
            return True

    token = Baseline()
    renderer = d.BaseChartRenderer.__new__(d.BaseChartRenderer)
    renderer.drawer = type("Fields", (), {"_DEFAULT_NATAL_WIDTH": token})()
    return [renderer.get_minimum_width(0.5) is token, events]


def current_cusp_case():
    renderer = d.TransitChartRenderer.__new__(d.TransitChartRenderer)
    token = object()
    renderer._comparison_cusp_label = lambda: token
    return renderer.get_comparison_cusp_label() is token


def truncate_case(value, maximum, first):
    obj = receiver()
    events = []
    return envelope(lambda: obj._truncate_name(value, maximum, "…", first), events)


def truncate_cleanup_case():
    events = []
    holder = {}

    class First(str):
        def __len__(self):
            events.append(["len", holder["stripped"]() is not None])
            return str.__len__(self)

    class Parts(list):
        def __del__(self):
            events.append("parts released")

    class Stripped:
        def split(self, separator):
            events.append(["split", separator])
            return Parts([First("Name")])

        def __del__(self):
            events.append("stripped released")

    class Name:
        def strip(self):
            events.append("strip")
            value = Stripped()
            holder["stripped"] = weakref.ref(value)
            return value

    return envelope(lambda: receiver()._truncate_name(Name(), 8, "…", True), events)


def translation_case():
    obj = receiver()
    language, fallback, token = {}, {}, object()
    obj._language_dict, obj._fallback_language_dict = language, fallback
    events = []

    def translation(*args, **kwargs):
        events.append(
            [
                list(args),
                list(kwargs),
                kwargs["language_dict"] is language,
                kwargs["fallback_dict"] is fallback,
            ]
        )
        return token

    with patch.object(d, "get_translations", translation):
        result = obj._translate("raw.key", "default")
    return [result is token, events]


def snapshot():
    cases = [
        numeric_case("capacity", height) for height in (None, -100, 0, 550, 1000, 2000)
    ]
    cases += [
        numeric_case("columns", (total, 550, fail))
        for total, fail in (
            (0, True),
            (-1, True),
            (1, False),
            (28, False),
            (140, False),
            (141, False),
            (200, False),
            (2**64 - 1, False),
            (28, True),
            (141, True),
        )
    ]
    cases += [
        numeric_case("rough", pair)
        for pair in (
            ("", object()),
            ("Sun", 10),
            ("界", 10),
            ("\ud800", 10),
            ("Mars", "12"),
            ("Sun", -10),
            ("Sun", None),
        )
    ]
    cases += [rough_alias_case(), rough_alias_case(True)]
    kinds = (
        "BaseChartRenderer",
        "NatalChartRenderer",
        "CompositeChartRenderer",
        "TransitChartRenderer",
        "ProgressionChartRenderer",
        "SynastryChartRenderer",
        "SingleReturnChartRenderer",
        "DualReturnChartRenderer",
    )
    cases += [minimum_case(kind) for kind in kinds]
    cases += [minimum_case("BaseChartRenderer", True)]
    cases += [renderer_labels_case(kind) for kind in kinds]
    cases += [current_cusp_case(), minimum_raw_identity_case()]
    cases += [
        truncate_case(*values)
        for values in (
            ("  Alexander Smith  ", 8, True),
            ("a", 0, False),
            ("abcd", 0, False),
            ("abcd", -1, False),
            ("界界界", 2, False),
            ("\ud800xyz", 2, False),
            ("   ", 3, True),
            ([1, 2], 3, False),
            ([1, 2, 3], 1, False),
        )
    ]
    cases += [translation_case(), truncate_cleanup_case()]
    return cases


def source_commands():
    source = oracle_source()
    source_python = oracle_python()
    script = "import sys,runpy,json;sys.path.insert(0,sys.argv[1]);n=runpy.run_path(sys.argv[2]);print(json.dumps(n['snapshot'](),ensure_ascii=True))"
    return {
        "source": [
            source_python,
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
    }


class NativeDrawerWidthPrerequisites(TestCase):
    def test_source_numeric_and_current_label_prerequisites(self):
        root = Path(__file__).resolve().parents[2]
        sys.path.insert(0, str(root))
        from tools.rust_core.differential import run_children

        verify_oracle_source(oracle_source())
        env = dict(os.environ)
        env.pop("PYTHONPATH", None)
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        outputs = run_children(source_commands(), env, parallel=True)
        old, new = [json.loads(outputs[key]) for key in ("source", "candidate")]
        self.assertEqual(len(old), 55)
        for index, (expected, actual) in enumerate(zip(old, new, strict=True)):
            with self.subTest(case=index):
                self.assertEqual(expected, actual)

    def test_direct_native_routes_signatures_and_no_application_body(self):
        source = oracle_source() / "kerykeion/charts/drawer.py"
        tree = ast.parse(source.read_text())
        for kind in (
            "BaseChartRenderer",
            "TransitChartRenderer",
            "ProgressionChartRenderer",
            "SynastryChartRenderer",
            "DualReturnChartRenderer",
            "ChartDrawer",
        ):
            old = next(
                n for n in tree.body if isinstance(n, ast.ClassDef) and n.name == kind
            )
            cls = getattr(d, kind)
            functions = {n.name: n for n in old.body if isinstance(n, ast.FunctionDef)}
            names = {
                "get_minimum_width",
                "get_comparison_point_label",
                "get_comparison_cusp_label",
                "_comparison_cusp_label",
                "_translate",
                "_calculate_double_chart_aspect_columns",
                "_calculate_full_height_column_capacity",
                "_estimate_text_width",
                "_truncate_name",
            }
            for name in names & cls.__dict__.keys():
                func = cls.__dict__[name]
                current = ast.parse(inspect.getsource(func).strip()).body[0]
                self.assertEqual(ast.dump(current.args), ast.dump(functions[name].args))
                self.assertEqual(
                    ast.dump(current.returns), ast.dump(functions[name].returns)
                )
                body = (
                    current.body[1:]
                    if isinstance(current.body[0], ast.Expr)
                    else current.body
                )
                self.assertEqual(len(body), 1)
                self.assertIsInstance(body[0], ast.Return)
                self.assertIn("drawer_operation", inspect.getsource(func))
                with patch.object(
                    d._native,
                    "drawer_operation",
                    side_effect=RuntimeError("native sentinel"),
                ):
                    # Direct class call reaches the actual native seam before any application work.
                    required = [
                        object()
                        for parameter in list(
                            inspect.signature(func).parameters.values()
                        )[1:]
                        if parameter.default is inspect.Parameter.empty
                    ]
                    with self.assertRaisesRegex(RuntimeError, "native sentinel"):
                        func(object(), *required)

    def test_raw_short_name_identity_and_current_cusp_replacement(self):
        value = [1, 2]
        self.assertIs(receiver()._truncate_name(value, 3), value)
        self.assertTrue(current_cusp_case())
        self.assertEqual(rough_alias_case()[0:2], ["return", 21.0])
        self.assertEqual(
            numeric_case("columns", (28, 550, False)),
            ["return", 2, [["capacity", 550]]],
        )


if __name__ == "__main__":
    main()
