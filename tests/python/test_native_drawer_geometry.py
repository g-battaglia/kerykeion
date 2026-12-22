"""Public drawer model references, declarations and renderer extension checks."""

import ast
import inspect
import runpy
from pathlib import Path
from unittest import TestCase, main
from unittest.mock import patch

from kerykeion.charts import drawer as d
from kerykeion.schemas import models as m
from oracle_inputs import oracle_source


def fixtures():
    return runpy.run_path(str(Path(__file__).with_name("test_native_chart_drawer.py")))


class NativeDrawerGeometry(TestCase):
    def test_complete_offline_geometry_uses_borrowed_refs(self):
        value = fixtures()["full_chart"]()
        with patch.object(
            m.SingleChartDataModel, "model_dump", side_effect=AssertionError("snapshot")
        ):
            receiver = d.ChartDrawer(value)
        self.assertIs(receiver.aspects_list, value.aspects)
        self.assertIs(receiver.first_obj, value.subject)
        # Private eager allocation is not API; the public renderer factory owns this contract.
        renderer = d.get_chart_renderer(receiver.chart_type, receiver)
        self.assertIs(renderer.drawer, receiver)
        self.assertEqual(
            (receiver.width, receiver.height), (890, 550)
        )

    def test_public_configuration_declarations_are_unchanged(self):
        frozen_drawer = ast.parse((oracle_source() / "kerykeion/charts/drawer.py").read_text())
        current_drawer = ast.parse(inspect.getsource(d))
        for name in ("ChartDimensionsConfig", "CircleRadiiConfig"):
            original = next(
                node
                for node in frozen_drawer.body
                if isinstance(node, ast.ClassDef) and node.name == name
            )
            declaration = next(
                node
                for node in current_drawer.body
                if isinstance(node, ast.ClassDef) and node.name == name
            )
            self.assertEqual(ast.dump(original), ast.dump(declaration))

    def test_public_renderer_registry_extension(self):
        sentinel = object()
        with patch.dict(d.CHART_RENDERERS, {"Custom": lambda drawer: sentinel}):
            self.assertIs(d.get_chart_renderer("Custom", None), sentinel)
        with self.assertRaisesRegex(ValueError, "Unknown chart type: Absent"):
            d.get_chart_renderer("Absent", None)

if __name__ == "__main__":
    main()
