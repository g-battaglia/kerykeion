"""Installed canonical utilities surface checks, not full Python 1:1 acceptance.

Exercises the public ``kerykeion.utilities`` flat facade through the
installed wheel: source-exact ``__all__`` (56 names), Source-exact
``__init__`` declarations, ``settings.config_constants`` public declarations and
spot behavior for pure angle/Julian/formatting/timezone helpers. No Python
astronomy engine is imported; these tests do not establish backend, chart
or release parity.
"""

import ast
import hashlib
import importlib.abc
import math
import subprocess
import sys
import unittest
from datetime import datetime, timezone
from pathlib import Path

from documentation_additions_support import expected_product_wording
from compatibility_paths import SOURCE_REPOSITORY


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())

import kerykeion.utilities as utilities  # noqa: E402
import kerykeion.utilities.core as core  # noqa: E402
from kerykeion.settings.config_constants import POINT_NUMBER_MAP  # noqa: E402
from kerykeion.schemas import KerykeionException  # noqa: E402

# SHA-256 of immutable Source files; migrated implementations are checked below
# through canonical declarations and exact native delegates. The Source pin is
# f7608a1dee404afc16a440e4bf565eeeec46bcbd. Keys name files within the
# installed package directory.
_EXPECTED_SHA256 = {
    "config_constants.py":
        "c925edeadb34703c6cda18e87d8d390a9696a01178794657ac0c2dc14865bfd9",
    "__init__.py":
        "8961759aab36be7841ac1fa87160a8457aa340e11ba2ea6fe4bb02e93e8c7a02",
    "core.py":
        "8b459574cf90710cd9d65056ed32c6a87171dbd0f37d312f2b5ff7142f7bcc28",
}


class PublicUtilitiesTests(unittest.TestCase):
    """Canonical utilities facade over the installed wheel."""

    def test_all_matches_source_surface(self):
        self.assertEqual(len(utilities.__all__), 56)
        for name in (
            "normalize_degree",
            "wrap_180",
            "normalize_longitude",
            "circular_mean",
            "circular_sort",
            "datetime_to_julian",
            "julian_to_datetime",
            "format_degrees_below_bound",
            "normalize_zodiac_type",
            "validate_latitude",
            "validate_longitude",
            "safe_timezone",
            "coincident_cusp_groups",
            "lunar_major_phase_from_degrees",
            "lunar_stage_from_degrees",
        ):
            self.assertIn(name, utilities.__all__)
            self.assertTrue(callable(getattr(utilities, name)),
                            f"kerykeion.utilities.{name} is not callable")
        # Core-public but intentionally not on the flat facade (source parity):
        # formatting below a sign ceiling lives in core only.
        self.assertNotIn("format_absolute_degrees", utilities.__all__)
        self.assertTrue(callable(core.format_absolute_degrees))

    def test_exported_declarations_constants_and_native_routes_match_pin(self):
        import kerykeion.settings.config_constants as config_constants

        def source_tree(relative, expected):
            data = subprocess.check_output([
                "git", "-C", SOURCE_REPOSITORY, "show",
                "f7608a1dee404afc16a440e4bf565eeeec46bcbd:kerykeion/" + relative,
            ])
            self.assertEqual(hashlib.sha256(data).hexdigest(), expected, relative)
            if relative == "utilities/core.py":
                data = expected_product_wording(relative, data.decode())
            return ast.parse(data)

        def signatures(tree):
            return [(node.name, ast.dump(node.args),
                     ast.dump(node.returns) if node.returns else None,
                     [ast.dump(value) for value in node.decorator_list],
                     ast.get_docstring(node, clean=False))
                    for node in tree.body if isinstance(node, ast.FunctionDef)
                    and not node.name.startswith("_")]

        def public_assignments(tree):
            result = {}
            for node in tree.body:
                if isinstance(node, (ast.Assign, ast.AnnAssign)):
                    target = node.targets[0] if isinstance(node, ast.Assign) else node.target
                    if isinstance(target, ast.Name) and not target.id.startswith("_"):
                        result[target.id] = node
            return result

        source_exports = source_tree("utilities/__init__.py", _EXPECTED_SHA256["__init__.py"])
        def public_imports(tree):
            for node in tree.body:
                if isinstance(node, ast.ImportFrom):
                    node.names = [alias for alias in node.names if not alias.name.startswith("_")]
            return tree
        self.assertEqual(ast.dump(public_imports(source_exports)),
                         ast.dump(public_imports(ast.parse(Path(utilities.__file__).read_text()))))
        source_config = source_tree("settings/config_constants.py", _EXPECTED_SHA256["config_constants.py"])
        current_config = ast.parse(Path(config_constants.__file__).read_text())
        self.assertEqual(signatures(source_config), signatures(current_config))
        source_values, current_values = public_assignments(source_config), public_assignments(current_config)
        class AnnotationCast(ast.NodeTransformer):
            def visit_Call(self, node):
                if isinstance(node.func, ast.Name) and node.func.id == "cast" and len(node.args) == 2 and not node.keywords:
                    return self.visit(node.args[1])
                return self.generic_visit(node)
        native_constants = {"DEFAULT_SIDEREAL_MODE", "STANDARD_PLANETS", "POINT_NUMBER_MAP"}
        standard_planets = ast.literal_eval(source_values["STANDARD_PLANETS"].value)
        for name, node in source_values.items():
            current = current_values[name]
            if name == "DEFAULT_SWEPH_DOWNLOAD_DIR":
                self.assertEqual(ast.dump(node.target), ast.dump(current.target))
                self.assertEqual(ast.dump(node.annotation), ast.dump(current.annotation))
                self.assertIsInstance(config_constants.DEFAULT_SWEPH_DOWNLOAD_DIR, str)
            elif name in native_constants:
                self.assertEqual(ast.dump(node.annotation), ast.dump(current.annotation), name)
                actual = getattr(config_constants, name)
                if name == "DEFAULT_SIDEREAL_MODE":
                    self.assertEqual(actual, ast.literal_eval(node.value))
                else:
                    expected = standard_planets.copy()
                    if name == "POINT_NUMBER_MAP":
                        key, *remaining_keys = node.value.keys
                        spread, *remaining_values = node.value.values
                        self.assertIsNone(key)
                        self.assertEqual(ast.unparse(AnnotationCast().visit(spread)), "STANDARD_PLANETS")
                        expected.update(zip(map(ast.literal_eval, remaining_keys),
                                            map(ast.literal_eval, remaining_values), strict=True))
                    self.assertEqual(list(actual.items()), list(expected.items()), name)
            else:
                self.assertEqual(ast.dump(AnnotationCast().visit(node)),
                                 ast.dump(AnnotationCast().visit(current)), name)

        source_core = source_tree("utilities/core.py", _EXPECTED_SHA256["core.py"])
        current_core = ast.parse(Path(core.__file__).read_text())
        self.assertEqual(signatures(source_core), signatures(current_core))
        current_values = public_assignments(current_core)
        for name, node in public_assignments(source_core).items():
            if name == "logger":
                import logging
                self.assertIn(name, current_values)
                self.assertIs(core.logger, logging.getLogger(core.__package__))
            else:
                self.assertEqual(ast.dump(node), ast.dump(current_values[name]), name)

    def test_angle_normalization_edges(self):
        self.assertEqual(core.normalize_degree(-1e-15), 0.0)
        self.assertTrue(math.isnan(core.normalize_degree(float("nan"))))
        self.assertEqual(core.wrap_180(180.0), -180.0)
        self.assertEqual(core.normalize_longitude(10.0), 10.0)
        self.assertAlmostEqual(core.normalize_longitude(370.0), 10.0)

    def test_circular_helpers(self):
        self.assertAlmostEqual(core.circular_mean(0.0, 180.0), 90.0)
        self.assertAlmostEqual(core.circular_mean(350.0, 10.0), 0.0, places=6)
        ordered = core.circular_sort([10.0, 350.0, 0.0])
        self.assertEqual(len(ordered), 3)
        self.assertEqual(ordered[0], 10.0)

    def test_julian_round_trip(self):
        moment = datetime(2023, 6, 15, 14, 30, tzinfo=timezone.utc)
        jd = core.datetime_to_julian(moment)
        back = core.julian_to_datetime(jd).replace(tzinfo=timezone.utc)
        self.assertLess(abs((back - moment).total_seconds()), 1.0)
        with self.assertRaises(ValueError):
            core.julian_to_datetime(-1000.0)

    def test_degree_formatting_uses_exact_binary_rounding(self):
        for value, digits, expected in ((0.12345, 4, "0.1235"), (2.675, 2, "2.67"),
                                        (-2.675, 2, "-2.67")):
            self.assertEqual(core.format_degrees_below_bound(value, 30, digits), expected)
        rendered = core.format_absolute_degrees(29.99999)
        self.assertLess(float(rendered), 30.0)

    def test_validation_and_zones(self):
        self.assertEqual(core.validate_latitude(41.9), 41.9)
        self.assertEqual(core.validate_longitude(12.5), 12.5)
        with self.assertRaises(KerykeionException):
            core.validate_latitude(100.0)
        with self.assertRaises(KerykeionException):
            core.validate_longitude(200.0)
        self.assertEqual(core.normalize_zodiac_type("tropic"), "Tropical")
        with self.assertRaises(ValueError):
            core.normalize_zodiac_type("invalid")
        zone = core.safe_timezone("Europe/Rome")
        self.assertEqual(zone.key, "Europe/Rome")
        with self.assertRaises(KerykeionException):
            core.safe_timezone("not/a/timezone")

    def test_house_names_round_trip(self):
        self.assertEqual(core.get_house_name(1), "First_House")
        self.assertEqual(core.get_house_number("First_House"), 1)
        self.assertEqual(len(core.HOUSE_FIELD_NAMES), 12)
        self.assertIn("Apparent Geocentric", core.TERRESTRIAL_PERSPECTIVES)

    def test_settings_constants_dependency(self):
        self.assertIn("Sun", POINT_NUMBER_MAP)
        self.assertIsInstance(POINT_NUMBER_MAP["Sun"], int)

    def test_canonical_validators_still_use_utilities(self):
        from kerykeion.schemas.models import AstrologicalSubjectModel
        fields = AstrologicalSubjectModel.model_fields
        self.assertIn("sun", fields)
        self.assertIn("is_diurnal", fields)


if __name__ == "__main__":
    unittest.main()
