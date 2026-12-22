"""Borrowed classic point emission and wheel helpers, without provider data."""

import os
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from oracle_inputs import candidate_root, oracle_python, oracle_repository, oracle_source, verify_oracle_source
from test_native_drawer_side_tables import envelope


class RawPoint(SimpleNamespace):
    def __getitem__(self, key):
        return getattr(self, key)


def point(**values):
    fields = dict(name="Sun", house="First_House", sign="Ari", abs_pos=12.5,
                  position=12.5, point_type="AstrologicalPoint", retrograde=True,
                  motion_state="stationary_direct", speed=0.1256789,
                  declination=24.123456, is_out_of_bounds=True,
                  magnitude=-1.234, near_point="A<&>\"", orb=1.23456)
    fields.update(values)
    return RawPoint(**fields)


def emission_cases():
    import kerykeion.charts.draw_planets as d
    import kerykeion.charts.svg_metadata as m

    result = []
    for scale in (0.8, 1, 0, 0.0, -0.5):
        for retro in (True, 1, False, None):
            value = point(retrograde=retro)
            result.append(envelope(lambda: d._generate_point_svg(value, 3.0, -7.0, scale, "Sun", "0", None, True), []))
    for values in ({}, dict(motion_state=None, speed=None, declination=None, magnitude=None, near_point=None, orb=None, is_out_of_bounds=False), dict(speed=float("inf"), declination=float("nan"))):
        result.append(envelope(lambda: m.point_state_attributes(point(**values)), []))
    for motion in (True, False):
        for glyph in (None, "", "Custom<&>", False):
            value = point(point_type="House", motion_state=None)
            result.append(envelope(lambda: d._generate_point_svg(value, 3, 7, 1, "First_House", "", glyph, motion), []))
    for kind in ("Natal", "Composite", "Transit", "Progression", "Synastry", "SingleReturn", "DualReturn"):
        for alternate in (True, False):
            for external in (True, False):
                result.append(envelope(lambda: d._determine_point_radius(object(), kind, alternate, external), []))
    for left, value, adjustment in ((180.9, -1.5, .2), (-180.9, 1.5, -.2), (1e25, -1e25, 0), (float("nan"), 1, 0), (1, float("inf"), 0)):
        result.append(envelope(lambda: d._calculate_point_offset(left, value, adjustment), []))
    return result


def emission_effect_cases():
    import kerykeion.charts.draw_planets as d
    import kerykeion.charts.svg_metadata as m

    result = []
    for fail in (None, "state", "glyph", "round"):
        events = []
        class Point(RawPoint):
            def __getattribute__(self, key):
                if not key.startswith("__"):
                    events.append(["attr", key])
                return super().__getattribute__(key)
            def __getitem__(self, key):
                events.append(["item", key])
                return super().__getitem__(key)
        value = Point(**vars(point()))
        def state(value):
            events.append(["state"])
            if fail == "state":
                raise LookupError("state extension")
            return " current-state"
        def glyph(value):
            events.append(["glyph", value])
            if fail == "glyph":
                raise LookupError("glyph extension")
            return "current-glyph"
        def escape(value):
            events.append(["escape", value])
            return "escaped"
        with patch.object(d, "point_state_attributes", state), patch.object(d, "resolve_glyph_id", glyph), patch.object(d, "escape_svg_text", escape):
            result.append(envelope(lambda: d._generate_point_svg(value, 3, 7, .8, "Sun", "0", None, True), events))
        events = []
        def rounding(value, places):
            events.append(["round", value, places])
            if fail == "round":
                raise LookupError("round extension")
            return "current-round"
        with patch.object(m, "round", rounding, create=True), patch.object(m, "escape_svg_text", escape):
            result.append(envelope(lambda: m.point_state_attributes(value), events))
    return result


def collision_cases():
    import kerykeion.charts.draw_planets as d
    result=[]
    for positions in ([],[0.0],[0.0,1.0,180.0],[359.0,0.0,1.0],[0.0,0.0,0.0],[0.0,.5,1.0,1.5,2.0]):
        settings=[dict(name="Sun",label=f"p{i}") for i in range(len(positions))]
        pairs=sorted((position,index) for index,position in enumerate(positions))
        order=[index for _,index in pairs]
        values=[position for position,_ in pairs]
        result.append(envelope(lambda:d._calculate_planet_adjustments(positions,settings,order,values),[]))
        result.append(envelope(lambda:d._calculate_indicator_adjustments(positions,settings),[]))
        result.append(envelope(lambda:d._calculate_secondary_indicator_adjustments(positions,settings),[]))
    for first,position in ((0,0),(180,0),(0,180),(-300,40),(360,5),(12.5,-20.5)):
        result.append(envelope(lambda:d._calculate_text_rotation(first,position),[]))
    for kind,secondary in (("Transit",None),("Progression",None),("Natal",None),("Transit",[])):
        result.append(envelope(lambda:d._validate_dual_chart_inputs(kind,secondary),[]))
    for secondary in (False,True):
        for count in range(7):
            adjustments={index:0 for index in range(count)}
            call=d._apply_secondary_group_adjustments if secondary else d._apply_group_adjustments
            result.append([envelope(lambda:call(list(range(count)),adjustments),[]),adjustments])
    return result


class NativePlanetWheel(unittest.TestCase):
    def compare_source(self, name):
        import json
        from tools.rust_core.differential import run_children
        root = Path(__file__).resolve().parents[2]
        source = oracle_source()
        verify_oracle_source(source)
        script = "import sys,runpy,json;sys.path.insert(0,sys.argv[1]);sys.path.insert(1,sys.argv[2]);n=runpy.run_path(sys.argv[3]);print(json.dumps(n[sys.argv[4]](),ensure_ascii=True))"
        env = dict(os.environ)
        env.pop("PYTHONPATH", None)
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        commands = {key: [python, "-B", "-c", script, str(package), str(root / "tests/python"), str(Path(__file__).resolve()), name] for key, python, package in (("source", oracle_python(), source), ("candidate", sys.executable, candidate_root()))}
        outputs = run_children(commands, env, parallel=True)
        old, new = [json.loads(outputs[key]) for key in ("source", "candidate")]
        for index, pair in enumerate(zip(old, new, strict=True)):
            with self.subTest(case=index):
                self.assertEqual(*pair)

    def test_complete_classic_pipeline_keeps_default_grids_borrowed(self):
        """One Phase1 contract smoke over identical manual canonical fields.

        This checks the full classic path without a numeric provider. Deep
        renderer/default-field/error parity remains separately required.
        """
        from test_native_chart_drawer import full_chart
        from kerykeion.charts.drawer import ChartDrawer
        drawer = ChartDrawer(full_chart(), auto_size=False, style="classic")
        def forbidden():
            raise AssertionError("default grids must not prepare a chart document")
        drawer._live_display_fields = forbidden
        svg = drawer.generate_svg_string()
        self.assertIn("<svg", svg)
        self.assertIn("ChartPoint", svg)
        self.assertIn("HouseSector", svg)

    def test_complete_modern_pipeline_keeps_default_grids_borrowed(self):
        """One Phase1 smoke: the actual modern default avoids a chart document.

        Manual canonical fields provide no astronomical comparison. Deep field,
        callback, error, generator and initializer parity remain Phase2 work.
        """
        from test_native_chart_drawer import full_chart
        from kerykeion.charts.drawer import ChartDrawer
        drawer = ChartDrawer(full_chart(), auto_size=False)
        def forbidden():
            raise AssertionError("modern default must not project a chart document")
        drawer._live_display_fields = forbidden
        svg = drawer.generate_svg_string()
        self.assertIn("<svg", svg)
        self.assertIn("ModernHoroscope", svg)
        self.assertIn("PlanetRing", svg)
        self.assertIn("ChartPoint", svg)
        self.assertIn("HouseSector", svg)

    def test_public_modern_routes_stop_at_missing_profile_after_current_cusp_and_ruler(self):
        """AFTER-only public error boundary from the pinned Source statement order.

        The Source body is parsed, never executed. Owned callbacks and a missing
        profile key exercise actual installed single/dual facades and their
        native entry without point projection or astronomical calculations.
        """
        import ast
        import hashlib
        import subprocess
        import kerykeion
        import kerykeion._native as native
        import kerykeion.charts.draw_modern as modern

        source = subprocess.check_output([
            "git", "-C", str(oracle_repository()), "show",
            "f7608a1dee404afc16a440e4bf565eeeec46bcbd:kerykeion/charts/draw_modern.py",
        ])
        self.assertEqual(hashlib.sha256(source).hexdigest(),
                         "9d0e641caa15b00cb0d66a8d1fc50efb6c3086288da2ce9f6223488c139e9688")
        declarations = {node.name: node for node in ast.parse(source).body
                        if isinstance(node, ast.FunctionDef)}
        package = Path(kerykeion.__file__).resolve().parent
        module_file = Path(modern.__file__).resolve()
        self.assertTrue(module_file.is_relative_to(package))
        self.assertTrue(Path(native.__file__).resolve().is_relative_to(package))
        self.assertIs(modern._native, native)

        for dual in (False, True):
            name = "draw_modern_dual_horoscope" if dual else "draw_modern_horoscope"
            with self.subTest(route=name):
                body = declarations[name].body
                ruler_index = next(index for index, node in enumerate(body)
                                   if isinstance(node, ast.AugAssign)
                                   and isinstance(node.value, ast.Call)
                                   and isinstance(node.value.func, ast.Name)
                                   and node.value.func.id == "_draw_ruler_ring")
                cusp = body[ruler_index - 1]
                if not dual:
                    self.assertIsInstance(cusp, ast.If)
                    self.assertEqual(ast.dump(cusp.test), ast.dump(ast.Name(id="gauquelin_sectors", ctx=ast.Load())))
                    self.assertEqual(len(cusp.orelse), 1)
                    cusp = cusp.orelse[0]
                houses_name = "houses_1" if dual else "houses"
                expected_cusp = ast.parse(
                    f'out += _draw_cusp_ring({houses_name}, seventh_house_degree_ut, '
                    'show_zodiac_background_ring, horoscope_id="0")'
                ).body[0]
                self.assertEqual(ast.dump(cusp), ast.dump(expected_cusp))
                self.assertEqual(ast.dump(body[ruler_index]),
                                 ast.dump(ast.parse("out += _draw_ruler_ring()").body[0]))
                target, role = ("outer_profile", "dual_outer") if dual else ("profile", "natal")
                expected_profile = ast.parse(
                    f'{target} = GLYPH_SIZE_PROFILES[glyph_size]["{role}"]'
                ).body[0]
                self.assertEqual(ast.dump(body[ruler_index + 1]), ast.dump(expected_profile))

                planets, houses, secondary, aspects = [object()], [object()], [object()], []
                settings, aspect_settings = [], []
                seventh, missing = 123.0, "missing-profile"
                events = []

                def cusp_callback(*args, **kwargs):
                    self.assertEqual(len(args), 3)
                    for actual, expected in zip(args, (houses, seventh, False), strict=True):
                        self.assertIs(actual, expected)
                    self.assertEqual(kwargs, {"horoscope_id": "0"})
                    events.append("cusps")
                    return ""

                def ruler_callback():
                    events.append("ruler")
                    return ""

                def forbidden(*args, **kwargs):
                    raise AssertionError("rendering continued beyond the missing profile")

                namespace_values = {
                    "GLYPH_SIZE_PROFILES": {},
                    "_draw_cusp_ring": cusp_callback,
                    "_draw_ruler_ring": ruler_callback,
                }
                for callback in ("_draw_zodiac_background_ring", "_draw_gauquelin_cusp_ring",
                                 "_draw_planet_ring", "_draw_house_ring", "_draw_gauquelin_house_ring",
                                 "_draw_house_sectors_modern", "_draw_gauquelin_sectors_modern", "_draw_aspect_core"):
                    namespace_values[callback] = forbidden
                if dual:
                    args = (planets, houses, secondary, aspects, seventh, settings,
                            aspect_settings, "Transit", False, False, False, missing)
                else:
                    args = (planets, houses, aspects, seventh, settings, aspect_settings,
                            False, False, False, False, None, missing)
                public = getattr(modern, name)
                self.assertEqual(Path(public.__code__.co_filename).resolve(), module_file)
                with patch.dict(vars(modern), namespace_values), patch.object(
                    native, "drawer_operation", wraps=native.drawer_operation,
                ) as entry:
                    with self.assertRaises(KeyError) as caught:
                        public(*args)
                self.assertEqual(caught.exception.args, (missing,))
                self.assertIsNone(caught.exception.__cause__)
                self.assertIsNone(caught.exception.__context__)
                self.assertFalse(caught.exception.__suppress_context__)
                self.assertEqual(events, ["cusps", "ruler"])
                entry.assert_called_once()
                operation, namespace, receiver, forwarded = entry.call_args.args
                self.assertEqual(operation, "modern_dual" if dual else "modern_single")
                self.assertIs(namespace, vars(modern))
                self.assertIsNone(receiver)
                self.assertEqual(entry.call_args.kwargs, {})
                self.assertEqual(len(forwarded), len(args))
                for actual, expected in zip(forwarded, args, strict=True):
                    self.assertIs(actual, expected)

    def test_emission_fields_and_checked_arithmetic(self):
        self.compare_source("emission_cases")

    def test_current_callbacks_and_field_order(self):
        self.compare_source("emission_effect_cases")

    def test_collision_defaults_and_checked_current_helpers(self):
        self.compare_source("collision_cases")


if __name__ == "__main__":
    unittest.main()
