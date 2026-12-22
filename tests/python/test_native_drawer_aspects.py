"""Actual renderer aspect-stage contract retained for its native successor."""

import ast
import inspect
import json
import os
import sys
import types
from pathlib import Path
from types import SimpleNamespace
from unittest import TestCase, main
from unittest.mock import patch

from kerykeion.charts import drawer as d
from kerykeion.charts import utils as u
from kerykeion.schemas.models import AspectModel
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


def stage(name):
    """Current helpers and partial writes over the actual nominal renderer."""
    events = []
    drawer = SimpleNamespace(
        double_chart_aspect_grid_type="list",
        aspects_list=[],
        planets_settings=[],
        aspects_settings=[],
        height=565,
        main_radius=240,
        first_obj=SimpleNamespace(name="FIRST"),
        second_obj=SimpleNamespace(name="SECOND"),
        _is_right_panel_mode=lambda: False,
    )

    def document():
        events.append(["document"])
        raise AssertionError("aspect stage must not prepare a document")

    def single(data):
        events.append(["single-helper"])
        data["current"] = "ASPECTS"
        return "ignored private result"

    def lines(*args):
        events.append(["lines", list(args)])
        return "LINES"

    def listing(*args, **kwargs):
        events.append(["list", list(args), kwargs])
        return "LIST"

    drawer._live_display_fields = document
    drawer._setup_single_chart_aspects = single
    drawer._draw_all_aspects_lines = lines
    renderer = object.__new__(getattr(d, name))
    renderer.drawer = drawer
    renderer._aspect_list_title = lambda: "TITLE"
    renderer._translate = lambda key, default: default
    template = {}
    with patch.object(d, "draw_transit_aspect_list", listing, create=True):
        try:
            result = renderer.setup_aspects(template)
            return ["return", result, template, events]
        except Exception as error:  # noqa: BLE001 -- exact normal error envelope
            return ["error", type(error).__name__, str(error), template, events]


def error_envelope(function, events):
    try:
        return ["return", function(), events]
    except Exception as error:  # noqa: BLE001 -- exact source callback envelope

        def describe(value):
            return None if value is None else [type(value).__name__, str(value)]

        return [
            "error",
            type(error).__name__,
            str(error),
            describe(error.__cause__),
            describe(error.__context__),
            error.__suppress_context__,
            events,
        ]


def line_fields(degrees=90, first=10.5):
    return {
        "p1_name": "Sun",
        "p1_owner": "FIRST",
        "p2_name": "Moon",
        "p2_owner": "SECOND",
        "p1_abs_pos": first,
        "p2_abs_pos": 100.25,
        "p1": 0,
        "p2": 1,
        "aspect": "square",
        "aspect_degrees": degrees,
        "orbit": 2.5,
        "diff": 90,
        "aspect_movement": "Separating",
    }


def line_case(degrees, icons, positions, first=10.5):
    aspect = AspectModel(**line_fields(degrees, first))
    result = error_envelope(
        lambda: u.draw_aspect_line(
            240, 80, aspect, "INK", 180.5, icons, positions, show_aspect_movement=True
        ),
        [],
    )
    return [result, positions]


def line_effects(mode):
    events = []

    class Row(dict):
        def __getitem__(self, key):
            events.append(["item", key])
            if mode == "item_error" and key == "p2_abs_pos":
                raise ValueError("current position")
            return super().__getitem__(key)

    def model(**fields):
        events.append(["model", list(fields)])
        if mode == "model_error":
            raise ValueError("current model")
        return Row(fields)

    def integer(value):
        events.append(["int", value])
        return int(value)

    def x(*args):
        events.append(["x", list(args)])
        if mode == "wheel_error":
            raise ValueError("current wheel")
        if mode == "alias":
            u.wheel_y = lambda *args: events.append(["late-y", list(args)]) or 2.5
        return 1.5

    def y(*args):
        events.append(["y", list(args)])
        return 2.5

    def escape(value):
        events.append(["escape", value])
        return value

    positions = []
    with patch.multiple(
        u,
        create=True,
        AspectModel=model,
        int=integer,
        wheel_x=x,
        wheel_y=y,
        escape_svg_text=escape,
    ):
        result = error_envelope(
            lambda: u.draw_aspect_line(
                240,
                80,
                line_fields(),
                "INK",
                180.5,
                mode != "no_icon",
                positions,
                show_aspect_movement=True,
            ),
            events,
        )
    return [result, positions]


def all_effects(mode):
    events = []

    class Row(dict):
        def __getitem__(self, key):
            events.append(["get", self.get("tag"), key])
            if mode == "getter_stop" and key == "name":
                raise StopIteration("current color")
            return super().__getitem__(key)

    rows = [
        Row(tag="other", name="other", color="BAD"),
        Row(tag="first", name="square", color="INK"),
        Row(tag="late", name="square", color="LATE"),
    ]
    if mode == "first_empty":
        rows[1]["color"] = ""

    class Settings(list):
        def __iter__(self):
            events.append(["iterator"])
            if mode == "capture_next":
                d.next = lambda *_: "LATE"
            return super().__iter__()

    receiver = SimpleNamespace(
        aspects_list=[Row(tag="aspect", aspect="square")],
        aspects_settings=Settings(rows),
        first_obj=SimpleNamespace(seventh_house=SimpleNamespace(abs_pos=180)),
        show_aspect_icons=True,
        show_aspect_movement=False,
    )

    def current_next(iterator, default):
        events.append(["next", isinstance(iterator, types.GeneratorType), default])
        if mode == "lazy":
            return "OVERRIDE"
        return next(iterator, default)

    def line(**fields):
        events.append(["line", list(fields), fields["color"]])
        return "LINE"

    with patch.multiple(d, create=True, next=current_next, draw_aspect_line=line):
        return error_envelope(
            lambda: d.ChartDrawer._draw_all_aspects_lines(receiver, 240, 80), events
        )


def expanded_stage(name, mode, panel, failure):
    events = []

    class Drawer(SimpleNamespace):
        def __getattribute__(self, key):
            if key in (
                "double_chart_aspect_grid_type",
                "aspects_list",
                "planets_settings",
                "aspects_settings",
                "height",
                "main_radius",
                "chart_colors_settings",
                "_vertical_offsets",
                "_TRANSIT_ASPECT_GRID_X",
                "_TRANSIT_ASPECT_GRID_Y",
            ):
                events.append(["attr", key])
            return super().__getattribute__(key)

    receiver = Drawer(
        double_chart_aspect_grid_type=mode,
        aspects_list=[],
        planets_settings=[],
        aspects_settings=[],
        height=565,
        main_radius=240,
        first_obj=SimpleNamespace(name="FIRST"),
        second_obj=SimpleNamespace(name="SECOND"),
        chart_colors_settings={"paper_0": "INK"},
        _vertical_offsets={"aspect_list": 200, "title": 10},
        _TRANSIT_ASPECT_GRID_X=550,
        _TRANSIT_ASPECT_GRID_Y=450,
    )

    def helper(kind, result):
        def function(*args, **kwargs):
            events.append([kind, list(args), list(kwargs.items())])
            if failure == kind:
                raise ValueError("current " + kind)
            return result

        return function

    receiver._is_right_panel_mode = helper("panel", panel)
    receiver._get_right_panel_aspect_params = helper(
        "params",
        {
            "aspects_per_column": 8,
            "column_width": 90,
            "line_height": 12,
            "x_offset": 600,
            "y_offset": 90,
        },
    )
    receiver._count_aspect_grid_planets = helper("count", 0)
    receiver._get_aspect_grid_planets_setting = helper("planets", [])
    receiver._draw_all_aspects_lines = helper("lines", "LINES")
    renderer = object.__new__(getattr(d, name))
    renderer.drawer = receiver
    renderer._aspect_list_title = helper("title", "TITLE")
    renderer._translate = helper("translate", "TRANSLATED")
    data = {}
    with patch.multiple(
        d,
        draw_transit_aspect_list=helper("list", "LIST"),
        draw_transit_aspect_grid=helper("grid", "GRID"),
    ):
        result = error_envelope(lambda: renderer.setup_aspects(data), events)
    return [result, data]


def title_effects(name):
    events = []
    renderer = object.__new__(getattr(d, name))

    class Name:
        def __format__(self, spec):
            events.append(["format", spec])
            renderer._translate = lambda *args: (
                events.append(["late-translate", list(args)]) or "LATE"
            )
            return "NAME"

    renderer.drawer = SimpleNamespace(first_obj=SimpleNamespace(name=Name()))
    renderer._translate = lambda *args: (
        events.append(["early-translate", list(args)]) or "EARLY"
    )
    return error_envelope(renderer._aspect_list_title, events)


def single_effects(failure):
    events = []
    receiver = SimpleNamespace(
        _grid_x_shift=5.5,
        chart_colors_settings={"paper_0": "INK"},
        available_planets_setting=[],
        aspects_list=[],
        aspects_settings=[],
        main_radius=240,
        third_circle_radius=120,
    )

    def grid(*args, **kwargs):
        events.append(["grid", list(args), list(kwargs.items())])
        if failure == "grid":
            raise ValueError("current grid")
        return "GRID"

    def lines(*args):
        events.append(["lines", list(args)])
        if failure == "lines":
            raise ValueError("current lines")
        return "LINES"

    receiver._draw_all_aspects_lines = lines
    data = {}
    if failure == "color":
        receiver.chart_colors_settings = {}
    with patch.object(d, "draw_aspect_grid", grid):
        result = error_envelope(
            lambda: d.ChartDrawer._setup_single_chart_aspects(receiver, data), events
        )
    return [result, data]


def grid_code_default():
    sys.path.insert(0, str(Path(__file__).parent))
    from test_native_chart_drawer import full_chart

    events = []

    def replacement(*args, **kwargs):
        globals()["_current_grid_events"].append("current code")
        return "<EXTENSION/>"

    original = d.draw_aspect_grid.__code__
    try:
        d.draw_aspect_grid.__code__ = replacement.__code__
        with patch.dict(
            d.draw_aspect_grid.__globals__, {"_current_grid_events": events}
        ):
            obj = d.ChartDrawer(full_chart(), auto_size=False)
            svg = obj.generate_aspect_grid_only_svg_string()
    finally:
        d.draw_aspect_grid.__code__ = original
    return [events, "<EXTENSION/>" in svg]


def retained_color_cell():
    held = []
    receiver = SimpleNamespace(
        aspects_list=[{"aspect": "first"}, {"aspect": "last"}],
        aspects_settings=[
            {"name": "first", "color": "FIRST"},
            {"name": "last", "color": "LAST"},
        ],
        first_obj=SimpleNamespace(seventh_house=SimpleNamespace(abs_pos=0)),
        show_aspect_icons=False,
        show_aspect_movement=False,
    )

    def retain(iterator, default):
        held.append(iterator)
        return "OVERRIDE"

    with patch.multiple(
        d, create=True, next=retain, draw_aspect_line=lambda **kw: "LINE"
    ):
        result = d.ChartDrawer._draw_all_aspects_lines(receiver, 240, 80)
    return [result, next(held[0]), next(held[1])]


def dual_helper(mode, failure):
    """Call the restored private helper with current raw fields and callbacks."""
    events = []
    aspects, planets, settings = [], [], []

    class Title:
        def __format__(self, spec):
            raise AssertionError("private title must remain raw")

        def __str__(self):
            raise AssertionError("private title must remain raw")

    title = Title()

    class Choice:
        def __eq__(self, other):
            events.append(["choice", other])
            if failure == "choice_error":
                raise ValueError("current choice")
            return mode == "list"

    def late(*args, **kwargs):
        events.append(["late-helper"])
        return "LATE"

    class Drawer(d.ChartDrawer):
        def __getattribute__(self, key):
            if key in (
                "double_chart_aspect_grid_type",
                "aspects_list",
                "planets_settings",
                "aspects_settings",
                "height",
                "chart_colors_settings",
                "_get_aspect_grid_planets_setting",
                "_TRANSIT_ASPECT_GRID_X",
                "_TRANSIT_ASPECT_GRID_Y",
                "_draw_all_aspects_lines",
                "main_radius",
            ):
                events.append(["attr", key])
                if failure == "field_" + key:
                    raise ValueError("current " + key)
                if failure == "rebind" and key == "aspects_list":
                    d.draw_transit_aspect_list = d.draw_transit_aspect_grid = late
                if failure == "rebind_lines" and key == "main_radius":
                    object.__setattr__(self, "_draw_all_aspects_lines", late)
            elif key in ("_is_right_panel_mode", "_translate", "_live_display_fields"):
                raise AssertionError("private dual helper must not read " + key)
            return object.__getattribute__(self, key)

    receiver = object.__new__(Drawer)
    receiver.__dict__.update(
        double_chart_aspect_grid_type=Choice(),
        aspects_list=aspects,
        planets_settings=planets,
        aspects_settings=settings,
        height=565,
        main_radius=240,
        chart_colors_settings={} if failure == "color" else {"paper_0": "PAPER"},
        _TRANSIT_ASPECT_GRID_X=550,
        _TRANSIT_ASPECT_GRID_Y=450,
    )

    def selected():
        events.append(["planets-helper"])
        if failure == "planets":
            raise ValueError("current planets helper")
        return planets

    def lines(*args):
        events.append(["lines", list(args)])
        if failure == "lines":
            raise ValueError("current lines")
        return "LINES"

    receiver._get_aspect_grid_planets_setting = selected
    receiver._draw_all_aspects_lines = lines

    def listing(*args, **kwargs):
        events.append(
            [
                "list",
                args[0] is title,
                args[1] is aspects,
                args[2] is planets,
                args[3] is settings,
                list(kwargs.items()),
            ]
        )
        if failure == "helper":
            raise ValueError("current list")
        return "LIST"

    def grid(*args, **kwargs):
        events.append(
            [
                "grid",
                args[0],
                args[1] is planets,
                args[2] is aspects,
                list(args[3:]),
                list(kwargs),
                kwargs["aspects_settings"] is settings,
            ]
        )
        if failure == "helper":
            raise ValueError("current grid")
        return "GRID"

    class Writes(dict):
        def __setitem__(self, key, value):
            events.append(["write", key, value])
            if failure == "write_" + key:
                raise ValueError("current write " + key)
            return super().__setitem__(key, value)

    data = Writes()
    with patch.multiple(
        d, draw_transit_aspect_list=listing, draw_transit_aspect_grid=grid, create=True
    ):
        result = error_envelope(
            lambda: receiver._setup_dual_chart_aspects(data, title), events
        )
    return [result, data]


def dual_snapshot():
    """Both private branches, partial writes, captured aliases and normal errors."""
    common = (
        None,
        "choice_error",
        "write_makeAspectGrid",
        "field_aspects_list",
        "field_aspects_settings",
        "helper",
        "write_makeDoubleChartAspectList",
        "field__draw_all_aspects_lines",
        "field_main_radius",
        "lines",
        "write_makeAspects",
        "rebind",
        "rebind_lines",
    )
    return [
        dual_helper(mode, failure)
        for mode in ("list", "table")
        for failure in (
            *common,
            *(
                ("field_planets_settings", "field_height")
                if mode == "list"
                else (
                    "color",
                    "planets",
                    "field__TRANSIT_ASPECT_GRID_X",
                    "field__TRANSIT_ASPECT_GRID_Y",
                )
            ),
        )
    ]


def more_snapshot():
    cases = [
        line_case(degree, icons, positions)
        for degree in (0, 90)
        for icons in (False, True)
        for positions in (None, [], [(0.0, 0.0, 90)])
    ]
    cases.extend(
        line_case(90, False, [], value) for value in (1e25, float("nan"), float("inf"))
    )
    cases.extend(
        line_effects(mode)
        for mode in (
            "normal",
            "alias",
            "no_icon",
            "model_error",
            "item_error",
            "wheel_error",
        )
    )
    cases.extend(
        all_effects(mode)
        for mode in ("normal", "lazy", "first_empty", "getter_stop", "capture_next")
    )
    cases.extend(
        expanded_stage(name, mode, panel, failure)
        for name in RENDERERS[3:]
        for mode in ("list", "table")
        for panel in (False, True)
        for failure in (None, "lines", "list" if mode == "list" else "grid")
    )
    cases.extend(
        title_effects(name)
        for name in ("TransitChartRenderer", "ProgressionChartRenderer")
    )
    cases.extend(
        single_effects(failure) for failure in (None, "grid", "lines", "color")
    )
    cases.append(grid_code_default())
    cases.append(retained_color_cell())
    return cases


def snapshot():
    """Seven manual application-only routes, with no model/provider projection."""
    return [stage(name) for name in RENDERERS]


class NativeDrawerAspects(TestCase):
    @classmethod
    def setUpClass(cls):
        """Run the two isolated application envelopes once for this module."""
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
        cls.old, cls.new = [json.loads(results[name]) for name in ("source", "candidate")]

    def test_all_seven_stages_preserve_current_helpers_without_a_document(self):
        for name, old, new in zip(RENDERERS, self.old, self.new, strict=True):
            with self.subTest(renderer=name):
                self.assertEqual(old, new)

    def test_source_lines_selection_panels_and_partial_errors(self):
        from tools.rust_core.differential import run_children

        script = "import sys,runpy,json;sys.path.insert(0,sys.argv[1]);n=runpy.run_path(sys.argv[2]);print(json.dumps(n['more_snapshot'](),ensure_ascii=True))"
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
                    str(oracle_source()),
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
        self.assertEqual(len(old), 82)
        for index, pair in enumerate(zip(old, new, strict=True)):
            with self.subTest(case=index):
                self.assertEqual(*pair)

    def test_exact_native_delegates_signatures_and_original_body_rejection(self):
        root = Path(__file__).resolve().parents[2]
        from tools.rust_core.architecture import inspect_native, inspect_python

        original = oracle_source() / "kerykeion/charts/utils.py"
        source = next(
            n
            for n in ast.parse(original.read_text()).body
            if isinstance(n, ast.FunctionDef) and n.name == "draw_aspect_line"
        )
        current = ast.parse(inspect.getsource(u.draw_aspect_line)).body[0]
        self.assertEqual(ast.dump(source.args), ast.dump(current.args))
        self.assertEqual(ast.dump(source.returns), ast.dump(current.returns))
        self.assertTrue(inspect_python(ast.unparse(source), str(original)))
        self.assertEqual(
            inspect_python(inspect.getsource(u.draw_aspect_line), str(original)), []
        )
        path = root / "crates/python/src/drawer_bridge.rs"
        self.assertEqual(inspect_native(path.read_text(), str(path)), [])
        source_drawer = oracle_source() / "kerykeion/charts/drawer.py"
        old_dual = next(
            n
            for cls in ast.parse(source_drawer.read_text()).body
            if isinstance(cls, ast.ClassDef) and cls.name == "ChartDrawer"
            for n in cls.body
            if isinstance(n, ast.FunctionDef) and n.name == "_setup_dual_chart_aspects"
        )
        dual = ast.parse(
            inspect.getsource(d.ChartDrawer._setup_dual_chart_aspects).strip()
        ).body[0]
        self.assertEqual(ast.dump(old_dual.args), ast.dump(dual.args))
        self.assertEqual(ast.dump(old_dual.returns), ast.dump(dual.returns))
        self.assertEqual(ast.get_docstring(old_dual), ast.get_docstring(dual))
        self.assertTrue(inspect_python(ast.unparse(old_dual), str(source_drawer)))
        self.assertEqual(
            inspect_python(
                ast.unparse(dual),
                str(source_drawer),
            ),
            [],
        )
        marker = RuntimeError("native aspect sentinel")
        for function, args in (
            (u.draw_aspect_line, (240, 80, object(), "INK", 0)),
            (d.ChartDrawer._draw_all_aspects_lines, (object(), 240, 80)),
            (d.ChartDrawer._setup_single_chart_aspects, (object(), {})),
            (d.ChartDrawer._setup_dual_chart_aspects, (object(), {}, object())),
            (d.TransitChartRenderer._aspect_list_title, (object(),)),
            (d.ProgressionChartRenderer._aspect_list_title, (object(),)),
        ):
            with (
                patch.object(u._native, "drawer_operation", side_effect=marker),
                self.assertRaises(RuntimeError) as caught,
            ):
                function(*args)
            self.assertIs(caught.exception, marker)

    def test_source_private_dual_helper_order_identity_and_partial_errors(self):
        from tools.rust_core.differential import run_children

        script = "import sys,runpy,json;sys.path.insert(0,sys.argv[1]);n=runpy.run_path(sys.argv[2]);print(json.dumps(n['dual_snapshot'](),ensure_ascii=True))"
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
                    str(oracle_source()),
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
        self.assertEqual(len(old), 32)
        self.assertEqual(old[0][0][:2], ["return", None])
        self.assertEqual(old[15][0][:2], ["return", None])
        for index, pair in enumerate(zip(old, new, strict=True)):
            with self.subTest(case=index):
                self.assertEqual(*pair)

    def test_all_seven_source_stages_are_valid(self):
        self.assertEqual(len(self.old), 7)
        self.assertTrue(all(value[:2] == ["return", None] for value in self.old))


if __name__ == "__main__":
    main()
