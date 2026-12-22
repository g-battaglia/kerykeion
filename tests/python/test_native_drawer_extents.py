"""Live/typed canvas extents over identical manual data and current callbacks.

Template/layout projection and generator code/frame introspection remain outside
this finite group. Source application models contain no astronomical provider.
"""

import ast
import inspect
import json
import os
import runpy
import sys
import types
from pathlib import Path
from unittest import TestCase, main
from unittest.mock import patch

from kerykeion.charts import drawer as d
if __name__ != "<run_path>":
    from oracle_inputs import candidate_root, oracle_python, oracle_source, verify_oracle_source


def envelope(call, events):
    try:
        value = call()
        return ["return", type(value).__name__, value, events.copy()]
    except Exception as error:  # noqa: BLE001 -- exact Source protocol envelope
        return [
            "error",
            type(error).__name__,
            str(error),
            None if error.__cause__ is None else type(error.__cause__).__name__,
            None if error.__context__ is None else type(error.__context__).__name__,
            error.__suppress_context__,
            events.copy(),
        ]


def receiver(kind="Natal", house=True, cusp=False, trace=False):
    events = []

    class Receiver(d.ChartDrawer):
        def __getattribute__(self, name):
            if trace and name in {
                "main_radius",
                "chart_type",
                "_grid_x_shift",
                "_padding",
                "_renderer",
                "show_house_position_comparison",
                "show_cusp_position_comparison",
                "second_obj",
                "_HOUSE_COMPARISON_GRID_X_FIRST",
                "_HOUSE_COMPARISON_GRID_X_SECOND",
                "_TRANSIT_HOUSE_COMPARISON_X",
                "_CUSP_COMPARISON_GRID_STRIDE",
                "_CUSP_COMPARISON_GRID_GAP",
                "_CUSP_COMPARISON_GRID_RIGHT_MARGIN",
                "_SINGLE_CUSP_COMPARISON_GRID_GAP",
                "height",
                "_vertical_offsets",
                "aspects_list",
                "double_chart_aspect_grid_type",
            }:
                events.append(["field", name])
            return super().__getattribute__(name)

    obj = Receiver.__new__(Receiver)
    obj.chart_type, obj.main_radius, obj._grid_x_shift, obj._padding = kind, 240, 0, 20
    obj.height = 550
    obj.double_chart_aspect_grid_type = "list"
    obj._vertical_offsets = {"aspect_list": 50.0, "title": 0.0}
    obj.show_house_position_comparison, obj.show_cusp_position_comparison = house, cusp
    obj.first_obj = types.SimpleNamespace(name="  Alexander First  ")
    obj.second_obj = types.SimpleNamespace(name="  Elizabeth Second  ")
    obj.aspects_list = list(range(3))
    obj.active_points = ["Sun", "Moon"]
    obj.available_kerykeion_celestial_points = [
        types.SimpleNamespace(gauquelin_sector=None)
    ]
    obj._language_dict, obj._fallback_language_dict = {}, {}
    obj._count_aspect_grid_planets = lambda: events.append("rows") or 14
    obj._is_right_panel_mode = lambda: events.append("panel mode") or False
    obj._gauquelin_grid_carries_oob_badges = lambda: events.append("badges") or False
    cls = d.CHART_RENDERERS[kind]
    obj._renderer = cls.__new__(cls)
    obj._renderer.drawer = obj
    return obj, events


def extents_case(
    kind,
    house,
    cusp,
    left=False,
    panel=False,
    table=False,
    trace=False,
    gauq=False,
    second=True,
):
    obj, events = receiver(kind, house, cusp, trace)
    obj.second_obj = obj.second_obj if second else None
    obj.double_chart_aspect_grid_type = "table" if table else "list"
    obj._is_right_panel_mode = lambda: events.append("panel mode") or panel
    if gauq:
        obj.available_kerykeion_celestial_points[0].gauquelin_sector = 1
    if kind == "DualReturnChart":
        obj._translate = lambda key, default: (
            events.append(["translation", key, default]) or default
        )
        with patch.object(
            d,
            "return_label_keys",
            lambda value: events.append("return keys") or ("Solar", "Solar Return"),
        ):
            return envelope(
                obj._estimate_left_content_right_edge
                if left
                else obj._estimate_required_width_full,
                events,
            )
    return envelope(
        obj._estimate_left_content_right_edge
        if left
        else obj._estimate_required_width_full,
        events,
    )


def names_case(missing=False):
    obj, events = receiver()

    class Fields:
        def __init__(self, label):
            self.label = label

        def model_dump(self):
            events.append(["dump", self.label])
            return (
                {"Sun": "Sol", "Moon": ""}
                if self.label == "selected"
                else {"Moon": "Luna"}
            )

    if not missing:
        obj._language_model = types.SimpleNamespace(celestial_points=Fields("selected"))
        obj._fallback_language_model = types.SimpleNamespace(
            celestial_points=Fields("fallback")
        )
    return envelope(obj._get_active_point_display_names, events)


def grid_case(names, radix=False, title=False, malformed=False):
    obj, events = receiver()
    obj._get_active_point_display_names = lambda: events.append("names") or names

    def estimate(text, font):
        events.append(["estimate", text, font])
        if malformed and text != "Sun":
            raise StopIteration("current estimate")
        return len(text) * font

    def translate(key, default):
        events.append(["translate", key, default])
        return "Heading"

    def maximum(values, *args, **kwargs):
        events.append(["max", type(values).__name__, list(kwargs)])
        return max(values, *args, **kwargs) if args else max(values, **kwargs)

    obj._estimate_text_width, obj._translate = estimate, translate
    with patch.object(d, "max", maximum, create=True):
        return envelope(
            lambda: obj._estimate_house_comparison_grid_width(
                column_labels=["Header", "", "Third"],
                include_radix_column=radix,
                include_title=title,
                minimum_width=0,
            ),
            events,
        )


def enumerate_case():
    obj, events = receiver()
    obj._get_active_point_display_names = list
    obj._estimate_text_width = lambda text, font: (
        events.append(["estimate", text, font]) or len(text)
    )

    def enumerate_offsets(values):
        events.append(["enumerate", values])
        return iter([(1, 900), (0, 700)])

    with patch.object(d, "enumerate", enumerate_offsets, create=True):
        return envelope(
            lambda: obj._estimate_house_comparison_grid_width(
                column_labels=["A", "BB"],
                include_radix_column=False,
                include_title=False,
                minimum_width=0,
            ),
            events,
        )


def panel_case(height=550, fail=False):
    obj, events = receiver("Transit", trace=True)
    obj.height = height
    obj._estimate_left_content_right_edge = lambda: events.append("left helper") or 1224
    if fail:
        obj._vertical_offsets = {}
    return envelope(obj._get_right_panel_aspect_params, events)


def update_case(mode):
    obj, events = receiver()
    obj.width = "old"

    def estimate():
        events.append("estimate")
        if mode in {"estimate", "handler", "uncaught"}:
            raise RuntimeError("estimate failure")
        return 890

    def minimum():
        events.append("minimum")
        if mode == "minimum":
            raise ValueError("minimum failure")
        return 870

    def debug(message, error):
        events.append(["debug", message, type(error).__name__, str(error)])
        if mode == "handler":
            raise ValueError("debug failure")

    obj._estimate_required_width_full, obj._minimum_width_for_chart_type = (
        estimate,
        minimum,
    )
    with patch.object(d, "logger", types.SimpleNamespace(debug=debug)):
        if mode == "uncaught":
            with patch.object(d, "Exception", ValueError, create=True):
                result = envelope(obj._update_width_to_content, events)
        else:
            result = envelope(obj._update_width_to_content, events)
    return [result, obj.width]


def source_constructor_case(auto=True):
    fixtures = runpy.run_path(
        str(Path(__file__).with_name("test_native_chart_drawer.py"))
    )
    chart = fixtures["full_chart"]()
    with (
        patch.object(
            type(chart), "model_dump", side_effect=AssertionError("chart dump")
        ),
        patch.object(
            type(chart.subject),
            "model_dump",
            side_effect=AssertionError("subject dump"),
        ),
    ):
        obj = d.ChartDrawer(chart, auto_size=auto)
    return [
        obj.width,
        obj.height,
        obj.first_obj is chart.subject,
        obj.aspects_list is chart.aspects,
        obj._estimate_required_width_full(),
        obj._minimum_width_for_chart_type(),
    ]


def snapshot():
    cases = [
        extents_case(kind, house, cusp, left)
        for kind in ("Natal", "Transit", "Progression", "Synastry", "DualReturnChart")
        for house, cusp, left in (
            (False, False, False),
            (True, False, False),
            (False, True, False),
            (True, True, False),
            (True, True, True),
        )
    ]
    cases += [
        extents_case("Transit", True, False, panel=panel, table=table, trace=True)
        for panel, table in ((True, False), (True, True), (False, True))
    ]
    cases += [
        extents_case("Synastry", True, True, left=left, trace=True)
        for left in (False, True)
    ]
    cases += [
        extents_case("Synastry", True, True, left=left, second=False)
        for left in (False, True)
    ]
    cases += [
        extents_case("Natal", True, False, gauq=True),
        names_case(),
        names_case(True),
    ]
    cases += [
        grid_case(names, radix, title)
        for names in ([], ["A", "BB"])
        for radix, title in ((False, False), (True, False), (True, True))
    ]
    cases += [grid_case(["A"], malformed=True), enumerate_case()]
    cases += [panel_case(height) for height in (550, 999, 1000, 2000)]
    cases += [panel_case(fail=True)]
    cases += [
        update_case(mode)
        for mode in ("normal", "estimate", "minimum", "handler", "uncaught")
    ]
    cases += [source_constructor_case(True), source_constructor_case(False)]
    return cases


class NativeDrawerExtents(TestCase):
    def test_source_live_extents_callbacks_errors_and_default_constructor(self):
        root = Path(__file__).resolve().parents[2]
        sys.path.insert(0, str(root))
        from tools.rust_core.differential import run_children

        source = oracle_source()
        verify_oracle_source(source)
        script = "import sys,runpy,json;sys.path.insert(0,sys.argv[1]);n=runpy.run_path(sys.argv[2]);print(json.dumps(n['snapshot'](),ensure_ascii=True))"
        source_python = oracle_python()
        env = dict(os.environ)
        env.pop("PYTHONPATH", None)
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        outputs = run_children(
            {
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
            },
            env,
            parallel=True,
        )
        old, new = [json.loads(outputs[key]) for key in ("source", "candidate")]
        self.assertEqual(len(old), 55)
        for index, (expected, actual) in enumerate(zip(old, new, strict=True)):
            with self.subTest(case=index):
                self.assertEqual(expected, actual)

    def test_direct_delegates_signatures_and_native_sentinels(self):
        root = Path(__file__).resolve().parents[2]
        old = ast.parse(
            (
                oracle_source() / "kerykeion/charts/drawer.py"
            ).read_text()
        )
        cls = next(
            n
            for n in old.body
            if isinstance(n, ast.ClassDef) and n.name == "ChartDrawer"
        )
        originals = {n.name: n for n in cls.body if isinstance(n, ast.FunctionDef)}
        for name in (
            "_get_active_point_display_names",
            "_estimate_house_comparison_grid_width",
            "_get_right_panel_aspect_params",
            "_estimate_left_content_right_edge",
            "_estimate_required_width_full",
            "_minimum_width_for_chart_type",
            "_update_width_to_content",
        ):
            func = getattr(d.ChartDrawer, name)
            current = ast.parse(inspect.getsource(func).strip()).body[0]
            self.assertEqual(ast.dump(current.args), ast.dump(originals[name].args))
            self.assertEqual(
                ast.dump(current.returns), ast.dump(originals[name].returns)
            )
            self.assertIsInstance(current.body[-1], ast.Return)
            self.assertEqual(current.body[-1].value.func.attr, "drawer_operation")
            with patch.object(
                d._native,
                "drawer_operation",
                side_effect=RuntimeError("native sentinel"),
            ):
                kwargs = {
                    parameter.name: object()
                    for parameter in inspect.signature(func).parameters.values()
                    if parameter.name != "self"
                    and parameter.default is inspect.Parameter.empty
                }
                with self.assertRaisesRegex(RuntimeError, "native sentinel"):
                    func(object(), **kwargs)

    def test_actual_auto_width_and_no_canonical_dump(self):
        self.assertEqual(source_constructor_case(True)[0], 890)
        self.assertEqual(source_constructor_case(False)[0], 870)
        self.assertEqual(update_case("normal")[1], 890)
        self.assertEqual(update_case("estimate")[1], "old")
        obj, _ = receiver("Transit")
        self.assertEqual(obj._estimate_left_content_right_edge(), 1224)
        self.assertEqual(obj._get_right_panel_aspect_params()["x_offset"], 1204)
        self.assertEqual(enumerate_case()[0:3], ["return", "int", 902])


if __name__ == "__main__":
    main()
