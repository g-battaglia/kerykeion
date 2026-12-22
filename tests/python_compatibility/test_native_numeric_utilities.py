"""Public numerical application parity against the immutable Source utilities.

Only declared ordinary inputs run. Private tables, substituted builtins, numeric
operator subclasses, GC and callback-timing protocols have no migrated subject.
"""

import hashlib
import json
import subprocess
import sys
import math
import os
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import INTERPRETER, ROOT, real_backend

CHILD = "--numeric-child" in sys.argv


def snapshot(value):
    """Keep public model fields, scalar types, signed zero and mapping order."""
    if hasattr(type(value), "model_fields"):
        return (type(value).__module__, type(value).__qualname__,
                [(name, snapshot(getattr(value, name))) for name in type(value).model_fields],
                sorted(value.model_fields_set))
    if isinstance(value, dict):
        return ("dict", [(snapshot(key), snapshot(item)) for key, item in value.items()])
    if isinstance(value, float):
        return ("float", value.hex())
    if isinstance(value, (tuple, list)):
        return (type(value).__name__, [snapshot(item) for item in value])
    return (type(value).__name__, repr(value))


def outcome(function, arguments, keywords=None):
    """Keep public values or Kerykeion/Pydantic admission diagnostics and causes."""
    try:
        return ("value", snapshot(function(*arguments, **(keywords or {}))))
    except Exception as error:
        def exception(value):
            return (type(value).__module__, type(value).__qualname__, str(value),
                    exception(value.__cause__) if value.__cause__ else None)
        return ("error", exception(error))


class NativeNumericUtilitiesTests(unittest.TestCase):
    """One shared typed kernel preserves ordinary public numerical behavior."""

    @classmethod
    def setUpClass(cls):
        root = os.environ.get("KERYKEION_SOURCE_ROOT")
        if not root:
            raise RuntimeError("KERYKEION_SOURCE_ROOT must name the immutable f7608a1 archive")
        path = Path(root) / "kerykeion/utilities/core.py"
        if hashlib.sha256(path.read_bytes()).hexdigest() != "8b459574cf90710cd9d65056ed32c6a87171dbd0f37d312f2b5ff7142f7bcc28":
            raise RuntimeError("numeric utility source-oracle identity mismatch")
        # These are common synthetic INPUT boundaries; each child independently
        # imports its own canonical package and runs its own public functions.
        width = 360.0 / 28.0
        half = width / 2.0
        quarter = 3.0 * width / 2.0
        cls.window_boundaries = (half, 90.0-quarter, 90.0+quarter,
                                 180.0-half, 180.0+half, 270.0-quarter,
                                 270.0+quarter, 360.0-half)
        if CHILD:
            import kerykeion.utilities.core as module
            cls.candidate = cls.oracle = module
            return
        import kerykeion.utilities.core as candidate
        source_python = os.environ.get(
            "KERYKEION_SOURCE_PYTHON", ROOT / "target/oracle/6.0.3/venv" / INTERPRETER
        )
        environment = dict(os.environ, KERYKEION_BACKEND=real_backend(), PYTHONDONTWRITEBYTECODE="1")
        roots = (("source", source_python, root),
                 ("candidate", sys.executable, str(Path(candidate.__file__).resolve().parents[2])))
        cls.observations = {}
        for label, python, package in roots:
            child_env = dict(environment)
            if label == "source":
                child_env.pop("KERYKEION_TEST_INSTALLED_PREFIX", None)
                child_env.pop("KERYKEION_TEST_NATIVE_SHA256", None)
            result = subprocess.run([python, "-I", "-B", str(Path(__file__).resolve()),
                                     "--numeric-child", package],
                                    env=child_env, capture_output=True, text=True,
                                    timeout=120, check=False)
            if result.returncode:
                raise RuntimeError(f"{label} numeric child failed ({result.returncode}): {result.stderr}")
            cls.observations[label] = json.loads(result.stdout)
        if cls.observations["source"]["runtime"] != cls.observations["candidate"]["runtime"]:
            raise RuntimeError("numeric Source/candidate Python or Pydantic runtime mismatch")

    def compare(self, name, arguments, keywords=None):
        """Transport only an outcome from this process's own public function."""
        self._observations.append((name, outcome(getattr(self.candidate, name), arguments, keywords)))

    def test_scalar_domains_and_signed_zero(self):
        values = [-0.0, 0, True, False, -1e-15, -360, 360, 180, -180, 360.1, -720.1]
        for name in ("normalize_degree", "wrap_180", "normalize_longitude"):
            for value in values:
                with self.subTest(name=name, value=value):
                    self.compare(name, (value,))
        for name in ("angular_separation", "circular_mean"):
            for first, second in [(350, 10), (0, 180), (10, 190), (-0.0, 0), (-0.0, -0.0),
                                  (2**60 + 10, 2**60 + 1)]:
                with self.subTest(name=name, first=first, second=second):
                    self.compare(name, (first, second))

    def test_point_and_lunar_models_fields_and_mutability(self):
        for degree in [-720.1, -1e-15, -0.0, 0, True, 29.999999, 30, 179.9, 359.999999, 360]:
            with self.subTest(degree=degree):
                self.compare("get_kerykeion_point_from_degree", (degree, "Sun", "AstrologicalPoint"))
                self.compare("calculate_moon_phase", (degree, 0))
        for args in [(30, "First_House", "House", 1, 2, 3, 4),
                     (30, "Sun", "AstrologicalPoint", "1.2", None, None, None),
                     (30, "bad", "AstrologicalPoint"), (30, "Sun", "bad")]:
            self.compare("get_kerykeion_point_from_degree", args)
        from kerykeion.schemas import KerykeionPointModel, LunarPhaseModel
        for module in (self.oracle, self.candidate):
            point = module.get_kerykeion_point_from_degree(12, "Sun", "AstrologicalPoint")
            self.assertIs(type(point), KerykeionPointModel)
            point.abs_pos = 45.0
            self.assertEqual(point.model_dump()["abs_pos"], 45.0)
            phase = module.calculate_moon_phase(180, 0)
            self.assertIs(type(phase), LunarPhaseModel)
            phase.moon_phase = 14
            self.assertEqual(phase.model_dump()["moon_phase"], 14)
        self.compare("calculate_moon_phase", (2**60 + 10, 2**60 + 1))

    def test_house_geometry_degeneracy_ordering_and_sequences(self):
        ordinary = list(range(0, 360, 30))
        cases = [ordinary, [(-degree) % 360 for degree in ordinary],
                 [0, 200, *range(210, 310, 10)],
                 [0, 30, 60, 90, 90, 90, 180, 210, 240, 270, 300, 330],
                 [0, 350, 20, 30, 40, 50, 180, 190, 200, 210, 220, 230],
                 [0]*12, tuple(ordinary), [*ordinary, 360]]
        for cusps in cases:
            for name in ("house_spans", "cusps_are_a_house_division", "coincident_cusp_groups"):
                with self.subTest(name=name, cusps=cusps):
                    self.compare(name, (cusps,))
            for planet in (0, 1e-10, 12, 100, 180, 270):
                with self.subTest(planet=planet, cusps=cusps):
                    self.compare("get_planet_house", (planet, cusps))
            self.compare("angle_house_identities", (cusps, 0, 270))
        for index in (-1, 0, 3, 11):
            self.compare("angle_is_its_cusp", (0, ordinary, index))
        self.compare("coincident_cusp_groups", ([0, 0.75e-9, 1.5e-9, 20],))
        self.assertEqual(list(self.candidate.angle_house_identities(ordinary, 0, 270)),
                         ["ascendant", "imum_coeli", "descendant", "medium_coeli"])

    def test_public_geometry_configuration_snapshot(self):
        ordinary = list(range(0, 360, 30))
        for module in (self.oracle, self.candidate):
            with patch.object(module, "ANGLE_CUSP_INDEX", {"medium_coeli": 9, "ascendant": 0}):
                self.assertEqual(list(module.angle_house_identities(ordinary, 0, 270)),
                                 ["medium_coeli", "ascendant"])
            with patch.object(module, "ON_CUSP_TOLERANCE_DEGREES", 0.5):
                self.assertTrue(module.angle_is_its_cusp(0.1, ordinary, 0))
                self.assertEqual(module.get_planet_house(359.9, ordinary), "First_House")
                self.assertEqual(module.coincident_cusp_groups([0, 0.1, 20]), [[1, 2]])

    def test_arc_membership_integer_reflex_and_close_endpoints(self):
        cases = [(0, 30, 0), (0, 30, 30), (350, 10, 0), (0, 200, 100),
                 (0.0, 200.0, 100.0), (0, 0, 0), (0, 0, 1),
                 (0, 30, 1e-13), (0, 30, math.nextafter(30, 0)),
                 (2**60, 2**60 + 30, 2**60 + 10)]
        for arguments in cases:
            for reflex in (False, True):
                with self.subTest(arguments=arguments, reflex=reflex):
                    self.compare("is_point_between", arguments, {"allow_reflex": reflex})

    def test_degree_formatting_and_ordered_percentages(self):
        for value in [-0.0, 0, 0.12345, 2.675, -2.675, 29.999999, 149.99687, 359.99999]:
            for digits in (-1, 0, 2, 4):
                self.compare("format_absolute_degrees", (value, digits))
                self.compare("format_degrees_below_bound", (value, 30, digits))
        for bound in (0, -1, 30.0):
            self.compare("format_degrees_below_bound", (29.99999, bound, 2))
        for values in [{}, {"a": 0, "b": 0}, {"a": 1, "b": 1, "c": 1},
                       {"a": 2, "b": 3, "c": 5}, {"a": -1, "b": 2},
                       {"a": -2, "b": 1}, {"a": True, "b": False},
                       {"a": 1e16, "b": 1, "c": -1e16, "d": 1}]:
            self.compare("distribute_percentages_to_100", (values,))

    def test_coordinate_validation_and_public_polar_logs(self):
        for name in ("validate_latitude", "validate_longitude", "check_and_adjust_polar_latitude"):
            for value in [-180, -90, -66, -0.0, 0, True, 66, 90, 180, 100, 100.0]:
                with self.subTest(name=name, value=value):
                    self.compare(name, (value,))
        for module in (self.oracle, self.candidate):
            with self.assertLogs("kerykeion.utilities", level="INFO") as logged:
                self.assertEqual(module.check_and_adjust_polar_latitude(75), 66.0)
                self.assertEqual(module.check_and_adjust_polar_latitude(-75), -66.0)
            self.assertEqual([record.getMessage() for record in logged.records], [
                "Latitude capped at 66° to keep house calculations stable.",
                "Latitude capped at -66° to keep house calculations stable."])

    def test_zodiac_names_house_names_and_public_point_map(self):
        for value in ["Tropical", "tropic", "SIDEREAL", " tropical", ""]:
            self.compare("normalize_zodiac_type", (value,))
        for value in [1, True, False, -1, 13]:
            self.compare("get_house_name", (value,))
        for value in ["First_House", "Twelfth_House", "first_house", ""]:
            self.compare("get_house_number", (value,))
        for value in ["Sun", "Mean_South_Lunar_Node", "missing", ""]:
            self.compare("get_number_from_name", (value,))
        from kerykeion.settings.config_constants import POINT_NUMBER_MAP
        # Record the live-map behavior separately from ordinary numeric parity.
        # The parent checks both the 6.x reference and the documented 7.x change.
        lookup = self.candidate.get_number_from_name
        before = lookup("Sun")
        with patch.dict(POINT_NUMBER_MAP, {"Sun": 999}):
            self.assertEqual(POINT_NUMBER_MAP["Sun"], 999)
            during = lookup("Sun")
        self.point_map_reads = [before, during, lookup("Sun")]

    def test_lunar_windows_boundaries_and_major_ties(self):
        angles = [-360, -180, -1e-15, -0.0, 0, 45, 90, 135, 180, 225, 270, 315, 360]
        for boundary in self.window_boundaries:
            angles.extend([math.nextafter(boundary, -math.inf), boundary,
                           math.nextafter(boundary, math.inf)])
        for name in ("lunar_phase_name_from_degrees", "lunar_major_phase_from_degrees", "lunar_stage_from_degrees"):
            for angle in angles:
                with self.subTest(name=name, angle=angle):
                    self.compare(name, (angle,))
        for name in ("get_moon_emoji_from_phase_int", "get_moon_phase_name_from_phase_int"):
            for day in list(range(-1, 31)) + [True, False]:
                self.compare(name, (day,))

    def test_circular_sort_stability_values_and_invalid_elements(self):
        for values in [[], [10], [True, 10, False, 360, -360, 10.0],
                       [10, 350, 0], [0.0, -1e-15, 10.0], [2**60, 0, 2**60 + 360], [1, "bad", None]]:
            self.compare("circular_sort", (values,))
        objects = [1.0, 361.0, -359.0]
        self.assertEqual(snapshot(self.candidate.circular_sort(objects)), snapshot(objects))


def child_observations(package):
    """Run unchanged input/assertion groups using only the selected package."""
    sys.path.insert(0, package)
    if os.environ.get("KERYKEION_TEST_INSTALLED_PREFIX"):
        sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
        from tools.run_python_tests import installed_native

        assert installed_native() is not None
    import pydantic
    NativeNumericUtilitiesTests.setUpClass()
    groups = {}
    for name in unittest.defaultTestLoader.getTestCaseNames(NativeNumericUtilitiesTests):
        case = NativeNumericUtilitiesTests(name)
        case._observations = []
        try:
            getattr(case, name)()
            groups[name] = {"status": "ok", "outcomes": case._observations}
            if name == "test_zodiac_names_house_names_and_public_point_map":
                groups[name]["point_map_reads"] = case.point_map_reads
        except Exception as error:
            groups[name] = {"status": "error", "class": type(error).__name__, "message": str(error)}
    return {"runtime": [list(sys.version_info[:3]), pydantic.__version__], "groups": groups}


def compare_group(name):
    """Require each child's ordinary assertions, then compare all public outcomes."""
    def check(self):
        source = self.observations["source"]["groups"][name]
        candidate = self.observations["candidate"]["groups"][name]
        self.assertEqual(source["status"], "ok", (name, "Source", source.get("class"), source.get("message")))
        self.assertEqual(candidate["status"], "ok", (name, "candidate", candidate.get("class"), candidate.get("message")))
        if name == "test_zodiac_names_house_names_and_public_point_map":
            self.assertEqual(source["point_map_reads"], [0, 999, 0])
            self.assertEqual(candidate["point_map_reads"], [0, 0, 0])
        self.assertEqual(len(candidate["outcomes"]), len(source["outcomes"]), name)
        for index, (actual, expected) in enumerate(zip(candidate["outcomes"], source["outcomes"], strict=True)):
            self.assertTrue(actual == expected, (name, index, expected[0]))
    check.__name__ = name
    return check


if not CHILD:
    for name in unittest.defaultTestLoader.getTestCaseNames(NativeNumericUtilitiesTests):
        setattr(NativeNumericUtilitiesTests, name, compare_group(name))


if __name__ == "__main__":
    if CHILD:
        print(json.dumps(child_observations(sys.argv[-1]), ensure_ascii=False, allow_nan=False))
    else:
        unittest.main()
