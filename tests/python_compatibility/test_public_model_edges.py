"""Installed canonical-model validator/helper edge checks.

Exercises validator/helper edges of canonical schema classes that the
existing installed suites leave unexercised, through the installed wheel:
pre-a91 lunar-phase backfill derivation, void-of-course degree guards,
timezone-aware sun-info validation, sidereal/USER model invariants,
consulted-only USER nakshatra validation on the public factory, subject
helper/property shapes and subscript/dump parity mirroring the pinned
source-contract expectations. No Python astronomy engine is imported;
all cases are offline and deterministic.
"""

import argparse
import importlib.abc
import sys
import unittest
from datetime import datetime, timezone
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory  # noqa: E402
from kerykeion.schemas import models as schema_models  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.utilities.core import (  # noqa: E402
    lunar_major_phase_from_degrees,
    lunar_stage_from_degrees,
)
from pydantic import ValidationError  # noqa: E402


def birth_input():
    """Finite ordinary offline case; scalar astronomical outputs stay ephemeral."""
    return dict(name="Edges", year=2023, month=6, day=15, hour=14, minute=30,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False,
                active_points=["Sun", "Moon"])


class FrozenDateTime(datetime):
    """Deterministic current instant; complete input must not read the clock."""

    @classmethod
    def now(cls, tz=None):
        raise AssertionError("complete input must not read the clock")


class PublicModelEdgesTests(unittest.TestCase):
    """Validator/helper edges over the installed wheel."""

    def test_composite_and_return_report_actual_house_system(self):
        fallback = schema_models.PolarHouseFallbackModel(
            strategy="substitute_system", requested_house_system_identifier="P",
            requested_house_system_name="Placidus", used_house_system_identifier="O",
            used_house_system_name="Porphyry", latitude=70.0, used_latitude=70.0,
            message="Owned fallback",
        )
        for model in (schema_models.CompositeSubjectModel, schema_models.PlanetReturnModel):
            with self.subTest(model=model.__name__):
                subject = model.model_construct(houses_system_identifier="P", houses_system_name="Placidus")
                self.assertEqual(subject.effective_houses_system_identifier, "P")
                self.assertEqual(subject.effective_houses_system_name, "Placidus")
                subject.polar_house_fallbacks = [fallback]
                self.assertEqual(subject.effective_houses_system_identifier, "O")
                self.assertEqual(subject.effective_houses_system_name, "Porphyry")

    def test_lunar_phase_backfill_derives_exact_facade_values(self):
        for degrees in (0.0, 10.0, 95.0, 180.0, 328.72461552483696, 359.9):
            with self.subTest(degrees=degrees):
                payload = {
                    "degrees_between_s_m": degrees,
                    "moon_phase": 1,
                    "moon_emoji": "🌑",
                    "moon_phase_name": "New Moon",
                }
                derived = schema_models.LunarPhaseModel(**payload)
                self.assertEqual(
                    derived.major_phase, lunar_major_phase_from_degrees(degrees)
                )
                self.assertEqual(derived.stage, lunar_stage_from_degrees(degrees))
        explicit = schema_models.LunarPhaseModel(
            degrees_between_s_m=10.0,
            moon_phase=1,
            moon_emoji="🌑",
            moon_phase_name="New Moon",
            major_phase="New Moon",
            stage="waxing",
        )
        self.assertEqual(explicit.major_phase, "New Moon")
        self.assertEqual(explicit.stage, "waxing")

    def test_voc_aspect_accepts_each_exact_angle(self):
        expected = {
            "conjunction": 0.0,
            "sextile": 60.0,
            "square": 90.0,
            "trine": 120.0,
            "opposition": 180.0,
        }
        exact = datetime(2023, 6, 15, 12, 0, tzinfo=timezone.utc)
        for aspect, angle in expected.items():
            with self.subTest(aspect=aspect):
                model = schema_models.VoidOfCourseAspectModel(
                    planet="Sun", aspect=aspect,
                    aspect_degrees=angle, exact_time=exact,
                )
                self.assertEqual(model.aspect_degrees, angle)

    def test_voc_aspect_rejects_mismatched_degrees(self):
        exact = datetime(2023, 6, 15, 12, 0, tzinfo=timezone.utc)
        with self.assertRaises(ValidationError) as caught:
            schema_models.VoidOfCourseAspectModel(
                planet="Mars", aspect="square",
                aspect_degrees=120.0, exact_time=exact,
            )
        self.assertIn("90", str(caught.exception))

    def test_sun_info_requires_aware_datetimes(self):
        aware = datetime(2023, 6, 15, 5, 30, tzinfo=timezone.utc)
        naive = datetime(2023, 6, 15, 5, 30)
        self.assertIsNotNone(
            schema_models.MoonPhaseSunInfoModel(sunrise=aware, sunset=None)
        )
        self.assertIsNotNone(schema_models.MoonPhaseSunInfoModel())
        with self.assertRaises(ValidationError) as caught:
            schema_models.MoonPhaseSunInfoModel(sunrise=naive)
        self.assertIn("timezone-aware", str(caught.exception))

    def test_base_model_requires_sidereal_mode(self):
        from kerykeion.astrological_subject import factory

        with patch.object(factory, "datetime", FrozenDateTime):
            payload = AstrologicalSubjectFactory.from_birth_data(
                **birth_input()
            ).model_dump()
        payload.update(zodiac_type="Sidereal", sidereal_mode=None)
        with self.assertRaises(ValidationError) as caught:
            schema_models.AstrologicalSubjectModel(**payload)
        self.assertIn("sidereal_mode", str(caught.exception))
        payload.update(sidereal_mode="LAHIRI")
        direct = schema_models.AstrologicalSubjectModel(**payload)
        self.assertEqual(direct.sidereal_mode, "LAHIRI")

    def test_base_model_user_requires_the_full_pair(self):
        from kerykeion.astrological_subject import factory

        with patch.object(factory, "datetime", FrozenDateTime):
            payload = AstrologicalSubjectFactory.from_birth_data(
                **birth_input()
            ).model_dump()
        payload.update(
            zodiac_type="Sidereal", sidereal_mode="USER",
            custom_ayanamsa_t0=None, custom_ayanamsa_ayan_t0=None,
        )
        with self.assertRaises(ValidationError) as caught:
            schema_models.AstrologicalSubjectModel(**payload)
        self.assertIn("custom_ayanamsa_t0", str(caught.exception))
        payload.update(custom_ayanamsa_t0=2460111.0)
        with self.assertRaises(ValidationError) as caught:
            schema_models.AstrologicalSubjectModel(**payload)
        self.assertIn("both required when sidereal_mode is 'USER'", str(caught.exception))
        payload.update(sidereal_mode="LAHIRI")
        with self.assertRaises(ValidationError) as caught:
            schema_models.AstrologicalSubjectModel(**payload)
        self.assertIn("both set or both None", str(caught.exception))

    def test_user_nakshatra_pair_validated_only_when_consulted(self):
        from kerykeion.astrological_subject import factory

        with patch.object(factory, "datetime", FrozenDateTime):
            source = birth_input()
            source.update(nakshatra_ayanamsa="USER", calculate_nakshatra=False)
            AstrologicalSubjectFactory.from_birth_data(**source)
            source["calculate_nakshatra"] = True
            with self.assertRaises(KerykeionException) as caught:
                AstrologicalSubjectFactory.from_birth_data(**source)
        self.assertIn("custom_ayanamsa_t0", str(caught.exception))

    def test_subject_helper_and_property_shapes(self):
        from kerykeion.astrological_subject import factory

        with patch.object(factory, "datetime", FrozenDateTime):
            subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        self.assertIsNone(subject.find_fixed_star("Sirius"))
        self.assertEqual(subject.effective_houses_system_identifier, "P")
        self.assertEqual(
            subject.effective_houses_system_name, subject.houses_system_name
        )
        self.assertEqual(subject.polar_house_fallbacks, [])
        self.assertIsNone(subject.get("missing", None))

    def test_mutation_and_dump_parity(self):
        from kerykeion.astrological_subject import factory

        with patch.object(factory, "datetime", FrozenDateTime):
            subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        self.assertIn("sun", subject.model_fields_set)
        self.assertIn("is_diurnal", subject.model_fields_set)
        self.assertIs(subject["sun"], subject.sun)
        subject["name"] = "Mutated"
        self.assertEqual(subject.name, "Mutated")
        subject.sun["speed"] = "not revalidated on assignment"
        self.assertEqual(subject.sun.speed, "not revalidated on assignment")
        with self.assertWarns(UserWarning):
            document = subject.model_dump(exclude_none=True)
        self.assertNotIn("chiron", document)

    def test_complete_civil_input_does_not_read_clock(self):
        from kerykeion.astrological_subject import factory

        with patch.object(factory, "datetime", FrozenDateTime):
            AstrologicalSubjectFactory.from_birth_data(**birth_input())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    _, rest = parser.parse_known_args()
    unittest.main(argv=[sys.argv[0], *rest])
