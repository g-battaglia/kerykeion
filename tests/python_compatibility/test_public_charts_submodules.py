"""Installed public charts-rendering submodule checks, not full Python 1:1 acceptance.

Checks the canonical charts helpers (``draw_modern``, ``draw_planets``,
``glyph_ink_metrics``, ``svg_metadata``) plus XML templates/CSS themes ship
with Source declarations and native delegate lineage inside the installed wheel: module presence (absent
before this slice), key-symbol surface, backend-free behavior and exact data
bytes via SHA-256. No engine import, no network, no rendering.
"""

import ast
import copy
import hashlib
import subprocess
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace

from compatibility_paths import SOURCE_REPOSITORY
import kerykeion  # noqa: E402

PACKAGE_DIR = Path(kerykeion.__file__).parent
CHARTS_DIR = PACKAGE_DIR / "charts"

PIN_SHA256 = {
    "draw_modern.py": "9d0e641caa15b00cb0d66a8d1fc50efb6c3086288da2ce9f6223488c139e9688",
    "draw_planets.py": "b350b9ca31aafadb3694b7e875c2aff29b404c1aa54e6bc9a3e6e034e9ae1112",
    "glyph_ink_metrics.py": "5012610485ccd79618676906a7051b3da89d27238dbda6fcde572360812dacab",
    "svg_metadata.py": "0a3285e5d992b8041de7d97e0b56a7b3a5d2fd0456e519e8f4d8c9d4fefb8243",
    "templates/aspect_grid_only.xml": "74f061236f78480169a66665e03039cc39f88a52a62aef81f45c9bb042d4dba1",
    "templates/chart.xml": "6420f107562c11964555c1bd8bd4e3a547200e919f118030c7dafffea48c3fe8",
    "templates/modern_wheel.xml": "f0a9ebf209d133e1036b47947303398aa4b88836016fecc803ab485588ce07f5",
    "templates/wheel_only.xml": "61f2a838d95e2908271d48383a12e075e6448780ddd88a5fb8b1274b3c16b50d",
    "themes/black-and-white.css": "94e75f04b2323f8d590def4261bea62f0ec900ed82815035cdd606e9103b8649",
    "themes/classic.css": "d1e8a69cd1cfd67f84cba3da8d19874b92ffeb42cf4ea350fa21ddade911c6ae",
    "themes/dark.css": "ea295623908552dfa2470694e9c9d2b288f3a343f603ae3c88ab5cac676c1a51",
}


_NATIVE_ROUTES = {
    'draw_modern.py': {
        'motion_marker': 'chart_motion_marker',
        'draw_modern_horoscope': 'chart_modern_single',
        'draw_modern_dual_horoscope': 'chart_modern_dual',
    },
    'draw_planets.py': {
        'draw_planets': 'chart_draw_planets',
    },
    'svg_metadata.py': {
        'point_state_attributes': 'svg_point_state',
        'parse_chart_points': 'svg_metadata_points',
        'parse_indicators': 'svg_metadata_indicators',
    },
}


class PublicChartsSubmodulesTests(unittest.TestCase):
    """Charts helpers and rendering data as installed wheel content."""

    def test_utils_public_declarations_are_typed_delegates(self):
        source = subprocess.check_output([
            "git", "-C", SOURCE_REPOSITORY, "show",
            "f7608a1dee404afc16a440e4bf565eeeec46bcbd:kerykeion/charts/utils.py",
        ])
        original = ast.parse(source)
        current = ast.parse((CHARTS_DIR / "utils.py").read_text())
        old = {node.name: node for node in original.body
               if isinstance(node, ast.FunctionDef) and not node.name.startswith("_")}
        new = {node.name: node for node in current.body if isinstance(node, ast.FunctionDef)}
        self.assertEqual(set(new), set(old))
        for name, node in old.items():
            other = new[name]
            expected_args = copy.deepcopy(node.args)
            # The public default is still 56.0; its removed private alias is
            # no longer executable package state.
            if name == "abbreviate_point_name":
                expected_args.defaults[0] = ast.Constant(56.0)
            self.assertEqual(ast.dump(other.args), ast.dump(expected_args), name)
            self.assertEqual(ast.dump(other.returns), ast.dump(node.returns), name)
            self.assertEqual(ast.get_docstring(other, clean=False),
                             ast.get_docstring(node, clean=False), name)
            body = other.body[1:] if ast.get_docstring(other) is not None else other.body
            self.assertEqual(len(body), 1, name)
            self.assertIsInstance(body[0], ast.Return, name)
            call = body[0].value
            self.assertIsInstance(call, ast.Call, name)
            self.assertIsInstance(call.func, ast.Attribute, name)
            self.assertEqual(ast.dump(call.func.value), ast.dump(ast.Name("_native", ast.Load())), name)
            self.assertFalse(call.args, name)
            self.assertTrue(all(isinstance(arg.value, ast.Name) for arg in call.keywords), name)
            expected = [arg.arg for arg in (*node.args.posonlyargs, *node.args.args,
                                            *node.args.kwonlyargs)]
            if name in ("calculate_element_points", "calculate_quality_points",
                        "calculate_synastry_element_points", "calculate_synastry_quality_points"):
                expected.append("DEFAULT_WEIGHTED_POINT_WEIGHTS")
            parameter_names = {
                "datetime_offset": "offset",
                "north_label": "positive_label",
                "south_label": "negative_label",
                "east_label": "positive_label",
                "west_label": "negative_label",
                "radius": "r" if name == "draw_third_circle" else "radius",
                "degrees_between_sun_and_moon": "elongation",
                "DEFAULT_WEIGHTED_POINT_WEIGHTS": "default_weights",
            }
            if "DEFAULT_WEIGHTED_POINT_WEIGHTS" in expected:
                parameter_names["planets_settings"] = "_planets_settings"
            self.assertEqual([(arg.arg, arg.value.id) for arg in call.keywords],
                             [(parameter_names.get(value, value), value) for value in expected], name)

    def test_modules_importable(self):
        import kerykeion.charts.draw_modern as draw_modern
        import kerykeion.charts.draw_planets as draw_planets
        import kerykeion.charts.glyph_ink_metrics as glyph_ink_metrics
        import kerykeion.charts.svg_metadata as svg_metadata

        for module in (draw_modern, draw_planets, glyph_ink_metrics, svg_metadata):
            self.assertTrue(module.__name__.startswith("kerykeion.charts."))

    def test_key_symbol_surface(self):
        from kerykeion.charts import svg_metadata
        from kerykeion.charts import draw_planets
        from kerykeion.charts import draw_modern
        from kerykeion.charts import glyph_ink_metrics

        self.assertTrue(callable(svg_metadata.point_state_attributes))
        self.assertTrue(callable(svg_metadata.parse_chart_points))
        self.assertTrue(callable(svg_metadata.parse_indicators))
        self.assertTrue(callable(draw_planets.draw_planets))
        self.assertTrue(callable(draw_modern.motion_marker))
        self.assertIsInstance(glyph_ink_metrics.TEXT_INK_REFERENCE_FONT_SIZE, float)

    def test_svg_metadata_backend_free(self):
        from kerykeion.charts.svg_metadata import (
            parse_chart_points,
            parse_indicators,
            point_state_attributes,
        )

        self.assertEqual(point_state_attributes(SimpleNamespace()), "")
        attrs = point_state_attributes(
            SimpleNamespace(speed=1.5, declination=-12.25, is_out_of_bounds=True)
        )
        self.assertIn('kr:speed="1.5"', attrs)
        self.assertIn('kr:oob="true"', attrs)
        # The boundary preserves an actual error from ordinary text conversion.
        failure = ValueError("owned near-point string failure")
        cause = KeyError("owned near-point cause")
        failure.add_note("owned near-point note")

        class NearPoint:
            def __str__(self):
                raise failure from cause

        with self.assertRaises(ValueError) as caught:
            point_state_attributes(SimpleNamespace(near_point=NearPoint()))
        self.assertIs(caught.exception, failure)
        self.assertIs(failure.__cause__, cause)
        self.assertEqual(failure.__notes__, ["owned near-point note"])

        self.assertEqual(parse_chart_points("<svg></svg>"), [])
        self.assertEqual(parse_indicators("<svg></svg>"), [])
        self.assertNotIn("swisseph", sys.modules)


    def test_data_files_present_with_pin_bytes(self):
        for rel, sha in PIN_SHA256.items():
            if not rel.startswith("templates/") and not rel.startswith("themes/"):
                continue
            data = (CHARTS_DIR / rel).read_bytes()
            self.assertGreater(len(data), 0, f"{rel} must not be empty")
            self.assertEqual(hashlib.sha256(data).hexdigest(), sha, f"{rel} drifted from pin")

    def test_module_files_match_pin_bytes(self):
        for rel, sha in PIN_SHA256.items():
            if rel.startswith("templates/") or rel.startswith("themes/"):
                continue
            source = subprocess.check_output([
                "git", "-C", SOURCE_REPOSITORY, "show",
                "f7608a1dee404afc16a440e4bf565eeeec46bcbd:kerykeion/charts/" + rel,
            ])
            self.assertEqual(hashlib.sha256(source).hexdigest(), sha, rel + " Source integrity")
            data = (CHARTS_DIR / rel).read_bytes()
            if rel == "glyph_ink_metrics.py":
                # Measured glyph/font data are unchanged, rather than algorithm replacements.
                self.assertEqual(hashlib.sha256(data).hexdigest(), sha, rel)
                continue
            original, current = ast.parse(source), ast.parse(data)
            old = {node.name: node for node in original.body if isinstance(node, ast.FunctionDef) and not node.name.startswith("_")}
            new = {node.name: node for node in current.body if isinstance(node, ast.FunctionDef) and not node.name.startswith("_")}
            self.assertEqual(set(old), set(new), rel)
            self.assertEqual(set(new), {name for name in _NATIVE_ROUTES[rel] if not name.startswith("_")}, rel)
            for name, node in old.items():
                other = new[name]
                self.assertEqual(ast.dump(node.args), ast.dump(other.args), name)
                self.assertEqual(ast.dump(node.returns) if node.returns else None,
                                 ast.dump(other.returns) if other.returns else None, name)
                self.assertEqual([ast.dump(value) for value in node.decorator_list],
                                 [ast.dump(value) for value in other.decorator_list], name)
                self.assertEqual(ast.get_docstring(node, clean=False),
                                 ast.get_docstring(other, clean=False), name)
                route = _NATIVE_ROUTES[rel][name]
                names = [arg.arg for arg in (*node.args.posonlyargs, *node.args.args, *node.args.kwonlyargs)]
                operands = ", ".join(f"{name}={name}" for name in names)
                call = f"return _native.{route}({operands})"
                expected = ast.parse(call).body
                body = other.body[1:] if ast.get_docstring(other) is not None else other.body
                self.assertEqual([ast.dump(value) for value in body],
                                 [ast.dump(value) for value in expected], rel + ":" + name)
            class Declarations(ast.NodeTransformer):
                def visit_FunctionDef(self, node):
                    node = copy.deepcopy(node)
                    node.body = [ast.Pass()]
                    return node
            def classes(tree):
                return [ast.dump(Declarations().visit(node)) for node in tree.body
                        if isinstance(node, ast.ClassDef)]
            self.assertEqual(classes(original), classes(current), rel)
            def constants(tree):
                return {ast.unparse(node.targets[0] if isinstance(node, ast.Assign) else node.target): node
                        for node in tree.body if isinstance(node, (ast.Assign, ast.AnnAssign))}
            # Private declaration storage was inlined into the public data
            # table. Its values are compared through the public
            # snapshot; no private initializer or runtime logger is an API.
            initializers = {"CUSP_STAGGER_SCALE", "CUSP_LANE_OFFSET",
                "ZODIAC_OUTER_SCALE_MAP", "ZODIAC_INNER_SCALE_MAP",
                "GLYPH_SIZE_PROFILES"} if rel == "draw_modern.py" else set()
            current_constants = constants(current)
            for name, node in constants(original).items():
                if name.startswith("_") or name == "logger":
                    continue
                other = current_constants[name]
                if name in initializers:
                    self.assertIs(type(node), type(other), name)
                    if isinstance(node, ast.AnnAssign):
                        self.assertEqual(ast.dump(node.annotation), ast.dump(other.annotation), name)
                    # These are pure declarations, with no namespace access
                    # or native host dispatcher. Source values remain covered
                    # by modern_public_data in the differential group.
                    self.assertFalse(any(isinstance(part, ast.Name) and part.id.startswith("_")
                        for part in ast.walk(other.value)), name)
                    self.assertFalse(any(isinstance(part, (ast.ListComp, ast.DictComp,
                        ast.GeneratorExp)) for part in ast.walk(other.value)), name)
                else:
                    self.assertEqual(ast.dump(node), ast.dump(other), name)

    def test_charts_init_surface_unchanged(self):
        import kerykeion.charts as charts

        self.assertEqual(charts.__all__, ["ChartDrawer"])
        self.assertTrue(hasattr(charts, "ChartDrawer"))

    def test_charts_do_not_pull_swisseph_setup(self):
        # The Swiss data downloader is served (see test_public_swisseph_setup),
        # but the backend-free charts helpers must never pull it into the
        # runtime: importing them leaves both the downloader and any Swiss
        # engine out of sys.modules.
        import kerykeion.charts.draw_modern  # noqa: F401
        import kerykeion.charts.draw_planets  # noqa: F401
        import kerykeion.charts.glyph_ink_metrics  # noqa: F401
        import kerykeion.charts.svg_metadata  # noqa: F401

        self.assertNotIn("kerykeion.swisseph_setup", sys.modules)
        self.assertNotIn("swisseph", sys.modules)


if __name__ == "__main__":
    unittest.main()
