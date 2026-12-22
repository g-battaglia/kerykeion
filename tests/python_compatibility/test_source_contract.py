"""Bounded behavioral characterization of the unchanged pinned Python package.

This is oracle evidence, not proof that the experimental native kernel passes
these contracts. The source archive is verified against git at the immutable
pin before import. No astronomical reference vectors are written to disk.
"""

import argparse
from copy import deepcopy
from datetime import datetime, timezone
import importlib.metadata
import inspect
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

PIN = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"
LOGGER = "kerykeion.astrological_subject.factory"


def verify_source(source, repository):
    """Verify the consumed source files, refusing a moving/oracle checkout."""
    for name in (
        "kerykeion/__init__.py", "kerykeion/astrological_subject/factory.py",
        "kerykeion/ephemeris_backend/backend.py", "kerykeion/schemas/models.py",
        "kerykeion/charts/drawer.py", "kerykeion/chart_data/factory.py",
        "kerykeion/utilities/core.py",
    ):
        original = subprocess.check_output(["git", "-C", str(repository), "show", f"{PIN}:{name}"])
        if (source / name).read_bytes() != original:
            raise RuntimeError(f"oracle source drift: {name}")
    if importlib.metadata.version("libephemeris") != "3.2.1":
        raise RuntimeError("oracle requires libephemeris==3.2.1")


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--source-root", type=Path, required=True)
parser.add_argument("--reference-repo", type=Path, required=True)
args, rest = parser.parse_known_args()
source_root = args.source_root.resolve(strict=True)
verify_source(source_root, args.reference_repo.resolve(strict=True))
sys.path.insert(0, str(source_root))
from kerykeion import AstrologicalSubjectFactory, ChartDataFactory, ChartDrawer  # noqa: E402
from kerykeion.astrological_subject import factory  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.schemas import KerykeionException  # noqa: E402
from kerykeion.settings.chart_defaults import DEFAULT_CELESTIAL_POINTS_SETTINGS  # noqa: E402
from kerykeion.utilities.core import format_degrees_below_bound  # noqa: E402

if Path(factory.__file__).resolve() != source_root / "kerykeion/astrological_subject/factory.py":
    raise RuntimeError("imported factory is not the verified oracle")


def birth_input():
    """Finite ordinary offline case; scalar astronomical outputs stay ephemeral."""
    return dict(name="Contract", year=2023, month=6, day=15, hour=14, minute=30,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False,
                active_points=["Sun", "Moon"])


class FrozenDateTime(datetime):
    """Deterministic current instant; the contract fills only omitted components."""

    @classmethod
    def now(cls, tz=None):
        fixed = cls(2031, 7, 8, 9, 10, 37, tzinfo=timezone.utc)
        return fixed.astimezone(tz) if tz is not None else fixed.replace(tzinfo=None)


class NoClockDateTime(datetime):
    """Keep calendar construction intact while forbidding ambient clock reads."""

    @classmethod
    def now(cls, tz=None):
        raise AssertionError("complete input must not read the clock")


class SourceContractTests(unittest.TestCase):
    """Named remaining ingress, projection and dispatch acceptance requirements."""

    def test_birth_signature_defaults_and_keyword_only_parameters(self):
        parameters = inspect.signature(AstrologicalSubjectFactory.from_birth_data).parameters
        self.assertEqual(parameters["name"].default, "Now")
        self.assertIs(parameters["online"].default, True)
        self.assertEqual(parameters["seconds"].default, 0)
        self.assertIs(parameters["seconds"].kind, inspect.Parameter.KEYWORD_ONLY)
        self.assertIsNone(parameters["_lmt_offset_seconds"].default)
        self.assertIsNone(parameters["active_points"].default)

    def test_seconds_none_uses_the_current_second_not_zero(self):
        with patch.object(factory, "datetime", FrozenDateTime):
            implicit = AstrologicalSubjectFactory.from_birth_data(**birth_input(), seconds=None)
            explicit = AstrologicalSubjectFactory.from_birth_data(**birth_input(), seconds=37)
        self.assertEqual(implicit.model_dump(), explicit.model_dump())
        self.assertTrue(implicit.iso_formatted_local_datetime.endswith("14:30:37+02:00"))

    def test_complete_civil_input_does_not_read_clock(self):
        with patch.object(factory, "datetime", NoClockDateTime):
            AstrologicalSubjectFactory.from_birth_data(**birth_input())

    def test_validation_precedence_rejects_point_selection_before_location(self):
        source = birth_input()
        source.update(active_points=[], tz_str="not/a/timezone", zodiac_type="invalid")
        with self.assertRaises(KerykeionException) as caught:
            AstrologicalSubjectFactory.from_birth_data(**source)
        self.assertIn("active_points", str(caught.exception))
        self.assertNotIn("timezone", str(caught.exception))

    def test_user_nakshatra_pair_is_validated_only_when_consulted(self):
        source = birth_input()
        source.update(nakshatra_ayanamsa="USER", calculate_nakshatra=False)
        AstrologicalSubjectFactory.from_birth_data(**source)
        source["calculate_nakshatra"] = True
        with self.assertRaises(KerykeionException) as caught:
            AstrologicalSubjectFactory.from_birth_data(**source)
        self.assertIn("custom_ayanamsa_t0", str(caught.exception))

    def test_public_ephe_is_the_patch_shared_actual_module(self):
        import libephemeris
        import kerykeion.ephemeris_backend as package
        self.assertIs(backend.ephe, libephemeris)
        self.assertIs(factory.ephe, backend.ephe)
        self.assertIs(package.ephe, backend.ephe)
        sentinel = object()
        with patch.object(backend.ephe, "_compatibility_sentinel", sentinel, create=True):
            self.assertIs(factory.ephe._compatibility_sentinel, sentinel)
            self.assertIs(package.ephe._compatibility_sentinel, sentinel)

    def test_sect_failure_warns_and_defaults_to_diurnal(self):
        # Synthetic backend failure isolates observable warning order/message;
        # no numerical correctness or engine capability is claimed here.
        with patch.object(factory.ephe, "calc_ut", side_effect=RuntimeError("contract refusal")):
            with self.assertLogs(LOGGER, "WARNING") as logs:
                assumed = AstrologicalSubjectFactory._compute_is_diurnal(2460111.0, 41.9, 12.5, 0.0)
        self.assertIs(assumed, True)
        self.assertEqual(logs.records[0].getMessage(),
                         "Could not compute Sun altitude for sect classification: contract refusal. "
                         "Defaulting to diurnal (day chart).")

    def test_pydantic_mutability_and_explicit_field_sets(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        self.assertIn("sun", subject.model_fields_set)
        self.assertIn("is_diurnal", subject.model_fields_set)
        self.assertIs(subject["sun"], subject.sun)
        subject["name"] = "Mutated"
        self.assertEqual(subject.name, "Mutated")
        subject.sun["speed"] = "not revalidated on assignment"
        self.assertEqual(subject.sun.speed, "not revalidated on assignment")
        self.assertIsNone(subject.get("missing", None))
        with self.assertWarns(UserWarning):
            document = subject.model_dump(exclude_none=True)
        self.assertNotIn("chiron", document)

    def test_drawer_copies_settings_shallowly_and_keeps_subject_identity(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        chart = ChartDataFactory.create_natal_chart_data(subject)
        settings = deepcopy(DEFAULT_CELESTIAL_POINTS_SETTINGS)
        settings[0]["extra_nested"] = nested = {"value": 1}
        drawer = ChartDrawer(chart, celestial_points_settings=settings)
        self.assertIs(drawer.chart_data, chart)
        self.assertIs(drawer.first_obj, subject)
        self.assertIsNot(drawer.planets_settings, settings)
        self.assertIsNot(drawer.planets_settings[0], settings[0])
        self.assertIs(drawer.planets_settings[0]["extra_nested"], nested)
        self.assertNotIn("is_active", settings[0])
        self.assertIs(drawer.planets_settings[0]["is_active"], True)

    def test_degree_formatting_near_ties_uses_exact_binary_rounding(self):
        for value, digits, expected in ((0.12345, 4, "0.1235"), (2.675, 2, "2.67"), (-2.675, 2, "-2.67")):
            self.assertEqual(format_degrees_below_bound(value, 30, digits), expected)


if __name__ == "__main__":
    unittest.main(argv=[sys.argv[0], *rest])
