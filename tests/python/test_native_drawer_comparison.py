"""Public house/cusp grids and renderer stages over declared application models.

Source/candidate results remain in isolated memory. These checks cover public
geometry, ordering and application errors, not private helpers or Python object
protocols. No astronomical values are calculated or persisted.
"""

import ast
import inspect
import json
import os
import runpy
import sys
import textwrap
from pathlib import Path
from unittest import TestCase, main

from kerykeion.charts import drawer as d
from kerykeion.charts import utils as u
from kerykeion.schemas import models as m
from kerykeion.schemas.settings_models import KerykeionLanguageModel
from kerykeion.settings import load_language_pair
if __name__ != "<run_path>":
    from oracle_inputs import candidate_root, oracle_python, oracle_source, verify_oracle_source


def envelope(call):
    try:
        return ["return", call()]
    except Exception as error:  # noqa: BLE001 -- public error class/message
        return ["error", type(error).__name__, str(error)]


def comparison_model():
    def point(name, owner, projected):
        return m.PointInHouseModel(
            point_name=name,
            point_degree=0.0,
            point_sign="Ari",
            point_owner_name="First",
            point_owner_house_number=owner,
            point_owner_house_name=None if owner is None else f"House {owner}",
            projected_house_number=projected,
            projected_house_name=f"House {projected}",
            projected_house_owner_name="Second",
        )

    # Preserve duplicate order and the declared optional/zero owner numbers.
    points = [point("Sun", None, 7), point("Sun", 9, 2), point("Moon", 0, 12)]
    cusps = [
        point("First_House", 1, 3),
        point("Second_House", None, 8),
        point("Third_House", 0, 12),
    ]
    return m.HouseComparisonModel(
        first_subject_name="First",
        second_subject_name="Second",
        first_points_in_second_houses=points,
        second_points_in_first_houses=points[::-1],
        first_cusps_in_second_houses=cusps,
        second_cusps_in_first_houses=cusps[::-1],
    )


def utility_cases():
    language, _ = load_language_pair("EN")
    language = KerykeionLanguageModel(**language).celestial_points
    comparison = comparison_model()
    values = []
    for owner in (1, 2, 0):
        for function in (
            u.draw_house_comparison_grid,
            u.draw_single_house_comparison_grid,
        ):
            values.append(
                envelope(
                    lambda owner=owner, function=function: function(
                        comparison,
                        language,
                        ["Sun", "Moon"],
                        points_owner_subject_number=owner,
                        house_position_comparison_label="A<&>",
                        return_point_label="名字",
                        x_position=-15,
                        y_position=3,
                    )
                )
            )
        for function in (
            u.draw_cusp_comparison_grid,
            u.draw_single_cusp_comparison_grid,
        ):
            for label in ("Owner Cusp", "", "   ", "A\x1cB"):
                values.append(
                    envelope(
                        lambda owner=owner, function=function, label=label: function(
                            comparison,
                            language,
                            cusps_owner_subject_number=owner,
                            owner_cusp_label=label,
                        )
                    )
                )
    comparison.first_cusps_in_second_houses = []
    values.append(
        envelope(
            lambda: u.draw_cusp_comparison_grid(
                comparison, language, owner_cusp_label="   "
            )
        )
    )
    return values


def chart_cases():
    fixture = runpy.run_path(
        str(Path(__file__).with_name("test_native_chart_drawer.py"))
    )
    first = fixture["full_chart"]().subject
    second = first.model_copy(update={"name": "Second"})
    returned = m.PlanetReturnModel.model_construct(
        **first.__dict__, return_type="Solar"
    )
    for kind in ("Transit", "Progression", "Synastry", "DualReturnChart"):
        yield kind, fixture["chart"](
            True,
            chart_type=kind,
            first_subject=first,
            second_subject=returned if kind == "DualReturnChart" else second,
        )


def enabled_stage_cases():
    values = []
    for kind, chart in chart_cases():
        for house, cusp in ((True, False), (False, True), (True, True)):
            drawer = d.ChartDrawer(
                chart,
                auto_size=False,
                show_house_position_comparison=house,
                show_cusp_position_comparison=cusp,
            )
            data = {"before": "retained"}
            renderer = d.get_chart_renderer(drawer.chart_type, drawer)
            result = envelope(
                lambda renderer=renderer, data=data: renderer.setup_house_comparison(data)
            )
            values.append([kind, house, cusp, result, data])
    return values


def disabled_stage_cases():
    values = []
    for kind, chart in chart_cases():
        drawer = d.ChartDrawer(
            chart,
            auto_size=False,
            show_house_position_comparison=False,
            show_cusp_position_comparison=False,
        )
        data = {"before": "retained"}
        renderer = d.get_chart_renderer(drawer.chart_type, drawer)
        result = envelope(
            lambda renderer=renderer, data=data: renderer.setup_house_comparison(data)
        )
        values.append([kind, result, data])
    return values


def cusp_label_cases():
    values = []
    for kind, chart in chart_cases():
        if kind in ("Transit", "Progression"):
            drawer = d.ChartDrawer(chart)
            renderer = d.get_chart_renderer(drawer.chart_type, drawer)
            values.append([kind, envelope(renderer.get_comparison_cusp_label)])
    return values


class NativeDrawerComparison(TestCase):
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
        result = run_children(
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
        old, new = [json.loads(result[key]) for key in ("source", "candidate")]
        for index, pair in enumerate(zip(old, new, strict=True)):
            with self.subTest(case=index):
                self.assertEqual(*pair)
        return old

    def test_public_disabled_comparison_options(self):
        old = self.compare_source("disabled_stage_cases")
        self.assertEqual(len(old), 4)
        self.assertTrue(all(value[1] == ["return", None] for value in old))

    def test_public_cusp_labels_use_declared_drawers(self):
        old = self.compare_source("cusp_label_cases")
        self.assertEqual(len(old), 2)
        self.assertTrue(
            all(value[1][0] == "return" and isinstance(value[1][1], str) for value in old)
        )

    def test_source_public_tables_labels_order_and_checked_indexes(self):
        old = self.compare_source("utility_cases")
        self.assertEqual(len(old), 31)

    def test_actual_enabled_default_house_and_cusp_stages(self):
        old = self.compare_source("enabled_stage_cases")
        self.assertEqual(len(old), 12)
        self.assertTrue(all(value[3][0] == "return" for value in old))

    def test_public_declarations_match_source(self):
        source = oracle_source() / "kerykeion/charts"
        selected = {
            "TransitChartRenderer": {"setup_house_comparison"},
            "SynastryChartRenderer": {"setup_house_comparison"},
            "DualReturnChartRenderer": {"setup_house_comparison"},
        }
        targets = []
        for cls in ast.parse((source / "drawer.py").read_text()).body:
            if isinstance(cls, ast.ClassDef) and cls.name in selected:
                targets.extend(
                    (node, getattr(getattr(d, cls.name), node.name))
                    for node in cls.body
                    if isinstance(node, ast.FunctionDef)
                    and node.name in selected[cls.name]
                )
        names = {
            "draw_house_comparison_grid",
            "draw_single_house_comparison_grid",
            "draw_cusp_comparison_grid",
            "draw_single_cusp_comparison_grid",
        }
        targets.extend(
            (node, getattr(u, node.name))
            for node in ast.parse((source / "utils.py").read_text()).body
            if isinstance(node, ast.FunctionDef) and node.name in names
        )
        self.assertEqual(len(targets), 7)
        for old, function in targets:
            with self.subTest(name=function.__name__):
                current = ast.parse(textwrap.dedent(inspect.getsource(function))).body[0]
                self.assertEqual(ast.dump(old.args), ast.dump(current.args))
                self.assertEqual(ast.get_docstring(old), ast.get_docstring(current))


if __name__ == "__main__":
    main()
