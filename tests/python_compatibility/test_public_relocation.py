"""Installed public relocation contracts over native houses and Sun altitude.

The selected engine supplies modern positions. Injected inputs exercise
relocation orchestration. The explicit LEB case uses the owner image read-only.
No source checkout, live network or Python astronomical engine is required.
"""

import argparse
import importlib.abc
import inspect
import math
from contextlib import nullcontext
from datetime import datetime
from pathlib import Path
import sys
import os
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """Reject a hidden astronomy fallback at import time."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.astrological_subject.factory import (  # noqa: E402
    ARABIC_PARTS_CONFIG,
    AstrologicalSubjectFactory,
)
from kerykeion.dignities import calculate_essential_dignity  # noqa: E402
from compatibility_paths import real_backend, select_real_backend  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.relocated_chart import RelocatedChartFactory  # noqa: E402
from kerykeion.relocated_chart import factory as relocation  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import AstrologicalSubjectModel, PolarHouseFallbackModel  # noqa: E402
from kerykeion.utilities.core import (  # noqa: E402
    angle_house_identities,
    coincident_cusp_groups,
    get_kerykeion_point_from_degree,
    get_planet_house,
)

LEB_FILE = os.environ.get("KERYKEION_LEB_FILE")
if LEB_FILE:
    LEB_FILE = str(Path(LEB_FILE).resolve(strict=True))
HOUSE_FIELDS = (
    "first_house", "second_house", "third_house", "fourth_house",
    "fifth_house", "sixth_house", "seventh_house", "eighth_house",
    "ninth_house", "tenth_house", "eleventh_house", "twelfth_house",
)
ACTIVE_POINTS = [
    "Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn",
    "Ascendant", "Medium_Coeli", "Descendant", "Imum_Coeli",
    "Mean_North_Lunar_Node", "Vertex", "Anti_Vertex",
    "Pars_Fortunae", "Pars_Spiritus", "Pars_Amoris", "Pars_Fidei",
]
HORIZON_FIELDS = ("azimuth", "altitude_above_horizon", "gauquelin_sector")
PROVENANCE_FIELDS = (
    "source", "precision_class", "ephemeris_coverage_start_jd",
    "ephemeris_coverage_end_jd", "source_reviewed",
)


def natal_subject(**overrides):
    """Small supplied offline chart with all relocation-derived dependencies."""
    values = dict(
        name="Natal", year=2024, month=1, day=1, hour=12, minute=0,
        seconds=17, city="Rome", nation="IT", lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False, active_points=list(ACTIVE_POINTS),
    )
    values.update(overrides)
    return AstrologicalSubjectFactory.from_birth_data(**values)


def cusps_of(subject):
    """Read the current model's ordered house longitudes, in degrees."""
    return [getattr(subject, field).abs_pos for field in HOUSE_FIELDS]


def source_part_degree(config, subject, is_diurnal):
    """Evaluate the source's declared Lot formula with preserved primaries."""
    positions = [getattr(subject, name.lower()).abs_pos for name in config["required"]]
    formula = config.get("formula") or config["day_formula" if is_diurnal else "night_formula"]
    value = math.fmod(formula(*positions), 360)
    return value + 360 if value < 0 else value


class PublicRelocationTests(unittest.TestCase):
    """Signature, mutation, source ordering and native-session integration."""

    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_public_package_signature_and_defaults(self):
        import kerykeion.relocated_chart as package

        self.assertEqual(package.__all__, ["RelocatedChartFactory"])
        self.assertIs(package.RelocatedChartFactory, RelocatedChartFactory)
        parameters = inspect.signature(RelocatedChartFactory.relocate).parameters
        self.assertEqual(list(parameters), [
            "subject", "new_lat", "new_lng", "new_city", "new_nation", "new_tz_str",
        ])
        self.assertTrue(all(p.kind == inspect.Parameter.POSITIONAL_OR_KEYWORD for p in parameters.values()))
        self.assertEqual(parameters["new_city"].default, "Relocated")
        self.assertEqual(parameters["new_nation"].default, "")
        self.assertIsNone(parameters["new_tz_str"].default)
        for name in ("subject", "new_lat", "new_lng"):
            self.assertIs(parameters[name].default, inspect.Parameter.empty)
        self.assertIsInstance(RelocatedChartFactory.__dict__["relocate"], staticmethod)

    def test_real_relocation_preserves_planets_and_never_recasts_subject(self):
        natal = natal_subject()
        snapshot = natal.model_dump()
        with patch.object(backend.ephe, "calc_ut", wraps=backend.ephe.calc_ut) as acquire_sun:
            moved = RelocatedChartFactory.relocate(
                natal, 40.7128, -74.006, "New York", "US", "America/New_York",
            )
        self.assertEqual([call.args[:2] for call in acquire_sun.call_args_list], [(natal.julian_day, 0)])
        self.assertIsInstance(moved, AstrologicalSubjectModel)
        self.assertEqual(natal.model_dump(), snapshot)
        self.assertEqual((moved.julian_day, moved.iso_formatted_utc_datetime),
                         (natal.julian_day, natal.iso_formatted_utc_datetime))
        self.assertEqual((moved.city, moved.nation, moved.tz_str),
                         ("New York", "US", "America/New_York"))
        self.assertEqual((moved.year, moved.month, moved.day, moved.hour, moved.minute),
                         (2024, 1, 1, 6, 0))
        # The canonical source model ignores the helper's seconds dictionary
        # field; seconds remain observable in ISO, not as an added model field.
        self.assertFalse(hasattr(moved, "seconds"))
        self.assertEqual(datetime.fromisoformat(moved.iso_formatted_local_datetime).second, 17)
        self.assertEqual(moved.day_of_week, "Monday")
        self.assertNotEqual(cusps_of(moved), cusps_of(natal))
        for name in ("sun", "moon", "mercury", "venus", "mars", "jupiter", "saturn"):
            before, after = getattr(natal, name), getattr(moved, name)
            self.assertEqual(before.model_dump(exclude={"house", *HORIZON_FIELDS}),
                             after.model_dump(exclude={"house", *HORIZON_FIELDS}))
            self.assertIsNot(before, after)
        self.assertEqual(moved.lunar_phase, natal.lunar_phase)
        self.assertIsNot(moved.lunar_phase, natal.lunar_phase)
        self.assertIsNot(moved.active_points, natal.active_points)
        moved.sun.speed = 123.0
        moved.active_points.clear()
        self.assertEqual(natal.model_dump(), snapshot)
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_default_empty_timezone_nation_and_longitude_wrap(self):
        natal = natal_subject()
        for zone in (None, ""):
            with self.subTest(zone=zone):
                moved = RelocatedChartFactory.relocate(natal, 0.0, 370.0, new_tz_str=zone)
                self.assertEqual((moved.city, moved.nation, moved.lng, moved.tz_str),
                                 ("Relocated", natal.nation, 10.0, natal.tz_str))
                for name in ("year", "month", "day", "hour", "minute",
                             "iso_formatted_local_datetime", "day_of_week"):
                    self.assertEqual(getattr(moved, name), getattr(natal, name))
        moved = RelocatedChartFactory.relocate(natal, 0.0, 180.0, "")
        self.assertEqual((moved.lng, moved.city), (-180.0, ""))

    def test_copy_rehousing_inactive_points_null_houses_stars_and_midpoints(self):
        natal = natal_subject()
        natal.mercury.house = None
        natal.fixed_stars = [get_kerykeion_point_from_degree(23.0, "Injected Star", "AstrologicalPoint")]
        natal.active_midpoints = [get_kerykeion_point_from_degree(57.0, "Sun_Moon_Midpoint", "Midpoint")]
        star, midpoint = natal.fixed_stars[0], natal.active_midpoints[0]
        for point in (natal.sun, star, midpoint):
            point.azimuth, point.altitude_above_horizon, point.gauquelin_sector = 42.0, 12.0, 5.0
        natal.gauquelin_sector_cusps = [float(index * 10) for index in range(36)]
        snapshot = natal.model_dump()
        moved = RelocatedChartFactory.relocate(natal, -33.8688, 151.2093)
        cusps = cusps_of(moved)
        self.assertNotIn("Mean_South_Lunar_Node", natal.active_points)
        self.assertIsNotNone(natal.mean_south_lunar_node)
        for point in (moved.mercury, moved.mean_south_lunar_node, *moved.fixed_stars, *moved.active_midpoints):
            self.assertEqual(point.house, get_planet_house(point.abs_pos, cusps))
        self.assertIsNotNone(moved.mercury.house)
        self.assertIsNone(moved.gauquelin_sector_cusps)
        for point in (moved.sun, moved.fixed_stars[0]):
            self.assertTrue(all(getattr(point, name) is None for name in HORIZON_FIELDS))
        # Source clears scalar points and fixed stars, not midpoint enrichments.
        self.assertEqual(moved.active_midpoints[0].azimuth, midpoint.azimuth)
        self.assertIsNot(moved.fixed_stars, natal.fixed_stars)
        self.assertIsNot(moved.fixed_stars[0], star)
        self.assertIsNot(moved.active_midpoints[0], midpoint)
        moved.fixed_stars[0].abs_pos += 1.0
        moved.active_midpoints[0].abs_pos += 1.0
        self.assertEqual(natal.model_dump(), snapshot)

    def test_angles_vertex_and_all_lots_follow_one_new_ring_and_sect(self):
        natal = natal_subject()
        for diurnal, altitude in ((True, 0.0), (False, -0.01)):
            with self.subTest(diurnal=diurnal), patch.object(backend.ephe, "azalt", return_value=(0.0, altitude, altitude)) as sun:
                moved = RelocatedChartFactory.relocate(natal, -33.8688, 151.2093)
                sun.assert_called_once()
                self.assertEqual(sun.call_args.args[:3], (natal.julian_day, 0, (151.2093, -33.8688, 0.0)))
            ring = backend.ephe.houses_ring(natal.julian_day, -33.8688, 151.2093)
            self.assertEqual(moved.is_diurnal, diurnal)
            self.assertEqual(moved.ascendant.abs_pos, ring["ascendant"] % 360)
            self.assertEqual(moved.medium_coeli.abs_pos, ring["medium_coeli"] % 360)
            self.assertEqual(moved.descendant.abs_pos, (moved.ascendant.abs_pos + 180) % 360)
            self.assertEqual(moved.imum_coeli.abs_pos, (moved.medium_coeli.abs_pos + 180) % 360)
            self.assertEqual(moved.vertex.abs_pos, ring["vertex"] % 360)
            self.assertEqual(moved.anti_vertex.abs_pos, (ring["vertex"] + 180) % 360)
            for name, config in ARABIC_PARTS_CONFIG.items():
                before, after = getattr(natal, name.lower()), getattr(moved, name.lower())
                self.assertEqual(after.abs_pos, source_part_degree(config, moved, diurnal))
                self.assertFalse(after.retrograde)
                for field in PROVENANCE_FIELDS:
                    self.assertEqual(getattr(after, field), getattr(before, field))

    def test_missing_lot_prerequisite_skips_only_that_recalculation(self):
        natal = natal_subject()
        natal.moon = None
        natal.active_points.remove("Moon")
        before = natal.pars_fortunae.model_dump()
        moved = RelocatedChartFactory.relocate(natal, -33.8688, 151.2093)
        self.assertEqual(moved.pars_fortunae.abs_pos, before["abs_pos"])
        self.assertEqual(moved.pars_fortunae.house,
                         get_planet_house(before["abs_pos"], cusps_of(moved)))
        natal.pars_amoris = None
        moved = RelocatedChartFactory.relocate(natal, -33.8688, 151.2093)
        self.assertIsNone(moved.pars_amoris)

    def test_relocation_uses_native_lot_configuration(self):
        natal = natal_subject()
        original = natal.pars_fortunae.model_dump()
        location = (-33.8688, 151.2093)
        expected = RelocatedChartFactory.relocate(natal, *location)
        formula = Mock(side_effect=RuntimeError("unused public table entry"))
        with patch.dict(ARABIC_PARTS_CONFIG["Pars_Fortunae"],
                        day_formula=formula, night_formula=formula):
            moved = RelocatedChartFactory.relocate(natal, *location)

        formula.assert_not_called()
        self.assertEqual(moved.pars_fortunae.model_dump(), expected.pars_fortunae.model_dump())
        self.assertEqual(natal.pars_fortunae.model_dump(), original)
        self.assertIsNone(backend.ephe.current_config)

    def test_dignities_recompute_on_sect_flip_without_changing_planets(self):
        natal = natal_subject()
        natal.sun = get_kerykeion_point_from_degree(255.0, "Sun", "AstrologicalPoint")
        natal.is_diurnal = True
        day = calculate_essential_dignity("Sun", natal.sun.sign, natal.sun.element, natal.sun.position, True)
        night = calculate_essential_dignity("Sun", natal.sun.sign, natal.sun.element, natal.sun.position, False)
        self.assertNotEqual(day, night)
        for field, value in day.items():
            setattr(natal.sun, field, value)
        snapshot = natal.model_dump()
        with patch.object(backend.ephe, "azalt", return_value=(0.0, -10.0, -10.0)):
            moved = RelocatedChartFactory.relocate(natal, -33.8688, 151.2093)
        self.assertFalse(moved.is_diurnal)
        self.assertEqual(moved.sun.abs_pos, natal.sun.abs_pos)
        for field, value in night.items():
            self.assertEqual(getattr(moved.sun, field), value)
        self.assertEqual(natal.model_dump(), snapshot)

    def test_no_dignity_opt_in_remains_unenriched(self):
        natal = natal_subject()
        with patch("kerykeion.dignities.calculate_essential_dignity", side_effect=AssertionError("not opted in")):
            moved = RelocatedChartFactory.relocate(natal, -33.8688, 151.2093)
        self.assertIsNone(moved.sun.essential_dignity)
        self.assertIsNone(moved.sun.dignity_score)

    def test_sidereal_whole_sign_same_place_and_user_session_separation(self):
        for mode, extra in (("LAHIRI", {}), ("USER", {"custom_ayanamsa_t0": 2451545.0, "custom_ayanamsa_ayan_t0": 23.0})):
            with self.subTest(mode=mode):
                natal = natal_subject(zodiac_type="Sidereal", sidereal_mode=mode, houses_system_identifier="W", **extra)
                with patch.object(backend.ephe, "azalt", return_value=(0.0, 1.0, 1.0)):
                    moved = RelocatedChartFactory.relocate(natal, natal.lat, natal.lng)
                self.assertEqual(cusps_of(moved), cusps_of(natal))
                self.assertEqual(moved.sun.house, natal.sun.house)
                self.assertEqual(moved.sidereal_mode, mode)
                self.assertEqual(moved.custom_ayanamsa_t0, natal.custom_ayanamsa_t0)
                self.assertEqual(moved.custom_ayanamsa_ayan_t0, natal.custom_ayanamsa_ayan_t0)

    def test_polar_fallback_warning_replacement_and_requested_system(self):
        natal = natal_subject()
        with self.assertLogs("kerykeion.ephemeris_backend.backend", "WARNING") as logged:
            polar = RelocatedChartFactory.relocate(natal, 78.2233, 15.6333, "Longyearbyen")
        self.assertEqual(len(polar.polar_house_fallbacks), 1)
        fallback = polar.polar_house_fallbacks[0]
        self.assertIsInstance(fallback, PolarHouseFallbackModel)
        self.assertEqual(logged.output, ["WARNING:kerykeion.ephemeris_backend.backend:" + fallback.message])
        self.assertEqual((polar.lat, fallback.latitude, fallback.used_latitude), (78.2233,) * 3)
        self.assertEqual((polar.houses_system_identifier, fallback.requested_house_system_identifier,
                          fallback.used_house_system_identifier), ("P", "P", "O"))
        self.assertEqual(fallback.affects, ["house_cusps"])
        moved = RelocatedChartFactory.relocate(polar, 41.9, 12.5)
        self.assertEqual(moved.polar_house_fallbacks, [])
        self.assertEqual(moved.houses_system_identifier, "P")
        self.assertEqual(len(polar.polar_house_fallbacks), 1)

    def test_topocentric_and_latitude_refusals_precede_acquisition(self):
        natal = natal_subject()
        natal.perspective_type = "Topocentric"
        with patch.object(backend.ephe, "houses_ring") as houses, patch.object(backend.ephe, "azalt") as sun:
            with self.assertRaises(KerykeionException) as caught:
                RelocatedChartFactory.relocate(natal, 100.0, 0.0)
            self.assertEqual(str(caught.exception),
                             "Cannot relocate a Topocentric chart: its planetary positions embed the parallax of the natal observer, "
                             "so a coherent relocation would require recomputing the planets for the new observer. "
                             "Re-create the subject with the new coordinates (perspective_type='Topocentric') instead.")
            houses.assert_not_called()
            sun.assert_not_called()
            natal.perspective_type = "Apparent Geocentric"
            with self.assertRaisesRegex(KerykeionException, "Latitude 100 is out of range"):
                RelocatedChartFactory.relocate(natal, 100.0, 0.0)
            houses.assert_not_called()
            natal.houses_system_identifier = "é"
            with self.assertRaises(TypeError):
                RelocatedChartFactory.relocate(natal, 100.0, 0.0)
            houses.assert_not_called()
        with self.assertRaises(TypeError):
            RelocatedChartFactory.relocate(None, 0.0, 0.0)

    def test_required_house_failure_preserves_exception_input_and_session_cleanup(self):
        natal = natal_subject()
        snapshot = natal.model_dump()
        failure = RuntimeError("required houses failed")
        with patch.object(backend.ephe, "houses_ex2", side_effect=failure), \
                patch.object(backend.ephe, "azalt") as sun:
            with self.assertRaises(RuntimeError) as caught:
                RelocatedChartFactory.relocate(natal, 0.0, 0.0)
            self.assertIs(caught.exception, failure)
            sun.assert_not_called()
        self.assertEqual(natal.model_dump(), snapshot)
        self.assertIsNone(backend.ephe.current_config)

    def test_sect_failure_warns_once_and_defaults_to_day(self):
        natal = natal_subject()
        with patch.object(backend.ephe, "azalt", side_effect=RuntimeError("sect unavailable")), \
                self.assertLogs("kerykeion.astrological_subject.factory", "WARNING") as logged:
            moved = RelocatedChartFactory.relocate(natal, 0.0, 0.0)
        self.assertTrue(moved.is_diurnal)
        self.assertEqual(logged.output, [
            "WARNING:kerykeion.astrological_subject.factory:Could not compute Sun altitude for sect classification: "
            "sect unavailable. Defaulting to diurnal (day chart).",
        ])
        self.assertIsNone(backend.ephe.current_config)

    def test_invalid_timezone_precedes_sect_and_never_mutates_input(self):
        natal = natal_subject()
        snapshot = natal.model_dump()
        with patch.object(backend.ephe, "azalt") as sun:
            with self.assertRaises(KerykeionException) as caught:
                RelocatedChartFactory.relocate(natal, 0.0, 0.0, new_tz_str="No/Such_Zone")
            self.assertEqual(str(caught.exception),
                             "Unknown timezone: 'No/Such_Zone'. Use a valid IANA timezone name "
                             "(e.g. 'Europe/Rome', 'America/New_York').")
            sun.assert_not_called()
        self.assertEqual(natal.model_dump(), snapshot)

    def test_closed_handle_is_required_house_refusal_then_reopens(self):
        natal = natal_subject()
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            RelocatedChartFactory.relocate(natal, 0.0, 0.0)
        self.assertIsNone(backend.ephe.current_config)
        backend.ephe.reopen()
        self.assertIsInstance(RelocatedChartFactory.relocate(natal, 0.0, 0.0), AstrologicalSubjectModel)

    def test_bce_relocation_uses_longitude_lmt_with_or_without_named_zone(self):
        from test_differential_subjects import SubjectEphe, subject_provider

        forward, reverse = backend.ephe.julday, backend.ephe.revjul

        class CivilRelocationEphe(SubjectEphe):
            @staticmethod
            def julday(year, month, day, hour=0.0, calendar=1):
                return forward(year, month, day, hour, calendar)

            @staticmethod
            def revjul(jd, calendar=1):
                return reverse(jd, calendar)

        # The Base image covers the modern era. Keep native civil conversions
        # for this older date while supplying positions through the public seam.
        scope = subject_provider(CivilRelocationEphe()) if real_backend() == "libephemeris" else nullcontext()
        with scope:
            natal = natal_subject(year=-500, month=3, day=21, seconds=0)
            snapshot = natal.model_dump()
            bare = RelocatedChartFactory.relocate(natal, 35.6895, 139.6917)
            named = RelocatedChartFactory.relocate(natal, 35.6895, 139.6917, new_tz_str="Invalid/Anachronistic")
        for name in ("year", "month", "day", "hour", "minute", "iso_formatted_local_datetime", "day_of_week"):
            self.assertEqual(getattr(bare, name), getattr(named, name))
        # 12:00 at natal longitude 12.5 is 11:10 UTC; adding the new
        # whole-second LMT offset 09:18:46 gives 20:28:46, not :47.
        self.assertEqual(bare.iso_formatted_local_datetime, "-0500-03-21T20:28:46+09:18:46")
        self.assertEqual((bare.hour, bare.minute, bare.day_of_week), (20, 28, "Friday"))
        self.assertFalse(hasattr(bare, "seconds"))
        self.assertEqual(bare.tz_str, natal.tz_str)
        self.assertEqual(named.tz_str, "Invalid/Anachronistic")
        self.assertEqual((bare.julian_day, bare.iso_formatted_utc_datetime),
                         (natal.julian_day, natal.iso_formatted_utc_datetime))
        self.assertEqual(natal.model_dump(), snapshot)


    def test_explicit_leb_relocation_when_supplied(self):
        if LEB_FILE is None:
            self.skipTest("explicit --leb-file required")
        backend.ephe.select_leb(LEB_FILE)
        natal = natal_subject()
        moved = RelocatedChartFactory.relocate(natal, -33.8688, 151.2093)
        self.assertEqual(backend.ephe.selected_backend, "leb")
        self.assertEqual(moved.julian_day, natal.julian_day)
        self.assertEqual(moved.sun.abs_pos, natal.sun.abs_pos)
        ring = backend.ephe.houses_ring(natal.julian_day, -33.8688, 151.2093)
        self.assertEqual(cusps_of(moved), ring["cusps"])
        self.assertEqual(moved.is_diurnal, backend.ephe.sun_altitude(natal.julian_day, -33.8688, 151.2093) >= 0)




if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path)
    args, rest = parser.parse_known_args()
    LEB_FILE = args.leb_file
    unittest.main(argv=[sys.argv[0], *rest])
