"""Public outer planet identifiers and the SVG optimizer packaging boundary."""

import importlib.util
import subprocess
import tomllib
import unittest

from kerykeion.ephemeris_backend import backend
from compatibility_paths import ROOT, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT, real_backend

OUTER_PLANETS = (("URANUS", 7), ("NEPTUNE", 8), ("PLUTO", 9))


class RenderNodesPrerequisites(unittest.TestCase):
    def test_outer_planets_are_exact_integer_declarations(self):
        for name, number in OUTER_PLANETS:
            with self.subTest(name=name):
                declared = getattr(backend.ephe, name)
                self.assertIs(type(declared), int)
                self.assertEqual(declared, number)

    def test_public_names_use_existing_numeric_swiss_operation(self):
        self.assertEqual(backend.BACKEND_NAME, real_backend())
        swiss = backend.BACKEND_NAME == "swisseph"
        provider = 4 if swiss else backend.ephe.FLG_SWIEPH
        with backend.ephemeris_session():
            for name, number in OUTER_PLANETS:
                for flags in (provider, provider | backend.ephe.FLG_SPEED):
                    with self.subTest(name=name, flags=flags):
                        named = backend.ephe.calc_ut(2451545.0, getattr(backend.ephe, name), flags)
                        numbered = backend.ephe.calc_ut(2451545.0, number, flags)
                        self.assertIsInstance(named, tuple)
                        self.assertEqual(len(named[0]), 6)
                        self.assertEqual(named, numbered)
                        if swiss:
                            self.assertEqual(named[1] & 7, 4)

    def test_original_optimizer_import_identity_has_source_dependency(self):
        pin = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"
        source = subprocess.check_output(
            ["git", "-C", str(SOURCE_REPOSITORY), "show", f"{pin}:pyproject.toml"],
            timeout=10,
        )
        self.assertEqual(source, (SOURCE_ROOT / "pyproject.toml").read_bytes())
        self.assertIn("svg-polish>=1.0.0", tomllib.loads(source.decode())["project"]["dependencies"])
        subprocess.run(
            [str(SOURCE_PYTHON), "-I", "-B", "-c",
             "import importlib.metadata as m; from svg_polish import optimize; "
             "assert callable(optimize); "
             "assert 'svg-polish' in m.packages_distributions()['svg_polish']"],
            check=True, timeout=15,
        )
        manifest = tomllib.loads((ROOT / "pyproject.toml").read_text())
        self.assertFalse(any(item.startswith("svg-polish") for item in manifest["project"]["dependencies"]))
        self.assertIsNone(importlib.util.find_spec("svg_polish"))


if __name__ == "__main__":
    unittest.main()
