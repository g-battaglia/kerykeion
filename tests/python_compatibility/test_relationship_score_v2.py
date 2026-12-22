"""Installed V2 defaults, numerical boundaries and complete result ownership.

Subjects come from existing stored fixtures. These tests perform no ephemeris
calculations and never create or modify LEB assets.
"""
import json
import math
from pathlib import Path
import random
import unittest
from typing import get_type_hints
from unittest.mock import patch

from pydantic import ValidationError

from kerykeion import RelationshipScoreFactory, RelationshipScoreFactoryV1, RelationshipScoreFactoryV2
from kerykeion.chart_data import ChartDataFactory
from kerykeion.relationship_score.v2 import score_positions
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.schemas.models import (
    AstrologicalSubjectModel, DualChartDataModel, RelationshipScoreV2Model,
    ScoreContactV2Model, ScoreMetadataV2Model,
)

ROOT = Path(__file__).resolve().parents[2]
A = dict(Sun=10.0, Moon=53.0, Ascendant=101.0, Venus=203.0, Mars=254.0)
B = dict(Sun=47.0, Moon=167.0, Ascendant=283.0, Venus=321.0, Mars=15.0)


def subjects():
    """Reuse unchanged natal inputs, without loading an astronomical engine."""
    return tuple(AstrologicalSubjectModel.model_validate_json(
        (ROOT / "validation/references/reference-chartdata" / name).read_text()
    ) for name in ("first_subject.json", "second_subject.json"))


def interval_score(a, b):
    """Independent interval oracle; not a published-output certification."""
    total, special_suns = 0, False
    pairs = [(i, j) for i in ("Sun", "Moon", "Ascendant") for j in ("Sun", "Moon", "Ascendant")]
    for one, two in pairs + [("Venus", "Mars"), ("Mars", "Venus")]:
        d = int(abs(a[one] - b[two]))
        if d > 190:
            d = 360 - d
        if {one, two} == {"Sun", "Moon"} and d <= 8:
            total += 11 if d <= 2 else 8
        elif one == two == "Sun" and (85 <= d <= 95 or 172 <= d <= 188):
            total += 11 if 88 <= d <= 92 or 178 <= d <= 182 else 8
            special_suns = True
        elif any(lo <= d <= hi for lo, hi in [(-8, 8), (28, 32), (43, 47), (57, 63), (85, 95), (113, 127), (133, 137), (172, 188)]):
            total += 4
    if not special_suns and (int(a["Sun"] / 30) - int(b["Sun"] / 30)) % 3 == 0:
        total += 5
    return total


class RelationshipV2Tests(unittest.TestCase):
    def test_v2_result_is_exported_by_identity(self):
        import kerykeion
        import kerykeion.relationship_score
        import kerykeion.schemas

        for module in (kerykeion, kerykeion.relationship_score, kerykeion.schemas):
            with self.subTest(module=module.__name__):
                self.assertIn("RelationshipScoreV2Model", module.__all__)
                self.assertIs(module.RelationshipScoreV2Model, RelationshipScoreV2Model)

    def test_explicit_v2_exposes_typed_read_only_snapshots_and_score(self):
        cls = RelationshipScoreFactoryV2
        first, second = subjects()
        factory = cls(first, second)
        for name, subject in (("first_subject", first), ("second_subject", second)):
            with self.subTest(name=name):
                field = getattr(cls, name)
                self.assertIsInstance(field, property)
                self.assertIsNone(field.fset)
                self.assertIs(get_type_hints(field.fget)["return"], AstrologicalSubjectModel)
                with self.assertRaises(AttributeError):
                    setattr(factory, name, subject)
                getattr(factory, name).name = "changed"
                self.assertEqual(getattr(factory, name), subject)
        self.assertIs(get_type_hints(cls.get_relationship_score)["return"], RelationshipScoreV2Model)

    def test_explicit_v2_never_reads_legacy_settings(self):
        def forbidden(_):
            self.fail("explicit V2 read a V1 setting")

        first, second = subjects()
        expected = RelationshipScoreFactory(first, second).get_relationship_score()
        with patch.object(RelationshipScoreFactoryV2, "MAJOR_ASPECTS", property(forbidden)), patch.object(
            RelationshipScoreFactoryV2, "SCORE_MAPPING", property(forbidden)
        ):
            factory = RelationshipScoreFactoryV2(first, second)
            self.assertEqual(factory.get_relationship_score(), expected)

    def test_public_factory_members_and_v2_model_configuration(self):
        first, second = subjects()
        for factory_type in (RelationshipScoreFactory, RelationshipScoreFactoryV2):
            with self.subTest(factory=factory_type.__name__):
                self.assertIs(factory_type.MAJOR_ASPECTS, RelationshipScoreFactoryV1.MAJOR_ASPECTS)
                self.assertIs(factory_type.SCORE_MAPPING, RelationshipScoreFactoryV1.SCORE_MAPPING)
                factory = factory_type(first, second)
                for getter, original in (("first_subject", first), ("second_subject", second)):
                    snapshot = getattr(factory, getter)
                    self.assertEqual(snapshot, original)
                    self.assertIsNot(snapshot, original)
                    self.assertIsNot(getattr(factory, getter), snapshot)
        for model in (RelationshipScoreV2Model, ScoreContactV2Model, ScoreMetadataV2Model):
            with self.subTest(model=model.__name__):
                self.assertEqual(model.model_config, {})

    def test_default_and_explicit_factories_are_v2(self):
        first, second = subjects()
        implicit = RelationshipScoreFactory(first, second).get_relationship_score()
        explicit = RelationshipScoreFactoryV2(first, second).get_relationship_score()
        self.assertIsInstance(implicit, RelationshipScoreV2Model)
        self.assertEqual(implicit, explicit)
        self.assertEqual(implicit.metadata.algorithm, "discepolo-score-v2")
        self.assertFalse(implicit.metadata.reference_verified)

    def test_v2_requires_active_points_even_when_their_coordinates_exist(self):
        required = ("Sun", "Moon", "Ascendant", "Venus", "Mars")
        for point in required:
            first, second = subjects()
            self.assertIsNotNone(getattr(second, point.lower()))
            second.active_points.remove(point)
            with self.subTest(point=point), self.assertRaisesRegex(
                KerykeionException, rf"requires {point} in both subjects' active_points",
            ):
                RelationshipScoreFactoryV2(first, second).get_relationship_score()

    def test_v2_snapshots_keep_unscored_fields_without_sharing_mutations(self):
        first, second = subjects()
        factory = RelationshipScoreFactoryV2(first, second)
        expected = factory.get_relationship_score()
        chart = ChartDataFactory.create_synastry_chart_data(first, second)
        self.assertEqual(chart.relationship_score.model_dump_json(), expected.model_dump_json())
        self.assertEqual(chart.relationship_score.model_fields_set, expected.model_fields_set)
        # Jupiter and the point order are part of the public subjects, not the five scoring inputs.
        first.jupiter.abs_pos += 1
        second.active_points.reverse()
        for result in (chart.relationship_score, factory.get_relationship_score()):
            self.assertEqual(result, expected)
            result.subjects[0].jupiter.abs_pos += 2
            result.subjects[1].active_points.clear()
        self.assertEqual(factory.get_relationship_score(), expected)
        self.assertEqual(factory.second_subject.active_points, expected.subjects[1].active_points)

    def test_v2_snapshots_preserve_unset_fields_and_independent_containers(self):
        first, second = subjects()
        first.model_fields_set.discard("active_points")
        first.sun.model_fields_set.discard("abs_pos")
        factory = RelationshipScoreFactoryV2(first, second)
        for copy in (factory.first_subject, factory.get_relationship_score().subjects[0]):
            self.assertEqual(copy.model_dump_json(exclude_unset=True), first.model_dump_json(exclude_unset=True))
            self.assertEqual(copy.model_fields_set, first.model_fields_set)
            self.assertEqual(copy.sun.model_fields_set, first.sun.model_fields_set)
            self.assertIsNot(copy.model_fields_set, first.model_fields_set)
            self.assertIsNot(copy.sun.model_fields_set, first.sun.model_fields_set)
            for name, child in first:
                if isinstance(child, list) or hasattr(child, "model_fields_set"):
                    self.assertIsNot(getattr(copy, name), child, name)
            copy.sun.model_fields_set.clear()
            copy.model_fields_set.clear()
        self.assertEqual(factory.first_subject.sun.model_fields_set, first.sun.model_fields_set)
        self.assertEqual(factory.first_subject.model_fields_set, first.model_fields_set)

    def test_v2_synastry_copies_declared_fields_without_python_iteration(self):
        from kerykeion import _native
        from tools.perf.python_calls import NativeCallCounter

        first, second = subjects()
        with NativeCallCounter(_native) as counter:
            chart = counter.call(ChartDataFactory.create_synastry_chart_data, first, second)
        self.assertIsInstance(chart.relationship_score, RelationshipScoreV2Model)
        profile = counter.result()
        self.assertTrue(profile["coverage_passed"])
        self.assertEqual(profile["violation_count"], 0, profile["violations"])

    def test_v2_unvalidated_updates_do_not_leak_mutable_data(self):
        # model_copy(update=...) can store data outside the declared field list.
        # Neither the subject nor a nested point may share it with the caller.
        for owner in ("subject", "point"):
            first, second = subjects()
            notes = ["original"]
            if owner == "subject":
                first = first.model_copy(update={"notes": notes})
            else:
                first.jupiter = first.jupiter.model_copy(update={"notes": notes})
            factory = RelationshipScoreFactoryV2(first, second)
            notes.clear()
            with self.subTest(owner=owner):
                for _ in range(2):
                    copy = factory.first_subject
                    target = copy if owner == "subject" else copy.jupiter
                    self.assertEqual(target.notes, ["original"])
                    target.notes.clear()

    def test_v2_snapshots_keep_internal_aliases_but_not_input_references(self):
        first, second = subjects()
        first.fixed_stars = [first.jupiter]
        factory = RelationshipScoreFactoryV2(first, second)
        copy = factory.first_subject
        self.assertIs(copy.fixed_stars[0], copy.jupiter)
        self.assertIsNot(copy.jupiter, first.jupiter)
        copy.fixed_stars[0].abs_pos += 1
        self.assertEqual(factory.first_subject.jupiter.abs_pos, first.jupiter.abs_pos)

    def test_v2_copies_point_subclasses_with_mutable_fields(self):
        first, second = subjects()

        class AnnotatedPoint(type(first.jupiter)):
            notes: list[str]

        first.jupiter = AnnotatedPoint(**first.jupiter.model_dump(), notes=["original"])
        factory = RelationshipScoreFactoryV2(first, second)
        first.jupiter.notes.clear()
        copy = factory.get_relationship_score().subjects[0]
        self.assertEqual(copy.jupiter.notes, ["original"])
        copy.jupiter.notes.append("changed")
        self.assertEqual(factory.first_subject.jupiter.notes, ["original"])

    def test_v2_rejects_mixed_frames_before_reading_positions(self):
        first, second = subjects()
        second.perspective_type = "Heliocentric"
        second.mars = None
        with self.assertRaisesRegex(KerykeionException, "same perspective_type"):
            RelationshipScoreFactoryV2(first, second)

    def test_v2_rejects_invalid_stored_longitudes_before_scoring(self):
        for value in (True, "10", math.inf, math.nan, -0.01, 360.0):
            first, second = subjects()
            second.mars.abs_pos = value
            with self.subTest(value=value), self.assertRaisesRegex(KerykeionException, "Invalid Mars longitude"):
                RelationshipScoreFactoryV2(first, second)

    def test_v1_is_explicit_and_keeps_legacy_options(self):
        first, second = subjects()
        a = RelationshipScoreFactory(first, second, False, axis_orb_limit=1.5, score_version="v1").get_relationship_score()
        b = RelationshipScoreFactoryV1(first, second, False, axis_orb_limit=1.5).get_relationship_score()
        self.assertEqual(a, b)
        self.assertNotIsInstance(a, RelationshipScoreV2Model)
        self.assertNotIn("metadata", a.model_dump())

    def test_v1_publishes_complete_results_before_debug_callbacks(self):
        first, _ = subjects()
        expected = RelationshipScoreFactoryV1(first, first).get_relationship_score()
        for factory_type, options in (
            (RelationshipScoreFactory, {"score_version": "v1"}),
            (RelationshipScoreFactoryV1, {}),
        ):
            with self.subTest(factory=factory_type.__name__):
                factory = factory_type(first, first, **options)
                with patch("logging.debug", side_effect=RuntimeError("debug hook")):
                    with self.assertRaisesRegex(RuntimeError, "debug hook"):
                        factory.get_relationship_score()
                self.assertEqual(factory.score_value, expected.score_value)
                self.assertEqual(factory.relationship_score_aspects, expected.aspects)
                self.assertEqual(factory.score_breakdown, expected.score_breakdown)
                result = factory.get_relationship_score()
                self.assertEqual(result, expected)
                self.assertIsNot(factory.score_breakdown, result.score_breakdown)
                self.assertIsNot(factory.relationship_score_aspects, result.aspects)

    def test_v2_does_not_publish_v1_fields(self):
        for kind in (RelationshipScoreFactory, RelationshipScoreFactoryV2):
            factory = kind(*subjects())
            factory.get_relationship_score()
            for name in ("use_only_major_aspects", "relationship_score_aspects", "score_breakdown", "score_value"):
                with self.subTest(factory=kind.__name__, field=name):
                    self.assertFalse(hasattr(factory, name))

    def test_v1_validates_the_selected_description_as_a_canonical_field(self):
        first, second = subjects()
        description = "Unrecognized score description"
        # This finite upper band selects the supplied literal for the fixtures.
        mapping = [(description, 1000.0)]

        def assert_description_error(operation):
            with self.assertRaises(ValidationError) as captured:
                operation()
            self.assertEqual(captured.exception.title, "RelationshipScoreModel")
            (error,) = captured.exception.errors(include_url=False)
            self.assertEqual(
                (error["type"], error["loc"], error["input"]),
                ("literal_error", ("score_description",), description),
            )

        for factory_type, options in (
            (RelationshipScoreFactory, {"score_version": "v1"}),
            (RelationshipScoreFactoryV1, {}),
        ):
            with self.subTest(factory=factory_type.__name__):
                factory = factory_type(first, second, **options)
                with patch.object(factory_type, "SCORE_MAPPING", mapping):
                    assert_description_error(factory.get_relationship_score)
                    factory.first_subject = first.model_copy(update={"sun": None})
                    with self.assertRaisesRegex(
                        KerykeionException, "requires both subjects to include the Sun",
                    ):
                        factory.get_relationship_score()

        with patch.object(RelationshipScoreFactory, "SCORE_MAPPING", mapping):
            for name, operation in (
                ("create_chart_data", lambda: ChartDataFactory.create_chart_data(
                    "Synastry", first, second, include_relationship_score=True, score_version="v1",
                )),
                ("create_synastry_chart_data", lambda: ChartDataFactory.create_synastry_chart_data(
                    first, second, score_version="v1",
                )),
            ):
                with self.subTest(factory=name):
                    assert_description_error(operation)
            with self.assertRaisesRegex(KerykeionException, "Second subject is required"):
                ChartDataFactory.create_chart_data(
                    "Synastry", first, include_relationship_score=True, score_version="v1",
                )
            self.assertIsNone(ChartDataFactory.create_synastry_chart_data(
                first, second, include_relationship_score=False, score_version="v1",
            ).relationship_score)

    def test_v1_only_options_do_not_silently_change_v2(self):
        first, second = subjects()
        for kwargs in ({"use_only_major_aspects": True}, {"use_only_major_aspects": False}, {"axis_orb_limit": 1.5}, {"score_version": "v3"}):
            with self.subTest(kwargs=kwargs), self.assertRaises(KerykeionException):
                RelationshipScoreFactory(first, second, **kwargs)

    def test_all_profile_orb_edges_and_adjacent_floats(self):
        for name, angle, orb in [("conjunction", 0, 8), ("semi-sextile", 30, 2), ("semi-square", 45, 2), ("sextile", 60, 3), ("square", 90, 5), ("trine", 120, 7), ("sesquiquadrate", 135, 2), ("opposition", 180, 8)]:
            for raw in [angle, angle + orb, math.nextafter(float(angle + orb + 1), -math.inf)]:
                result = score_positions(dict(A, Moon=0), dict(B, Moon=raw))
                contact = [c for c in result.contacts if c.p1_name == c.p2_name == "Moon"]
                self.assertEqual([c.aspect for c in contact], [name])
            result = score_positions(dict(A, Moon=0), dict(B, Moon=angle + orb + 1))
            self.assertFalse([c for c in result.contacts if c.p1_name == c.p2_name == "Moon"])

    def test_quantization_does_not_modify_physical_values(self):
        result = score_positions(dict(A, Sun=0), dict(B, Moon=2.99))
        row = next(c for c in result.contacts if (c.p1_name, c.p2_name) == ("Sun", "Moon"))
        self.assertEqual((row.points, row.scoring_orbit, row.orbit), (11, 2, 2.99))
        result = score_positions(dict(A, Moon=0), dict(B, Moon=359.9))
        row = next(c for c in result.contacts if c.p1_name == c.p2_name == "Moon")
        self.assertEqual(row.scoring_distance, 1)
        self.assertEqual(row.distance, 360 - 359.9)
        for aspect, contact in zip(result.aspects, result.contacts):
            self.assertEqual(aspect.orbit, contact.orbit)

    def test_500_seeded_pairs_match_independent_intervals(self):
        rng = random.Random(936275)
        for _ in range(500):
            a, b = ({p: rng.uniform(0, 359.999999) for p in A} for _ in range(2))
            result = score_positions(a, b)
            self.assertEqual(result.score_value, interval_score(a, b))
            self.assertEqual(result.score_value, score_positions(b, a).score_value)
            self.assertEqual(result.score_value, sum(row.points for row in result.score_breakdown))
            self.assertEqual(len(result.contacts), len({(row.p1_name, row.p2_name) for row in result.contacts}))

    def test_144_sign_pairs_and_destiny_suppression(self):
        for one in range(12):
            for two in range(12):
                result = score_positions(dict(A, Sun=one * 30 + 1), dict(B, Sun=two * 30 + 20))
                self.assertEqual(result.is_destiny_sign, (one - two) % 3 == 0)
                self.assertEqual(result.destiny_bonus_awarded, result.is_destiny_sign)
                self.assertFalse(result.destiny_bonus_suppressed)
        result = score_positions(dict(A, Sun=0), dict(B, Sun=90))
        self.assertTrue(result.is_destiny_sign and result.destiny_bonus_suppressed)
        self.assertFalse(result.destiny_bonus_awarded)

    def test_invalid_positions_names_and_frames_fail_clearly(self):
        for bad in [None, 42, "positions"]:
            with self.subTest(bad=bad), self.assertRaises(KerykeionException):
                score_positions(bad, B)
        for point in A:
            missing = dict(A)
            del missing[point]
            with self.assertRaises(KerykeionException):
                score_positions(missing, B)
            for bad in [True, None, "10", math.nan, math.inf, -0.01, 360]:
                with self.subTest(point=point, bad=bad), self.assertRaises(KerykeionException):
                    score_positions(dict(A, **{point: bad}), B)
        for names in [("A",), ("A", "B", "C"), (None, "B")]:
            with self.assertRaises(KerykeionException):
                score_positions(A, B, subject_names=names)
        first, second = subjects()
        for changes in [{"zodiac_type": "Sidereal"}, {"perspective_type": "Heliocentric"}, {"moon": None}]:
            with self.assertRaises(KerykeionException):
                RelationshipScoreFactory(first, second.model_copy(update=changes))

    def test_snapshot_getters_and_repeated_results_are_independent(self):
        first, second = subjects()
        factory = RelationshipScoreFactory(first, second)
        original = factory.get_relationship_score()
        self.assertEqual(original.subjects[0].model_fields_set, first.model_fields_set)
        self.assertEqual(original.subjects[0].sun.model_fields_set, first.sun.model_fields_set)
        first.sun.abs_pos = 0
        exposed = factory.first_subject
        exposed.sun.abs_pos = 0
        mutated = factory.get_relationship_score()
        mutated.positions[0]["Sun"] = 0
        mutated.score_breakdown.clear()
        mutated.metadata.aspect_orbs["sextile"] = 99
        self.assertEqual(factory.get_relationship_score(), original)
        with self.assertRaises(AttributeError):
            factory.first_subject = second

    def test_chart_default_nested_json_and_explicit_v1(self):
        first, second = subjects()
        chart = ChartDataFactory.create_synastry_chart_data(first, second)
        self.assertIsInstance(chart.relationship_score, RelationshipScoreV2Model)
        self.assertEqual(chart.relationship_score, RelationshipScoreFactory(first, second).get_relationship_score())
        self.assertIs(chart.first_subject, first)
        self.assertIsNot(chart.relationship_score.subjects[0], first)
        self.assertIn("contacts", chart.model_dump()["relationship_score"])
        self.assertEqual(DualChartDataModel.model_validate_json(chart.model_dump_json()), chart)
        legacy = ChartDataFactory.create_synastry_chart_data(first, second, score_version="v1")
        self.assertEqual(legacy.relationship_score, RelationshipScoreFactoryV1(first, second).get_relationship_score())
        self.assertNotIn("metadata", legacy.model_dump()["relationship_score"])

    def test_disabled_score_does_not_validate_v2_inputs(self):
        first, second = subjects()
        first.moon = None
        chart = ChartDataFactory.create_synastry_chart_data(first, second, include_relationship_score=False)
        self.assertIsNone(chart.relationship_score)

    def test_report_context_and_svg_display_the_selected_result(self):
        from kerykeion import ChartDrawer, ReportGenerator
        from kerykeion.context import dual_chart_data_to_context
        first, second = subjects()
        for version in ("v1", "v2"):
            chart = ChartDataFactory.create_synastry_chart_data(first, second, score_version=version)
            before = chart.relationship_score.model_dump()
            report = ReportGenerator(chart).generate_report()
            self.assertIn("Relationship Score Summary", report)
            self.assertIn(chart.relationship_score.score_description, report)
            context = dual_chart_data_to_context(chart)
            self.assertIn(f'<relationship_score value="{chart.relationship_score.score_value}"', context)
            svg = ChartDrawer(chart, show_relationship_score=True).generate_svg_string()
            self.assertIn(f"Relationship Score: {chart.relationship_score.score_value}", svg)
            self.assertEqual(chart.relationship_score.model_dump(), before)

    def test_v2_ignores_v1_settings_and_chart_display_orbs(self):
        from kerykeion.relationship_score import factory as settings
        first, second = subjects()
        expected = RelationshipScoreFactory(first, second).get_relationship_score()
        with patch.object(settings, "DESTINY_SIGN_POINTS", "unused"):
            self.assertEqual(RelationshipScoreFactory(first, second).get_relationship_score(), expected)
            chart = ChartDataFactory.create_synastry_chart_data(first, second, active_aspects=[])
            self.assertEqual(chart.relationship_score, expected)

    def test_result_json_is_reproducible_and_input_maps_are_not_retained(self):
        a, b = dict(A), dict(B)
        result = score_positions(a, b, subject_names=("A\nB", "Second"))
        self.assertEqual(type(result).model_validate_json(result.model_dump_json()), result)
        result.positions[0]["Sun"] = 300
        self.assertEqual(a, A)
        self.assertEqual(b, B)
        self.assertEqual(result.metadata.evaluated_pairs, 11)

    def test_metadata_field_set_matches_explicit_constructor_inputs(self):
        result = score_positions(A, B)
        self.assertEqual(result.metadata.model_fields_set, {"aspect_orbs", "point_awards", "tight_orb", "wrap_threshold", "evaluated_pairs"})
        self.assertNotIn("algorithm", result.metadata.model_dump(exclude_unset=True))

    def test_incomplete_v2_metadata_never_falls_back_to_v1(self):
        first, second = subjects()
        raw = ChartDataFactory.create_synastry_chart_data(first, second).model_dump()
        del raw["relationship_score"]["metadata"]["point_awards"]
        with self.assertRaises(ValueError):
            DualChartDataModel.model_validate(raw)

    def test_stored_result_maps_are_metadata_not_new_calculation_inputs(self):
        result = score_positions(A, B).model_dump()
        result["positions"] = [{"Recorded": -10.5}]
        result["subject_names"] = ["Stored"]
        result["metadata"]["aspect_orbs"] = {"custom": 0.25}
        result["metadata"]["point_awards"] = {"custom": -3}
        result["metadata"]["evaluated_pairs"] = -1
        restored = RelationshipScoreV2Model.model_validate(result)
        self.assertEqual(restored.positions, result["positions"])
        first, second = subjects()
        chart = ChartDataFactory.create_synastry_chart_data(first, second).model_dump()
        chart["relationship_score"] = restored.model_dump()
        self.assertEqual(DualChartDataModel.model_validate(chart).relationship_score, restored)


if __name__ == "__main__":
    unittest.main()
