"""Public Moon phase declarations, projections and ephemeris outcomes."""

import ast
import importlib
import inspect
import json
import math
import subprocess
import unittest
from types import SimpleNamespace
from unittest.mock import patch
from documentation_additions_support import expected_product_wording
from compatibility_paths import SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT
from tools.rust_core.differential import verify_source


class NativeMoonDetails(unittest.TestCase):
    def test_public_declarations_are_exact(self):
        verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)

        def declarations(text):
            return {
                node.name: (ast.dump(node.args), ast.dump(node.returns), ast.get_docstring(node))
                for node in ast.walk(ast.parse(text))
                if isinstance(node, ast.FunctionDef) and not node.name.startswith("_")
            }

        for name in ("factory", "utils"):
            with self.subTest(module=name):
                source = SOURCE_ROOT / "kerykeion" / "moon_phase_details" / f"{name}.py"
                installed = importlib.import_module(f"kerykeion.moon_phase_details.{name}")
                original = source.read_text()
                if name == "utils":
                    original = expected_product_wording("moon_phase_details/utils.py", original)
                self.assertEqual(declarations(original), declarations(inspect.getsource(installed)))

    def test_apparent_sun_uses_real_captured_coordinates_in_source_order(self):
        from kerykeion.ephemeris_backend import backend
        from kerykeion.moon_phase_details import utils
        calls=[]
        def calculate(jd,body,flags):
            calls.append(('calc',jd,body,flags))
            return ((15.,100.,1.,0.,0.,0.),flags) if flags&2048 else ((0.,0.,1.,0.,0.,0.),flags)
        provider=SimpleNamespace(calc_ut=calculate,set_ephe_path=lambda value:None,FLG_SWIEPH=2,FLG_SPEED=256,FLG_EQUATORIAL=2048,SUN=0)
        with patch.object(backend,'ephe',provider):result=utils.compute_sun_position(2451545.,100.,270.)
        altitude,azimuth=utils.equatorial_to_horizontal(15.,100.,2451545.,100.,270.)
        self.assertEqual(result,(altitude,azimuth,utils.AU_KM))
        self.assertEqual(calls,[('calc',2451545.,0,258),('calc',2451545.,0,2306)])

    def test_expected_position_failure_omits_complete_triple(self):
        from kerykeion.ephemeris_backend import backend
        from kerykeion.moon_phase_details import utils
        def calculate(*args):raise RuntimeError('owned position unavailable')
        provider=SimpleNamespace(calc_ut=calculate,set_ephe_path=lambda value:None,FLG_SWIEPH=2,FLG_SPEED=256,FLG_EQUATORIAL=2048,SUN=0)
        with patch.object(backend,'ephe',provider),self.assertLogs('kerykeion.moon_phase_details.utils',level='DEBUG') as logs:
            self.assertEqual(utils.compute_sun_position(2451545.,0.,0.),(None,None,None))
        self.assertEqual(logs.output,['DEBUG:kerykeion.moon_phase_details.utils:Sun position calculation failed (expected): owned position unavailable'])

    def test_eclipse_callback_index_error_keeps_original_exception(self):
        from kerykeion.ephemeris_backend import backend
        from kerykeion.moon_phase_details import utils
        for operation, public in [('sol_eclipse_when_glob', utils.compute_next_solar_eclipse_jd),
                                  ('lun_eclipse_when', utils.compute_next_lunar_eclipse_jd)]:
            original = IndexError('owned eclipse failure')
            def unavailable(*args):
                raise original
            provider = SimpleNamespace(set_ephe_path=lambda value: None,
                                       FLG_SWIEPH=2, **{operation: unavailable})
            with self.subTest(operation=operation), patch.object(backend, 'ephe', provider):
                with self.assertRaises(IndexError) as caught:
                    public(2451545.)
                self.assertIs(caught.exception, original)

    def test_horizontal_projection_accepts_finite_source_angle_domain(self):
        """Compare the pure projection on finite angles with the pinned Python implementation."""
        from kerykeion.moon_phase_details import utils

        verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)
        coordinates = (
            (15.0, 20.0, 45.0, 270.0),
            (15.0, 100.0, 45.0, 12.5),
            (15.0, 20.0, 100.0, 12.5),
            (375.0, -100.0, -100.0, -540.0),
        )
        worker = """
import json
import sys

sys.path.insert(0, sys.argv[1])
from kerykeion.moon_phase_details import utils

results = [utils.equatorial_to_horizontal(ra, dec, 2451545.0, lat, lon)
           for ra, dec, lat, lon in json.loads(sys.argv[2])]
assert all(type(args) is tuple and len(args) == 2 for args in results)
print(json.dumps([[word.hex() for word in args] for args in results]))
"""
        source = subprocess.run(
            [str(SOURCE_PYTHON), "-I", "-B", "-c", worker, str(SOURCE_ROOT), json.dumps(coordinates)],
            capture_output=True, text=True, timeout=30, check=True,
        )
        for (ra, dec, lat, lon), expected in zip(coordinates, json.loads(source.stdout), strict=True):
            with self.subTest(ra=ra, dec=dec, latitude=lat, longitude=lon):
                result = utils.equatorial_to_horizontal(ra, dec, 2451545.0, lat, lon)
                self.assertIs(type(result), tuple)
                self.assertEqual(len(result), 2)
                self.assertTrue(all(type(value) is float and math.isfinite(value) for value in result))
                self.assertTrue([word.hex() for word in result] == expected, "horizontal projection words differ")


if __name__=='__main__':unittest.main()
