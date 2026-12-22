"""Shared side-table prerequisites over identical raw application models.

The full default grid stage retains its separate document boundary until its
wheel and planet dependencies are linked. No provider values or SVG files are
captured; Source/candidate comparison runs only in isolated process memory.
"""

import ast
import json
import os
import sys
import unittest
import weakref
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

if __name__ != "<run_path>":
    from oracle_inputs import candidate_root, oracle_python, oracle_source, verify_oracle_source


def envelope(call, events):
    try:
        return ["return", call(), events]
    except Exception as exc:  # noqa: BLE001 - differential exception envelope

        def cause(value):
            return (
                None
                if value is None
                else [type(value).__module__, type(value).__qualname__, str(value)]
            )

        return [
            "error",
            type(exc).__module__,
            type(exc).__qualname__,
            str(exc),
            cause(exc.__cause__),
            cause(exc.__context__),
            exc.__suppress_context__,
            events,
        ]


def table_cases():
    import kerykeion.charts.utils as u

    values = []
    for fn in (u.draw_main_house_grid, u.draw_secondary_house_grid):
        for positions in (
            [],
            [1.5],
            list(range(12)),
            [float("nan")],
            [float("inf")],
            [1e25],
        ):
            houses = [{"sign": "Ari", "position": position} for position in positions]
            values.append(
                envelope(
                    lambda fn=fn, houses=houses: fn(houses, "C<&>", "ink<&>", -3, 7), []
                )
            )
    for fn in (u.draw_main_house_grid, u.draw_secondary_house_grid):
        events = []

        class Point:
            def __getitem__(self, key, events=events):
                events.append(["item", key])
                return {"sign": "Custom<&>", "position": 12.5}[key]

        class Ink:
            def __format__(self, spec, events=events):
                events.append(["format", spec])
                return "current ink"

        def escape(value, events=events):
            events.append(["escape", value])
            return "escaped"

        def degree(value, events=events):
            events.append(["degree", value])
            return "degree"

        with (
            patch.object(u, "escape_svg_text", escape),
            patch.object(u, "convert_decimal_to_degree_string", degree),
        ):
            values.append(
                envelope(lambda fn=fn: fn([Point()], "label", Ink(), 5, 6), events)
            )
    return values


def helper_cases():
    import kerykeion.charts.drawer as d

    values = []
    for main in (True, False):
        for sector in (None, 0.0):
            for fail in (False, True):
                events = []
                receiver = object.__new__(d.ChartDrawer)
                receiver.available_kerykeion_celestial_points = [
                    SimpleNamespace(gauquelin_sector=sector)
                ]
                receiver.chart_colors_settings = {"paper_0": "ink"}
                receiver._translate = lambda key, fallback, events=events: (
                    events.append(["translate", key, fallback]) or "cusp"
                )
                receiver._main_house_grid_x = lambda events=events: (
                    events.append(["main origin"]) or 700
                )
                receiver._secondary_house_grid_x = lambda events=events: (
                    events.append(["secondary origin"]) or 1000
                )

                def table(events=events, fail=fail, **kwargs):
                    events.append(["table", list(kwargs)])
                    if fail:
                        raise LookupError("current house table")
                    return "table"

                data = {"before": "retained"}
                houses = []
                with (
                    patch.object(d, "draw_main_house_grid", table),
                    patch.object(d, "draw_secondary_house_grid", table),
                ):
                    name = (
                        "_setup_main_houses_grid"
                        if main
                        else "_setup_secondary_houses_grid"
                    )
                    result = envelope(
                        lambda receiver=receiver, name=name, data=data, houses=houses: (
                            getattr(receiver, name)(data, houses)
                        ),
                        events,
                    )
                values.append([main, sector, fail, result, data])
    return values


def origin_cases():
    import kerykeion.charts.drawer as d

    values = []
    for main in (True, False):
        for shift in (0, -50, 10**30):
            events = []
            receiver = object.__new__(d.ChartDrawer)
            receiver._MAIN_HOUSES_GRID_X = 750
            receiver._SECONDARY_HOUSES_GRID_X = 1015
            receiver._MAIN_PLANET_GRID_X = 645
            receiver._SECONDARY_PLANET_GRID_X = 910
            receiver._grid_x_shift = shift
            receiver.available_kerykeion_celestial_points = []
            receiver.second_subject_celestial_points = []
            receiver._planet_grid_right_edge = lambda points, events=events: (
                events.append(["point edge", points]) or 90.5
            )
            receiver._house_grid_left_extent = lambda events=events: (
                events.append(["label edge"]) or 20.5
            )
            fn = (
                receiver._main_house_grid_x
                if main
                else receiver._secondary_house_grid_x
            )
            values.append(envelope(fn, events))
    for show in (False, True):
        receiver = object.__new__(d.ChartDrawer)
        receiver.show_out_of_bounds = show
        points = [
            SimpleNamespace(is_out_of_bounds=None),
            SimpleNamespace(is_out_of_bounds=True),
        ]
        values.append(
            envelope(
                lambda receiver=receiver, points=points: (
                    receiver._planet_grid_right_edge(points)
                ),
                [],
            )
        )
    receiver = object.__new__(d.ChartDrawer)
    receiver._translate = lambda key, fallback: "Localized<&>"
    values.append(envelope(receiver._house_grid_left_extent, []))
    return values


def lifetime_cases():
    import kerykeion.charts.utils as u

    results = []
    for function in (u.draw_main_house_grid, u.draw_secondary_house_grid):
        events = []
        refs = []

        class Index:
            def __init__(self, index):
                self.index = index

            def __lt__(self, value):
                return False

            def __add__(self, value):
                return self.index + value

            def __del__(self, events=events):
                events.append(["release index", self.index])

        class House:
            def __init__(self, index):
                self.index = index

            def __getitem__(self, key):
                return {"sign": "Ari", "position": 1.5}[key]

            def __del__(self, events=events):
                events.append(["release house", self.index])

        class Number:
            def __init__(self, index):
                self.index = index

            def __format__(self, spec):
                return "number"

            def __del__(self, events=events):
                events.append(["release number", self.index])

        class Rows:
            count = 0

            def __iter__(self):
                return self

            def __next__(
                self, events=events, refs=refs, index_type=Index, house_type=House
            ):
                events.append(
                    ["next", [[ref() is not None for ref in row] for row in refs]]
                )
                if self.count == 2:
                    raise StopIteration
                index, house = index_type(self.count), house_type(self.count)
                refs.append([weakref.ref(index), weakref.ref(house)])
                self.count += 1
                return index, house

        def number(value, refs=refs, number_type=Number):
            obj = number_type(value - 1)
            refs[-1].append(weakref.ref(obj))
            return obj

        with (
            patch.object(u, "enumerate", lambda _: Rows(), create=True),
            patch.object(u, "str", number, create=True),
            patch.object(u, "escape_svg_text", lambda _: "Cusp"),
            patch.object(u, "convert_decimal_to_degree_string", lambda _: "degree"),
        ):
            results.append(envelope(lambda function=function: function([]), events))
    return results


def point_helper_cases():
    import kerykeion.charts.utils as u

    values = []
    for name in (
        "Sun",
        "Nordknoten (T)",
        "北交點中文名称 (M)",
        "Long name (a b) ",
        "Long (four)",
        "",
    ):
        for width in (56.0, 10.0, -1.0):
            values.append(
                envelope(
                    lambda name=name, width=width: u.abbreviate_point_name(name, width),
                    [],
                )
            )
    for fn, thresholds in (
        (u._planet_grid_layout_position, None),
        (u._gauquelin_grid_layout_position, (18, 36, 54)),
    ):
        for index, width in (
            (0, None),
            (-1, -20),
            (25, 125),
            (60, -125),
            (10**30, 10**25),
        ):
            values.append(
                envelope(
                    lambda fn=fn, index=index, width=width, thresholds=thresholds: fn(
                        index, thresholds, width
                    ),
                    [],
                )
            )
        values.append(envelope(lambda fn=fn: fn(0, (1, 2), 125), []))
    for flag in (None, False, True):
        values.append(
            envelope(
                lambda flag=flag: u.out_of_bounds_badge_svg(
                    SimpleNamespace(is_out_of_bounds=flag), "raw<&>"
                ),
                [],
            )
        )
    return values


def point_table_cases():
    import runpy

    import kerykeion.charts.drawer as d
    import kerykeion.charts.utils as u

    fixture = runpy.run_path(
        str(Path(__file__).with_name("test_native_chart_drawer.py"))
    )
    receiver = d.ChartDrawer(fixture["full_chart"](), auto_size=False)
    language = receiver._language_model.celestial_points
    values = []
    for kind in (
        "Natal",
        "Composite",
        "Transit",
        "Synastry",
        "SingleReturnChart",
        "DualReturnChart",
        "Progression",
    ):
        for secondary in (False, True):
            points = [
                fixture["point"]("Sun", 1.5),
                fixture["point"]("Unknown_Name", 29.5),
            ]
            points[0].is_out_of_bounds = True
            points[1].retrograde = True
            fn = u.draw_secondary_planet_grid if secondary else u.draw_main_planet_grid
            values.append(
                envelope(
                    lambda fn=fn, kind=kind, points=points: fn(
                        "Points<&>",
                        "Name<&>",
                        points,
                        kind,
                        language,
                        show_out_of_bounds=True,
                    ),
                    [],
                )
            )
    for count in (0, 1, 16, 17, 24, 25, 37):
        for show in (False, True):
            points = [fixture["point"]("Unknown_Long_Name", 1.5) for _ in range(count)]
            for index, point in enumerate(points):
                point.gauquelin_sector = 36.0 if index % 2 else 2.25
                point.declination = -12.3456
                point.is_out_of_bounds = True
            values.append(
                envelope(
                    lambda points=points, show=show: u.draw_gauquelin_unified_grid(
                        points,
                        celestial_point_language=language,
                        show_out_of_bounds=show,
                    ),
                    [],
                )
            )
    for field in ("position", "declination", "gauquelin_sector"):
        for bad in (float("nan"), float("inf"), 1e25):
            point = fixture["point"]("Sun", 1.5)
            point.gauquelin_sector = 1.25
            setattr(point, field, bad)
            values.append(
                envelope(lambda point=point: u.draw_gauquelin_unified_grid([point]), [])
            )
    events = []
    points = [fixture["point"]("Sun", 1.5)]

    def label(name, language):
        events.append(["label", name])
        return "current"

    def glyph(name):
        events.append(["glyph", name])
        return "glyph"

    def degree(value):
        events.append(["degree", value])
        return "degree"

    with (
        patch.object(u, "_grid_point_label", label),
        patch.object(u, "_resolve_point_glyph_id", glyph),
        patch.object(u, "convert_decimal_to_degree_string", degree),
    ):
        values.append(
            envelope(
                lambda: u.draw_main_planet_grid("T", "N", points, "Transit", language),
                events,
            )
        )
    return values


def default_helper_cases():
    import runpy

    import kerykeion.charts.drawer as d
    import kerykeion.charts.utils as u
    from kerykeion.utilities.core import get_houses_list

    fixture = runpy.run_path(
        str(Path(__file__).with_name("test_native_chart_drawer.py"))
    )
    values = []
    for gauquelin in (False, True):
        receiver = d.ChartDrawer(fixture["full_chart"](), auto_size=False)
        if gauquelin:
            receiver.available_kerykeion_celestial_points[0].gauquelin_sector = 1.25
        houses = get_houses_list(receiver.first_obj)
        data = {"before": "retained"}
        calls = [
            lambda receiver=receiver, data=data, houses=houses: (
                receiver._setup_main_houses_grid(data, houses)
            ),
            lambda receiver=receiver, data=data, houses=houses: (
                receiver._setup_secondary_houses_grid(data, houses)
            ),
            lambda receiver=receiver, data=data: receiver._setup_main_planet_grid(
                data, "Manual", "Points"
            ),
        ]
        for call in calls:
            values.append([envelope(call, []), data.copy()])
    # Same current helper can fail after prior stage writes, without projection.
    for fail in (False, True):
        receiver = d.ChartDrawer(fixture["full_chart"](), auto_size=False)
        receiver.available_kerykeion_celestial_points[0].gauquelin_sector = 1.25
        events = []

        def table(events=events, fail=fail, **kwargs):
            events.append(list(kwargs))
            if fail:
                raise LookupError("supplied Gauquelin table")
            return "current table"

        data = {"before": "retained"}
        with patch.object(u, "draw_gauquelin_unified_grid", table):
            values.append(
                [
                    envelope(
                        lambda receiver=receiver, data=data: (
                            receiver._setup_main_planet_grid(data, "Name", "Title")
                        ),
                        events,
                    ),
                    data,
                ]
            )
    return values


class NativeDrawerSideTables(unittest.TestCase):
    def compare_source(self, name):
        root = Path(__file__).resolve().parents[2]
        sys.path.insert(0, str(root))
        from tools.rust_core.differential import run_children

        source = oracle_source()
        verify_oracle_source(source)
        script = "import sys,runpy,json;sys.path.insert(0,sys.argv[1]);n=runpy.run_path(sys.argv[2]);print(json.dumps(n[sys.argv[3]](),ensure_ascii=True))"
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
                    name,
                ],
                "candidate": [
                    sys.executable,
                    "-B",
                    "-c",
                    script,
                    str(candidate_root()),
                    str(Path(__file__).resolve()),
                    name,
                ],
            },
            env,
            parallel=True,
        )
        old, new = [json.loads(outputs[key]) for key in ("source", "candidate")]
        for index, pair in enumerate(zip(old, new, strict=True)):
            with self.subTest(case=index):
                self.assertEqual(*pair)
        return old

    def test_current_house_fields_helpers_format_order_and_degree_errors(self):
        self.assertEqual(len(self.compare_source("table_cases")), 14)

    def test_actual_house_helper_gate_partial_writes_and_current_aliases(self):
        self.assertEqual(len(self.compare_source("helper_cases")), 8)

    def test_current_origins_and_badge_gates_keep_raw_numeric_values(self):
        self.assertEqual(len(self.compare_source("origin_cases")), 9)

    def test_house_loop_retains_current_locals_until_next_and_releases_at_return(self):
        values = self.compare_source("lifetime_cases")
        self.assertEqual(len(values), 2)
        self.assertTrue(all(value[0] == "return" for value in values))

    def test_point_label_layout_and_badge_current_raw_primitives(self):
        self.assertEqual(len(self.compare_source("point_helper_cases")), 33)

    def test_planet_and_gauquelin_tables_use_shared_current_helpers(self):
        self.assertEqual(len(self.compare_source("point_table_cases")), 38)

    def test_actual_default_house_and_main_planet_stages_have_no_document_seam(self):
        values = self.compare_source("default_helper_cases")
        self.assertEqual(len(values), 8)
        self.assertTrue(all(value[0][0] == "return" for value in values[:6]))

    def test_original_signatures_docs_and_direct_native_consumed_delegates(self):
        import inspect

        import kerykeion.charts.drawer as d
        import kerykeion.charts.utils as u

        root = Path(__file__).resolve().parents[2]
        paths = {
            u: (
                "utils.py",
                (
                    "draw_main_house_grid",
                    "draw_secondary_house_grid",
                    "draw_main_planet_grid",
                    "draw_secondary_planet_grid",
                    "draw_gauquelin_unified_grid",
                    "_grid_point_label",
                    "abbreviate_point_name",
                    "_planet_grid_layout_position",
                    "_gauquelin_grid_layout_position",
                    "out_of_bounds_badge_svg",
                ),
            ),
            d: (
                "drawer.py",
                (
                    "_setup_main_houses_grid",
                    "_setup_secondary_houses_grid",
                    "_setup_main_planet_grid",
                    "_planet_grid_right_edge",
                    "_house_grid_left_extent",
                    "_main_house_grid_x",
                    "_secondary_house_grid_x",
                ),
            ),
        }
        for module, (filename, names) in paths.items():
            old_tree = ast.parse(
                (
                    oracle_source() / "kerykeion/charts" / filename
                ).read_text()
            )
            new_tree = ast.parse(Path(module.__file__).read_text())
            if module is d:
                old_tree = next(
                    node
                    for node in old_tree.body
                    if isinstance(node, ast.ClassDef) and node.name == "ChartDrawer"
                )
                new_tree = next(
                    node
                    for node in new_tree.body
                    if isinstance(node, ast.ClassDef) and node.name == "ChartDrawer"
                )
            for name in names:
                with self.subTest(name=name):
                    old = next(
                        node
                        for node in old_tree.body
                        if isinstance(node, ast.FunctionDef) and node.name == name
                    )
                    new = next(
                        node
                        for node in new_tree.body
                        if isinstance(node, ast.FunctionDef) and node.name == name
                    )
                    self.assertEqual(ast.dump(old.args), ast.dump(new.args))
                    self.assertEqual(ast.get_docstring(old), ast.get_docstring(new))
                    body = new.body[1:]
                    self.assertEqual(len(body), 1)
                    self.assertIsInstance(body[0], ast.Return)
                    self.assertEqual(
                        ast.unparse(body[0].value.func), "_native.drawer_operation"
                    )
                    function = (
                        getattr(d.ChartDrawer, name)
                        if module is d
                        else getattr(u, name)
                    )
                    args = [
                        object()
                        for parameter in inspect.signature(function).parameters.values()
                        if parameter.default is inspect.Parameter.empty
                    ]
                    marker = RuntimeError("native side table sentinel")
                    with (
                        patch.object(
                            module._native, "drawer_operation", side_effect=marker
                        ),
                        self.assertRaises(RuntimeError) as raised,
                    ):
                        function(*args)
                    self.assertIs(raised.exception, marker)

    def test_source_grid_positions_frozen_fields_literals_and_class_bindings(self):
        import dataclasses

        import kerykeion.charts.drawer as d

        root = Path(__file__).resolve().parents[2]
        old = ast.parse(
            (
                oracle_source() / "kerykeion/charts/drawer.py"
            ).read_text()
        )
        new = ast.parse(Path(d.__file__).read_text())
        for name in ("GridPositionsConfig",):
            old_class = next(
                node
                for node in old.body
                if isinstance(node, ast.ClassDef) and node.name == name
            )
            new_class = next(
                node
                for node in new.body
                if isinstance(node, ast.ClassDef) and node.name == name
            )
            self.assertEqual(ast.dump(old_class), ast.dump(new_class))
        self.assertTrue(d.GridPositionsConfig.__dataclass_params__.frozen)
        self.assertEqual(len(dataclasses.fields(d.GridPositionsConfig)), 9)
        for name, field in (
            ("_MAIN_PLANET_GRID_X", "main_planet_x"),
            ("_MAIN_HOUSES_GRID_X", "main_houses_x"),
            ("_SECONDARY_PLANET_GRID_X", "secondary_planet_x"),
            ("_SECONDARY_HOUSES_GRID_X", "secondary_houses_x"),
        ):
            self.assertEqual(
                getattr(d.ChartDrawer, name), getattr(d.DEFAULT_GRID_POSITIONS, field)
            )


if __name__ == "__main__":
    unittest.main()
