"""Template prerequisites over raw manual values; no astronomy or SVG fixtures.

Full template/default section observation and document emission remain separate
until their actual Source hooks are linked. Generator code/frame is not inferred
from these bounded protocol cases.
"""

import ast
import inspect
import json
import os
import sys
from pathlib import Path
from types import SimpleNamespace
from unittest import TestCase, main
from unittest.mock import patch

from kerykeion.charts import drawer as d
from kerykeion.charts import utils as u
from kerykeion.schemas import models as m
if __name__ != "<run_path>":
    from oracle_inputs import candidate_root, oracle_python, oracle_source, verify_oracle_source


def envelope(call, events):
    try:
        value = call()
        return ["return", type(value).__name__, value, events.copy()]
    except Exception as error:  # noqa: BLE001 -- exact Source error envelope
        return [
            "error",
            type(error).__name__,
            str(error),
            None if error.__cause__ is None else type(error.__cause__).__name__,
            None if error.__context__ is None else type(error.__context__).__name__,
            error.__suppress_context__,
            events.copy(),
        ]


def receiver(kind="Natal"):
    events = []
    obj = SimpleNamespace(
        chart_type=kind,
        custom_title=None,
        first_obj=SimpleNamespace(
            name="First",
            city="City",
            nation="Country",
            iso_formatted_local_datetime="2023-06-15T12:00:00+00:00",
            effective_houses_system_identifier="P",
            effective_houses_system_name="Placidus",
        ),
        second_obj=SimpleNamespace(
            name="Second",
            iso_formatted_local_datetime="2024-07-16T08:00:00+00:00",
            return_type="Solar",
        ),
        auto_size=True,
        height=900,
        width=1200,
        _VERTICAL_PADDING_TOP=15,
        _VERTICAL_PADDING_BOTTOM=15,
        _WHEEL_GROWTH_MIN_HEIGHT=800,
        _WHEEL_GROWTH_TALL_HEIGHT=1000,
        _WHEEL_GROWTH_SCALE=1.15,
        _WHEEL_GROWTH_SCALE_TALL=1.45,
        available_planets_setting=[1, 2],
        aspects_list=[1],
    )
    obj.first_obj.first_subject = SimpleNamespace(name="Parent First")
    obj.first_obj.second_subject = SimpleNamespace(name="Parent Second")
    obj._renderer = SimpleNamespace(
        is_dual_wheel=lambda: events.append("dual") or False
    )
    obj._translate = lambda key, default: (
        events.append(["translate", key, default]) or default
    )
    obj._truncate_name = lambda name: events.append(["truncate", name]) or name
    return obj, events


def title_case(kind, override=None, stored=None, mutation=False):
    obj, events = receiver(kind)
    obj.custom_title = stored
    if mutation:

        class Name:
            @property
            def name(self):
                events.append("name getter")
                obj._truncate_name = lambda name: events.append("new truncate") or name
                return "Mutable"

        obj.first_obj = Name()
    with (
        patch.object(
            d,
            "format_iso_display",
            lambda value, fmt: events.append(["date", value, fmt]) or "DATE",
        ),
        patch.object(
            d,
            "extract_year_from_iso",
            lambda value: events.append(["year", value]) or -44,
        ),
        patch.object(
            d,
            "return_label_keys",
            lambda value: events.append("return labels") or ("return", "Return"),
        ),
    ):
        return envelope(lambda: d.ChartDrawer._get_chart_title(obj, override), events)


def description_case(pattern):
    obj, events = receiver()
    original = obj._translate
    obj._translate = lambda key, default: (
        pattern if key == "chart_contents" else original(key, default)
    )

    def string(value):
        events.append(["str", value])
        return str(value)

    with (
        patch.object(d, "str", string, create=True),
        patch.object(
            d,
            "format_iso_display",
            lambda value, fmt: events.append(["date", value, fmt]) or "DATE",
        ),
    ):
        return envelope(
            lambda: d.ChartDrawer._get_chart_description(obj, "TITLE"), events
        )


def growth_case(auto, dual, height, raw=False):
    obj, events = receiver()
    obj.auto_size, obj.height = auto, height
    obj._renderer.is_dual_wheel = lambda: events.append("dual") or dual
    marker = object()
    if raw:
        obj._WHEEL_GROWTH_SCALE = marker
        return [d.ChartDrawer._wheel_growth_scale(obj) is marker, events]
    return envelope(lambda: d.ChartDrawer._wheel_growth_scale(obj), events)


def viewbox_case(width, height, mutate=False):
    obj, events = receiver()
    obj.width, obj.height = width, height
    if mutate:

        class Top:
            def __neg__(self):
                events.append("negative")
                return self

            def __radd__(self, value):
                events.append(["add top", value])
                return value + 15

            def __format__(self, spec):
                events.append(["format top", spec])
                obj.width = 1400
                return "-15"

        obj._VERTICAL_PADDING_TOP = Top()
    return envelope(lambda: d.ChartDrawer._dynamic_viewbox(obj), events)


def numeric_trace():
    events = []

    class Math:
        @property
        def pi(self):
            events.append("pi")
            return 3.0

        @property
        def cos(self):
            events.append("cos getter")
            return lambda angle: events.append(["cos", angle]) or 0.25

    with patch.object(u, "math", Math()):
        return envelope(lambda: u.wheel_x(2, 10, 30), events)


def slice_trace():
    events = []

    def wheel(axis):
        return lambda *args: events.append([axis, *args]) or 2

    def string(value):
        events.append(["str", value])
        return str(value)

    with (
        patch.object(u, "wheel_x", wheel("x")),
        patch.object(u, "wheel_y", wheel("y")),
        patch.object(u, "str", string, create=True),
    ):
        return envelope(
            lambda: u.draw_zodiac_slice(4, "Natal", 20, 257, 30, "STYLE", "SIGN"),
            events,
        )


def slices_case(failure=False):
    events = []
    obj = SimpleNamespace(
        first_circle_radius=4,
        chart_type="Natal",
        first_obj=SimpleNamespace(seventh_house=SimpleNamespace(abs_pos=20)),
        chart_colors_settings={"zodiac_bg_0": "RED", "zodiac_bg_1": "BLUE"},
    )

    def draw(**kwargs):
        events.append(list(kwargs.items()))
        if failure:
            raise ValueError("slice callback")
        return kwargs["type"]

    with (
        patch.object(d, "get_args", lambda value: ("Ari", "Tau")),
        patch.object(d, "draw_zodiac_slice", draw),
    ):
        return envelope(
            lambda: d.ChartDrawer._draw_zodiac_circle_slices(obj, 30), events
        )


def snapshot():
    cases = [
        envelope(lambda f=f, index=index: f(index, 10.0, 30.0), [])
        for f in (u.wheel_x, u.wheel_y)
        for index in (-3, 0, 0.5, 257)
    ]
    cases += [
        envelope(
            lambda kind=kind, index=index: u.draw_zodiac_slice(
                4.0, kind, 20.0, index, 30.0, "λ\ud800", "Ari"
            ),
            [],
        )
        for kind in ("Natal", "Transit", "Synastry")
        for index in (-3, 0.5, 257)
    ]
    cases += [numeric_trace(), slice_trace()]
    cases += [
        growth_case(True, False, height) for height in (0, 799, 800, 999, 1000, 1500)
    ]
    cases += [
        growth_case(False, False, 900),
        growth_case(True, True, 900),
        growth_case(True, False, 900, raw=True),
    ]
    cases += [
        viewbox_case(width, height)
        for width, height in ((1200, 777), (1200.5, 777.5), (2**80, -1))
    ]
    cases += [viewbox_case(1200, 777, True)]
    cases += [
        title_case(kind)
        for kind in (
            "Natal",
            "Composite",
            "Transit",
            "Synastry",
            "DualReturnChart",
            "SingleReturnChart",
            "Progression",
            "Other",
        )
    ]
    cases += [
        title_case("Natal", override=""),
        title_case("Natal", stored="Stored"),
        title_case("Natal", mutation=True),
    ]
    cases += [
        description_case(pattern)
        for pattern in (
            "{points} points, {aspects} aspects",
            "{missing}",
            "{points",
            "{points.foo}",
            "{points[0]}",
            None,
        )
    ]
    cases += [slices_case(), slices_case(True)]
    return cases


class NativeTemplatePrerequisites(TestCase):
    def test_shared_payload_consumes_captured_models_without_dump(self):
        from test_native_chart_drawer import full_chart, subject

        chart = full_chart()
        obj = d.ChartDrawer(chart, auto_size=False)
        chart.subject = subject(name="Replacement")
        obj.first_obj.name = "Captured live"
        with (
            patch.object(
                m.SingleChartDataModel,
                "model_dump",
                side_effect=AssertionError("chart dump"),
            ),
            patch.object(
                m.AstrologicalSubjectModel,
                "model_dump",
                side_effect=AssertionError("subject dump"),
            ),
        ):
            values = d._native.drawer_template_payload(
                obj._live_display_fields(), auto_size=False
            )
        self.assertEqual((values["chart_width"], values["chart_height"]), ("870", "550"))
        self.assertIn("Captured live", values["stringTitle"])
        self.assertIn("<path", values["makeZodiac"])
        self.assertIn("<use", values["makePlanets"])
        self.assertTrue(all(type(value) is str for value in values.values()))

    def test_source_raw_helpers_aliases_errors_and_lifetimes(self):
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
        old, new = [json.loads(outputs[key]) for key in ("source", "candidate")]
        self.assertEqual(len(old), 51)
        for index, pair in enumerate(zip(old, new, strict=True)):
            with self.subTest(case=index):
                self.assertEqual(*pair)

    def test_source_signatures_and_direct_native_sentinels(self):
        root = Path(__file__).resolve().parents[2]
        sys.path.insert(0, str(root))
        from tools.rust_core.architecture import inspect_native, inspect_python

        for path in ("crates/python/src/charts.rs", "crates/python/src/drawer_bridge.rs"):
            self.assertEqual(inspect_native((root / path).read_text(), path), [])
        for current, path, names, klass in (
            (
                d,
                "drawer.py",
                (
                    "_wheel_growth_scale",
                    "_dynamic_viewbox",
                    "_get_chart_title",
                    "_get_chart_description",
                    "_draw_zodiac_circle_slices",
                ),
                "ChartDrawer",
            ),
            (u, "utils.py", ("wheel_x", "wheel_y", "draw_zodiac_slice"), None),
        ):
            tree = ast.parse(
                (
                    oracle_source() / "kerykeion/charts" / path
                ).read_text()
            )
            if klass:
                tree = next(
                    node
                    for node in tree.body
                    if isinstance(node, ast.ClassDef) and node.name == klass
                )
            original = {
                node.name: node
                for node in tree.body
                if isinstance(node, ast.FunctionDef)
            }
            for name in names:
                func = getattr(current.ChartDrawer if klass else current, name)
                node = ast.parse(inspect.getsource(func).strip()).body[0]
                self.assertEqual(inspect_python(ast.unparse(node), path), [], name)
                self.assertTrue(
                    inspect_python(ast.unparse(original[name]), path), name
                )
                self.assertEqual(len(node.body), 2, name)
                self.assertIsInstance(node.body[1], ast.Return, name)
                self.assertIsInstance(node.body[1].value, ast.Call, name)
                self.assertEqual(ast.dump(node.args), ast.dump(original[name].args))
                self.assertEqual(
                    ast.dump(node.returns) if node.returns is not None else None,
                    ast.dump(original[name].returns)
                    if original[name].returns is not None
                    else None,
                )
                with patch.object(
                    current._native,
                    "drawer_operation",
                    side_effect=RuntimeError("native sentinel"),
                ):
                    args = [
                        object()
                        for p in inspect.signature(func).parameters.values()
                        if p.default is inspect.Parameter.empty
                    ]
                    with self.assertRaisesRegex(RuntimeError, "native sentinel"):
                        func(*args)


if __name__ == "__main__":
    main()
