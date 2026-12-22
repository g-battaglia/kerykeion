"""Relocation output construction against isolated pinned Source 6.0.3.

Both processes use the same synthetic public ephe provider. The comparison
includes declared values, nested field sets, aliases and independent mutable
copies; no astronomical reference result is written to disk.
"""
from __future__ import annotations

import contextlib
import io
import json
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests/python_compatibility"))
from installed_charts_support import differential, observe
from test_differential_subjects import POINTS, SubjectEphe, subject_provider
from test_differential_moon_phase_details import normalized


def snapshot():
    from kerykeion.astrological_subject.factory import AstrologicalSubjectFactory
    from kerykeion.relocated_chart import RelocatedChartFactory
    from kerykeion.schemas.models import EphemerisWarningModel, NutationObliquityModel
    from kerykeion.utilities import get_kerykeion_point_from_degree

    def relocate(*, rich=False, aliases=False, nulls=False, **options):
        provider = SubjectEphe(horizontal_fail=options.pop("horizontal_fail", False))
        birth_options = options.pop("birth_options", {})
        with subject_provider(provider):
            owner = AstrologicalSubjectFactory.from_birth_data(
                name="Synthetic relocation", year=2000, month=1, day=3,
                hour=12, minute=34, seconds=17, city="Manual", nation="XX",
                lng=0.0, lat=45.0, tz_str="UTC", online=False,
                active_points=list(POINTS), **birth_options,
            )
            if rich:
                owner.mercury.house = None
                star = get_kerykeion_point_from_degree(23.0, "Injected Star", "AstrologicalPoint")
                midpoint = get_kerykeion_point_from_degree(57.0, "Sun_Moon_Midpoint", "Midpoint")
                owner.fixed_stars = [star]
                owner.active_midpoints = [midpoint]
                for point in (owner.sun, star, midpoint):
                    point.speed = -1.5
                    point.azimuth = 42.0
                    point.altitude_above_horizon = 12.0
                    point.gauquelin_sector = 5.0
                    point.source_reviewed = None
                owner.nutation = NutationObliquityModel(
                    true_obliquity=23.5, mean_obliquity=23.4,
                    nutation_longitude=0.1, nutation_obliquity=0.2,
                )
                owner.ephemeris_warnings = [EphemerisWarningModel(
                    code="synthetic", point_name="Sun", body_id=0,
                    requested_jd=owner.julian_day, message="owned warning",
                )]
                owner.gauquelin_sector_cusps = [float(value * 10) for value in range(36)]
            if aliases:
                owner.mercury = owner.sun
                owner.fixed_stars = [owner.sun, owner.sun]
                owner.active_midpoints = [owner.sun]
            if nulls:
                owner.lunar_phase = None
                owner.nutation = None
                owner.altitude = None
                owner.pars_fortunae = None
                owner.vertex = None
                owner.anti_vertex = None
                owner.fixed_stars = []
                owner.active_midpoints = []
                owner.ephemeris_warnings = []
            before = normalized(owner)
            moved = RelocatedChartFactory.relocate(owner, **options)
            result = {
                "model": normalized(moved),
                "json": json.loads(moved.model_dump_json()),
                "different_model": moved is not owner,
                "different_points": moved.sun is not owner.sun,
                "different_lists": [
                    getattr(moved, name) is not getattr(owner, name)
                    for name in ("active_points", "fixed_stars", "active_midpoints",
                                 "ephemeris_warnings", "houses_names_list")
                ],
                "copied_aliases": [moved.mercury is moved.sun,
                                   len(moved.fixed_stars) > 1 and moved.fixed_stars[0] is moved.fixed_stars[1]],
            }
            if moved.nutation is not None:
                result["different_nutation"] = moved.nutation is not owner.nutation
                moved.nutation.true_obliquity = 22.0
            if moved.lunar_phase is not None:
                result["different_lunar_phase"] = moved.lunar_phase is not owner.lunar_phase
                moved.lunar_phase.degrees_between_s_m = 7.0
            if moved.ephemeris_warnings:
                result["different_warning"] = moved.ephemeris_warnings[0] is not owner.ephemeris_warnings[0]
                moved.ephemeris_warnings[0].message = "changed output"
            moved.sun.speed = 7.0
            moved.active_points.clear()
            for name in ("fixed_stars", "active_midpoints"):
                for point in getattr(moved, name):
                    point.speed = 8.0
                getattr(moved, name).clear()
            result["original_unchanged"] = before == normalized(owner)
            return result

    result = {}
    for label, setup in (
        ("ordinary", {}),
        ("rich", {"rich": True}),
        ("aliases", {"aliases": True}),
        ("explicit-null-and-empty", {"nulls": True}),
        ("timezone", {"rich": True, "new_tz_str": "America/New_York"}),
        ("dignities", {"rich": True, "birth_options": {"calculate_dignities": True}}),
        ("local-space", {"rich": True, "birth_options": {"calculate_local_space": True}}),
        ("sidereal", {"birth_options": {"zodiac_type": "Sidereal", "sidereal_mode": "LAHIRI"}}),
        ("horizon-warning", {"horizontal_fail": True}),
    ):
        arguments = dict(new_lat=0.0, new_lng=-74.0, new_city="Relocated copy", new_nation="US")
        arguments.update(setup)
        record = observe(lambda arguments=arguments: relocate(**arguments))
        # Both snapshots must reach the output/copy assertions, rather than
        # accidentally agreeing on a fixture or setup failure.
        assert "value" in record, label + " did not construct a relocated model"
        assert record["value"]["original_unchanged"], label + " mutated the caller model"
        assert record["value"]["different_model"] and record["value"]["different_points"]
        assert all(record["value"]["different_lists"])
        result[label] = record
    for label, arguments in (
        ("latitude-error", {"new_lat": 91.0, "new_lng": 0.0}),
        ("timezone-error", {"new_lat": 0.0, "new_lng": 0.0, "new_tz_str": "Invalid/Zone"}),
        ("topocentric-error", {"new_lat": 0.0, "new_lng": 0.0,
                               "birth_options": {"perspective_type": "Topocentric"}}),
    ):
        record = observe(lambda arguments=arguments: relocate(**arguments))
        assert "error" in record, label + " was not refused"
        result[label] = record
    return result


class RelocatedProjectionTests(unittest.TestCase):
    def test_public_projection_and_mutable_copies_match_reference(self):
        differential(self, Path(__file__).resolve())


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--snapshot":
        sys.path.insert(0, sys.argv[2])
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            value = snapshot()
        print(json.dumps(value, ensure_ascii=False))
    else:
        unittest.main()
