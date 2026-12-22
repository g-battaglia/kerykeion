"""Live classic circle stages over manual values and existing drawing kernels."""

import ast
import inspect
import json
import os
import sys
from pathlib import Path
from types import MethodType, SimpleNamespace
from unittest import TestCase, main
from unittest.mock import patch

from kerykeion.charts import drawer as d
from kerykeion.charts import utils as u
if __name__ != "<run_path>":
    from oracle_inputs import candidate_root, oracle_python, oracle_source, verify_oracle_source

RENDERERS = (
    "NatalChartRenderer",
    "CompositeChartRenderer",
    "SingleReturnChartRenderer",
    "TransitChartRenderer",
    "ProgressionChartRenderer",
    "SynastryChartRenderer",
    "DualReturnChartRenderer",
)
HELPERS = (
    "draw_degree_ring",
    "draw_transit_ring_degree_steps",
    "draw_transit_ring",
    "draw_background_circle",
    "draw_first_circle",
    "draw_second_circle",
    "draw_third_circle",
)


def circle_stage(name, mode="normal"):
    """Observe the actual nominal renderer with current supplied drawing hooks."""
    events = []

    class Fields(SimpleNamespace):
        def __getattribute__(self, field):
            if not field.startswith("_"):
                events.append(["read", field])
            return super().__getattribute__(field)

    class Colors(dict):
        def __getitem__(self, key):
            events.append(["color", key])
            return super().__getitem__(key)

    class Template(dict):
        def __setitem__(self, key, value):
            events.append(["write", key, value])
            if mode == "write_error" and key == "background_circle":
                raise ValueError("current template write")
            super().__setitem__(key, value)

    drawer = Fields(
        main_radius=240,
        first_circle_radius=36,
        second_circle_radius=72,
        third_circle_radius=160,
        chart_type=name.removesuffix("ChartRenderer"),
        first_obj=Fields(seventh_house=Fields(abs_pos=180)),
        chart_colors_settings=Colors(
            paper_0="P0",
            paper_1="P1",
            zodiac_radix_ring_0="R0",
            zodiac_radix_ring_1="R1",
            zodiac_radix_ring_2="R2",
            zodiac_transit_ring_0="T0",
            zodiac_transit_ring_1="T1",
            zodiac_transit_ring_2="T2",
            zodiac_transit_ring_3="T3",
        ),
    )

    def document():
        events.append(["document"])
        raise AssertionError("circle stage must not prepare a document")

    drawer._live_display_fields = document
    drawer._setup_radix_circles = MethodType(d.ChartDrawer._setup_radix_circles, drawer)
    drawer._setup_transit_circles = MethodType(
        d.ChartDrawer._setup_transit_circles, drawer
    )

    def helper(name):
        def callback(*args):
            events.append(["call", name, list(args)])
            if mode == "helper_error" and name == "draw_background_circle":
                raise ValueError("current circle helper")
            if mode == "mutation" and name in ("draw_degree_ring", "draw_transit_ring"):
                drawer.main_radius = 300
                drawer.chart_colors_settings["paper_1"] = "MUTATED"
            if mode == "alias" and name in ("draw_degree_ring", "draw_transit_ring"):
                d.draw_background_circle = helper("current_background")
            return name

        return callback

    renderer = object.__new__(getattr(d, name))
    renderer.drawer = drawer
    template = Template()
    if mode == "private_override":

        def override(data):
            events.append(["private_override", data is template])
            return "ignored private return"

        drawer._setup_radix_circles = override
        drawer._setup_transit_circles = override
    with patch.multiple(d, create=True, **{name: helper(name) for name in HELPERS}):
        try:
            result = renderer.setup_circles(template)
            return ["return", result, dict(template), events]
        except Exception as error:  # noqa: BLE001 -- exact application envelope
            return ["error", type(error).__name__, str(error), dict(template), events]


def utility_cases():
    """Ordinary raw integer/float circles and default tick loops, without astronomy."""
    values = []
    for radius in (240, 240.5):
        values.extend(
            [
                u.draw_background_circle(radius, "S", "F"),
                u.draw_first_circle(radius, "S", "Natal", 36),
                u.draw_second_circle(radius, "S", "F", "Natal", 72),
                u.draw_third_circle(radius, "S", "F", "Natal", 160),
                u.draw_transit_ring(radius, "P", "S"),
                u.draw_degree_ring(radius, 36, 180, "S"),
                u.draw_transit_ring_degree_steps(radius, 180),
            ]
        )
    return values


def raw_circle(mode):
    """Observe opaque number/format operands and current chart membership."""
    events = []

    class Number:
        def __init__(self, name):
            self.name = name

        def __sub__(self, value):
            name = value.name if isinstance(value, Number) else value
            events.append(["subtract", self.name, name])
            return Number(f"{self.name}-{name}")

        def __format__(self, spec):
            events.append(["format", self.name, spec])
            if mode == "format_error" and self.name == "R":
                raise ValueError("current numeric format")
            return self.name + "\ud800"

    class Kinds:
        def __contains__(self, value):
            events.append(["contains", value])
            if mode == "membership_error":
                raise ValueError("current chart membership")
            return mode == "dual"

    with patch.object(u, "DOUBLE_CHART_TYPES", Kinds()):
        try:
            result = [
                u.draw_background_circle(Number("R"), Number("S"), Number("F")),
                u.draw_first_circle(Number("R"), Number("S"), "CURRENT", Number("C1")),
                u.draw_second_circle(
                    Number("R"), Number("S"), Number("F"), "CURRENT", Number("C2")
                ),
                u.draw_third_circle(
                    Number("R"), Number("S"), Number("F"), "CURRENT", Number("C3")
                ),
                u.draw_transit_ring(Number("R"), Number("P"), Number("S")),
            ]
            return ["return", result, events]
        except Exception as error:  # noqa: BLE001 -- exact supplied protocol error
            return ["error", type(error).__name__, str(error), events]


def tick_callbacks(transit, mode):
    """Observe original iterator, float capture and current wheel callbacks."""
    events = []

    class Iterator:
        def __init__(self):
            self.index = 0

        def __iter__(self):
            events.append(["iter"])
            return self

        def __next__(self):
            events.append(["next", self.index])
            if mode == "iterator_error" and self.index == 1:
                raise ValueError("current tick iterator")
            if self.index == 3:
                raise StopIteration
            value = (0, 150, -1)[self.index]
            self.index += 1
            return value

    def current_range(count):
        events.append(["range", count])
        return Iterator()

    def current_float(value):
        events.append(["float", value])
        if mode == "float_error":
            raise ValueError("current float")
        return float(value)

    def x(*args):
        events.append(["x", *args])
        if mode == "wheel_error":
            raise ValueError("current wheel")
        u.wheel_y = current_y
        return 100

    def current_y(*args):
        events.append(["current_y", *args])
        return 200

    with (
        patch.object(u, "range", current_range, create=True),
        patch.object(u, "float", current_float, create=True),
        patch.object(u, "wheel_x", x),
        patch.object(u, "wheel_y", lambda *args: None),
    ):
        try:
            result = (
                u.draw_transit_ring_degree_steps(240, 180)
                if transit
                else u.draw_degree_ring(240, 36, 180, "S")
            )
            return ["return", result, events]
        except Exception as error:  # noqa: BLE001 -- exact current callback error
            return ["error", type(error).__name__, str(error), events]


def missing_offsets():
    """Single None offsets preserve errors; dual membership ignores all three."""
    values = []
    for kind in ("Natal", "Transit"):
        for function, args in (
            (u.draw_first_circle, (240, "S", kind)),
            (u.draw_second_circle, (240, "S", "F", kind)),
            (u.draw_third_circle, (240, "S", "F", kind, None)),
        ):
            try:
                values.append(["return", function(*args)])
            except Exception as error:  # noqa: BLE001 -- exact source ordinary error
                values.append(["error", type(error).__name__, str(error)])
    return values


def tick_cleanup(transit):
    """Retain supplied tick/point locals until their original release stages."""
    events = []

    class Tick:
        def __init__(self, value):
            self.value = value

        def __mul__(self, other):
            events.append(["multiply", self.value, other])
            return self.value * other

        def __del__(self):
            events.append(["drop_tick", self.value])

    class Iterator:
        def __init__(self):
            self.index = 0

        def __iter__(self):
            return self

        def __next__(self):
            events.append(["next", self.index])
            if self.index == 2:
                raise StopIteration
            value = Tick(self.index)
            self.index += 1
            return value

        def __del__(self):
            events.append(["drop_iterator"])

    class Point:
        def __init__(self, name):
            self.name = name

        def __sub__(self, value):
            events.append(["point_subtract", self.name, value])
            return Point(f"{self.name}-{value}")

        def __add__(self, value):
            events.append(["point_add", self.name, value])
            return Point(f"{self.name}+{value}")

        def __format__(self, spec):
            events.append(["point_format", self.name])
            return self.name

        def __del__(self):
            events.append(["drop_point", self.name])

    index = 0

    def wheel(*args):
        nonlocal index
        name = f"point{index}"
        index += 1
        events.append(["wheel", name])
        return Point(name)

    with (
        patch.object(u, "range", lambda count: Iterator(), create=True),
        patch.object(u, "wheel_x", wheel),
        patch.object(u, "wheel_y", wheel),
    ):
        result = (
            u.draw_transit_ring_degree_steps(240, 180)
            if transit
            else u.draw_degree_ring(240, 36, 180, "S")
        )
    return [result, events]


def snapshot():
    return (
        [
            circle_stage(name, mode)
            for name in RENDERERS
            for mode in (
                "normal",
                "helper_error",
                "write_error",
                "mutation",
                "alias",
                "private_override",
            )
        ]
        + utility_cases()
        + [
            raw_circle(mode)
            for mode in ("normal", "dual", "format_error", "membership_error")
        ]
        + [
            tick_callbacks(transit, mode)
            for transit in (False, True)
            for mode in ("normal", "iterator_error", "float_error", "wheel_error")
        ]
        + missing_offsets()
        + [tick_cleanup(False), tick_cleanup(True)]
    )


class NativeDrawerCircles(TestCase):
    def test_actual_renderers_do_not_prepare_a_document(self):
        for name in RENDERERS:
            with self.subTest(renderer=name):
                result = circle_stage(name)
                self.assertEqual(result[:2], ["return", None])
                self.assertNotIn(["document"], result[3])
                self.assertEqual(len(result[2]), 6)

    def test_circle_helpers_and_template_errors_preserve_partial_writes(self):
        for name in RENDERERS:
            for mode in ("helper_error", "write_error"):
                with self.subTest(renderer=name, mode=mode):
                    result = circle_stage(name, mode)
                    self.assertEqual(result[:2], ["error", "ValueError"])
                    self.assertEqual(list(result[3]), ["transitRing", "degreeRing"])

    def test_nominal_renderers_discard_current_private_helper_return(self):
        for name in RENDERERS:
            with self.subTest(renderer=name):
                result = circle_stage(name, "private_override")
                self.assertEqual(
                    result, ["return", None, {}, [["private_override", True]]]
                )

    def test_stage_keeps_opaque_operands_and_callback_results_by_identity(self):
        marker = object()
        calls = []
        receiver = SimpleNamespace(
            main_radius=marker,
            first_circle_radius=marker,
            second_circle_radius=marker,
            third_circle_radius=marker,
            chart_type=marker,
            first_obj=SimpleNamespace(seventh_house=SimpleNamespace(abs_pos=marker)),
            chart_colors_settings=dict.fromkeys(
                (
                    "paper_0",
                    "paper_1",
                    "zodiac_radix_ring_0",
                    "zodiac_radix_ring_1",
                    "zodiac_radix_ring_2",
                ),
                marker,
            ),
        )

        def callback(*args):
            calls.append(args)
            return marker

        with patch.multiple(d, **{name: callback for name in HELPERS}):
            template = {}
            self.assertIsNone(d.ChartDrawer._setup_radix_circles(receiver, template))
        self.assertEqual(template["transitRing"], "")
        self.assertTrue(
            all(
                value is marker
                for key, value in template.items()
                if key != "transitRing"
            )
        )
        self.assertEqual(len(calls), 5)
        self.assertTrue(all(value is marker for args in calls for value in args))

    def test_public_helpers_preserve_signatures_and_native_route(self):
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
            function = getattr(u, name)
            body = inspect.getsource(function)
            current = ast.parse(body).body[0]
            original = declarations[name]
            with self.subTest(name=name):
                self.assertIs(getattr(d, name), function)
                self.assertEqual(ast.dump(current.args), ast.dump(original.args))
                self.assertEqual(ast.dump(current.returns), ast.dump(original.returns))
                self.assertEqual(inspect_python(body, str(source)), [])
                self.assertTrue(inspect_python(ast.unparse(original), str(source)))
                self.assertEqual(len(current.body), 2)
                marker = RuntimeError("native circle sentinel")
                with (
                    patch.object(u._native, "drawer_operation", side_effect=marker),
                    self.assertRaises(RuntimeError) as caught,
                ):
                    args = [
                        object()
                        for parameter in inspect.signature(function).parameters.values()
                        if parameter.default is inspect.Parameter.empty
                    ]
                    function(*args)
                self.assertIs(caught.exception, marker)
        path = root / "crates/python/src/drawer_bridge.rs"
        self.assertEqual(inspect_native(path.read_text(), str(path)), [])

    def test_isolated_source_circle_envelopes(self):
        root = Path(__file__).resolve().parents[2]
        sys.path.insert(0, str(root))
        from tools.rust_core.differential import run_children

        source = oracle_source()
        verify_oracle_source(source)
        script = "import sys,runpy,json;sys.path.insert(0,sys.argv[1]);n=runpy.run_path(sys.argv[2]);print(json.dumps(n['snapshot'](),ensure_ascii=True))"
        env = dict(os.environ)
        env.pop("PYTHONPATH", None)
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        outputs = run_children(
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
        old, new = [json.loads(outputs[name]) for name in ("source", "candidate")]
        self.assertEqual(len(old), 76)
        for index, values in enumerate(zip(old, new, strict=True)):
            with self.subTest(case=index):
                self.assertEqual(*values)


if __name__ == "__main__":
    main()
