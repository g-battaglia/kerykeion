"""Typed house overlays against pinned Source with identical manual geometry."""
from __future__ import annotations
import contextlib
import io
import json
import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import prepare_differential_candidate, real_backend, EPHE_DIR, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

ROOT = Path(__file__).resolve().parents[2]


def snapshot():
    from kerykeion.house_comparison import HouseComparisonFactory
    from kerykeion.house_comparison.utils import calculate_points_in_reciprocal_houses as points, calculate_cusps_in_reciprocal_houses as cusps
    from kerykeion.schemas.models import AstrologicalSubjectModel, KerykeionPointModel, PlanetReturnModel
    from kerykeion.ephemeris_backend.backend import ephe
    fixture = json.loads((ROOT / "validation/references/reference-chartdata/first_subject.json").read_text())
    groups = {key: {} for key in ("geometry", "state", "errors")}
    houses = [f"{name}_House" for name in ("First", "Second", "Third", "Fourth", "Fifth", "Sixth", "Seventh", "Eighth", "Ninth", "Tenth", "Eleventh", "Twelfth")]
    names = ["Sun", "Moon", "Ascendant"]

    def forbidden(*args, **kwargs): raise AssertionError("unexpected ephemeris call")
    for name in ("calc_ut", "houses", "houses_ex", "difdeg2n"): setattr(ephe, name, forbidden)

    def subject(name, offset, order, stored):
        value = AstrologicalSubjectModel.model_validate(fixture)
        value.name, value.active_points, value.houses_names_list = name, names[:], order[:]
        for index, name in enumerate(houses):
            point = getattr(value, name.lower())
            point.abs_pos, point.position = (index * 30 + offset) % 360, offset % 30
        for index, name in enumerate(names):
            point = getattr(value, name.lower())
            point.abs_pos, point.position, point.house = (index * 100 + offset) % 360, (index * 100 + offset) % 30, stored
        return value

    def canonical(value):
        if hasattr(type(value), "model_fields"):
            return {"type": type(value).__module__ + "." + type(value).__name__,
                    "fields": {key: canonical(getattr(value, key)) for key in type(value).model_fields},
                    "fields_set": sorted(value.model_fields_set)}
        if isinstance(value, (list, tuple)): return [canonical(item) for item in value]
        if isinstance(value, dict): return {key: canonical(item) for key, item in value.items()}
        return value
    def observe(group, case, call):
        try: result = {"value": canonical(call())}
        except Exception as error: result = {"error": qualified_exception_class(type(error))}
        groups[group][case] = result

    # Preserve the existing public 79-case geometry matrix with complete,
    # declared model values, rather than invalid None-filled model_construct data.
    for offset in (0.0, 1e-8, 15.0, 350.0):
        for stored in (None, "First_House"):
            for selection in ([], ["Sun"], ["Moon", "Sun", "Sun"]):
                first, second = subject("A", 0.0, houses, stored), subject("B", offset, houses, stored)
                key = str((offset, stored, selection))
                observe("geometry", "factory" + key, lambda first=first, second=second, selection=selection:
                    HouseComparisonFactory(first, second, selection).get_house_comparison())
                observe("geometry", "points" + key, lambda first=first, second=second, selection=selection: points(first, second, selection))
                observe("geometry", "cusps" + key, lambda first=first, second=second: cusps(first, second))
    for order in (list(reversed(houses)), [houses[-1], houses[0], houses[0]] + houses[3:], []):
        first, second = subject("A", 0.0, order, None), subject("B", 0.0, houses, None)
        first.first_house.name = "Custom_Cusp"
        observe("geometry", "order" + str(order), lambda first=first, second=second: cusps(first, second))
        first.houses_names_list, first.first_house.name = houses[:], "First_House"
        fields = {name: getattr(first, name) for name in PlanetReturnModel.model_fields if hasattr(first, name)}
        fields["return_type"] = "Solar"
        wrapper = PlanetReturnModel.model_validate(fields)
        observe("geometry", "return" + str(order), lambda wrapper=wrapper, second=second:
            HouseComparisonFactory(wrapper, second, []).get_house_comparison())
    first, second = subject("A", 0.0, houses + [houses[0]], None), subject("B", 0.0, houses, None)
    observe("geometry", "thirteenth", lambda: HouseComparisonFactory(first, second, []).get_house_comparison())

    def mutation():
        first, second = subject("A", 0, houses, None), subject("B", 15, houses, None)
        active = ["Moon", "Sun"]
        factory = HouseComparisonFactory(first, second, active)
        active.clear()
        first.active_points = ["Moon", "Sun", "Sun"]
        first.sun.house = "Twelfth_House"
        before = factory.get_house_comparison()
        factory.active_points = ["Sun"]
        first.name = "updated"
        second.first_house.abs_pos = 2.0
        after = factory.get_house_comparison()
        return factory.first_subject is first, factory.second_subject is second, before, after
    observe("state", "copy_and_current_fields", mutation)
    def consumed_geometry():
        def compact(name, offset):
            original = subject(name, offset, houses + [houses[0]], None)
            fields = {"name": name, "active_points": ["Moon", "Sun", "Sun"],
                      "houses_names_list": original.houses_names_list,
                      "zodiac_type": original.zodiac_type,
                      "perspective_type": original.perspective_type,
                      "sidereal_mode": original.sidereal_mode,
                      "custom_ayanamsa_t0": original.custom_ayanamsa_t0,
                      "custom_ayanamsa_ayan_t0": original.custom_ayanamsa_ayan_t0}
            for name in houses + ["Sun", "Moon"]:
                old = getattr(original, name.lower())
                point = {key: getattr(old, key) for key in ("name", "abs_pos", "position", "sign")}
                if name in ("Sun", "Moon"):
                    point["house"] = old.house
                fields[name.lower()] = KerykeionPointModel.model_construct(**point)
            return AstrologicalSubjectModel.model_construct(**fields)
        first, second = compact("compact A", 0.0), compact("compact B", 15.0)
        factory = HouseComparisonFactory(first, second, ["Sun", "Moon"])
        before = factory.get_house_comparison()
        first.sun.abs_pos = 210.0
        first.sun.position = 0.0
        first.sun.house = "Twelfth_House"
        first.name = "updated compact"
        first.houses_names_list = list(reversed(houses)) + [houses[0]]
        second.first_house.abs_pos = 2.0
        after = factory.get_house_comparison()
        return before, after, factory.first_subject is first, factory.second_subject is second
    observe("state", "consumed_geometry_and_mutation", consumed_geometry)

    def frame_only_constructor():
        frame = {key: fixture.get(key) for key in ("zodiac_type", "perspective_type", "sidereal_mode", "custom_ayanamsa_t0", "custom_ayanamsa_ayan_t0")}
        first = AstrologicalSubjectModel.model_construct(**frame)
        second = AstrologicalSubjectModel.model_construct(**frame)
        active = ["Sun", "Moon"]
        factory = HouseComparisonFactory(first, second, active)
        active.clear()
        return factory.first_subject is first, factory.second_subject is second, factory.active_points
    observe("state", "constructor_consumes_frame_only", frame_only_constructor)

    def direct_consumed_fields():
        first = subject("points", 0.0, houses, None)
        second = subject("target", 15.0, houses, None)
        for value in (first, second):
            for name in houses:
                old = getattr(value, name.lower())
                setattr(value, name.lower(), KerykeionPointModel.model_construct(abs_pos=old.abs_pos))
        old = first.sun
        first.sun = KerykeionPointModel.model_construct(**{key: getattr(old, key)
            for key in ("name", "abs_pos", "position", "sign", "house")})
        projected_points = points(first, second, ["Sun"])
        # Cusp labels are consumed on the owner side only; the target needs only longitudes.
        for index, name in enumerate(houses):
            setattr(first, name.lower(), KerykeionPointModel.model_construct(
                name=name, abs_pos=index * 30.0, position=0.0, sign="Ari"))
        projected_cusps = cusps(first, second)
        return projected_points, projected_cusps
    observe("state", "direct_utilities_consumed_fields", direct_consumed_fields)

    first, second = subject("A", 0, houses, None), subject("B", 0, houses, None)
    first.sun = None
    observe("state", "absent_point", lambda: points(first, second, ["Sun", "Moon"]))
    second.zodiac_type = "Sidereal"
    observe("errors", "frame", lambda: HouseComparisonFactory(first, second))
    observe("errors", "none", lambda: HouseComparisonFactory(None, None))
    first, second = subject("A", 0, houses, None), subject("B", 0, houses, None)
    for house in houses: getattr(second, house.lower()).abs_pos = 0.0
    first.sun.abs_pos = 10.0
    observe("errors", "point_projection", lambda: points(first, second, ["Sun"]))
    observe("state", "cusp_projection_skips_only_no_house", lambda: cusps(first, second))
    return groups


class HouseComparisonDifferential(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        commands = {"source": [str(SOURCE_PYTHON), "-I", "-B", str(Path(__file__).resolve()), "--snapshot", str(SOURCE_ROOT)],
                    "candidate": [sys.executable, "-I", "-B", str(Path(__file__).resolve()), "--snapshot"]}
        output = run_children(commands, dict(os.environ, KERYKEION_BACKEND=real_backend(),
            KERYKEION_EPHE_PATH=EPHE_DIR, SWISSEPH_EPHE_DIR=EPHE_DIR), parallel=False)
        cls.source, cls.candidate = (json.loads(output[name]) for name in ("source", "candidate"))

    def compare(self, group):
        self.assertEqual(set(self.source[group]), set(self.candidate[group]))
        for case, expected in self.source[group].items():
            with self.subTest(case=case):
                self.assertTrue(self.candidate[group][case] == expected, f"House comparison public mismatch: {group}/{case}")
    def test_independent_geometry_matrix(self):
        self.assertEqual(len(self.source["geometry"]), 79)
        self.compare("geometry")
        self.assertTrue(all("value" in row for row in self.source["geometry"].values()))
        self.assertTrue(all("value" in row for row in self.candidate["geometry"].values()))
    def test_current_fields_selection_and_skip(self):
        self.compare("state")
        for case in ("consumed_geometry_and_mutation", "constructor_consumes_frame_only", "direct_utilities_consumed_fields"):
            self.assertIn("value", self.source["state"][case])
            self.assertIn("value", self.candidate["state"][case])
    def test_kerykeion_frame_and_projection_errors(self): self.compare("errors")

if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--snapshot":
        sys.path.insert(0, str(ROOT))
        source = Path(sys.argv[2]) if len(sys.argv) > 2 else None
        if source is not None:
            from tools.rust_core.differential import verify_source
            verify_source(source, SOURCE_REPOSITORY)
            sys.path.insert(0, str(source))
        else:
            prepare_differential_candidate()
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()): values = snapshot()
        if source is not None: verify_source(source, SOURCE_REPOSITORY)
        print(json.dumps(values, ensure_ascii=False))
    else: unittest.main()
