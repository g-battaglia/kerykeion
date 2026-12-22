"""Typed public constructor/getter paths without private helper emulation."""
import json
from pathlib import Path
import unittest
from unittest.mock import patch
from kerykeion import _native
from kerykeion.relationship_score import RelationshipScoreFactoryV1 as RelationshipScoreFactory
from kerykeion.relationship_score import factory as settings
from kerykeion.schemas.models import AstrologicalSubjectModel

class NativeSignal(Exception): pass

class NativeRelationshipTests(unittest.TestCase):
    def subjects(self):
        data = json.loads((Path(__file__).resolve().parents[2] / "validation/references/reference-chartdata/first_subject.json").read_text())
        return (AstrologicalSubjectModel.model_validate(data), AstrologicalSubjectModel.model_validate(data))

    def test_constructor_and_getter_are_explicit_native_delegates(self):
        first, second = self.subjects()
        with patch.object(_native, "relationship_score_initialize", side_effect=NativeSignal) as call:
            with self.assertRaises(NativeSignal): RelationshipScoreFactory(first, second, False, axis_orb_limit=1.0)
        arguments = call.call_args.kwargs
        self.assertIs(arguments["first"], first)
        self.assertIs(arguments["second"], second)
        self.assertEqual((arguments["major"], arguments["axis"]), (False, 1.0))
        self.assertIs(arguments["active"], settings.DISCEPOLO_SCORE_ACTIVE_ASPECTS)
        factory = RelationshipScoreFactory(first, second)
        with patch.object(_native, "relationship_score_compute", side_effect=NativeSignal) as call:
            with self.assertRaises(NativeSignal):
                factory.get_relationship_score()
        arguments = call.call_args.kwargs
        self.assertIs(arguments["state"], factory._state)
        self.assertEqual({
            key: arguments[key]
            for key in ("major", "destiny_sign_points", "high_precision_orbit_threshold",
                        "major_points_high_precision", "major_points_standard", "minor_points",
                        "sun_ascendant_points", "moon_ascendant_points", "venus_mars_points")
        }, {
            "major": True,
            "destiny_sign_points": settings.DESTINY_SIGN_POINTS,
            "high_precision_orbit_threshold": settings.HIGH_PRECISION_ORBIT_THRESHOLD,
            "major_points_high_precision": settings.MAJOR_ASPECT_POINTS_HIGH_PRECISION,
            "major_points_standard": settings.MAJOR_ASPECT_POINTS_STANDARD,
            "minor_points": settings.MINOR_ASPECT_POINTS,
            "sun_ascendant_points": settings.SUN_ASCENDANT_ASPECT_POINTS,
            "moon_ascendant_points": settings.MOON_ASCENDANT_ASPECT_POINTS,
            "venus_mars_points": settings.VENUS_MARS_ASPECT_POINTS,
        })

    def test_builtin_aspects_never_reenter_the_python_factory(self):
        first, second = self.subjects()
        with patch("kerykeion.aspects.AspectsFactory.dual_chart_aspects", side_effect=AssertionError("Python computation")):
            factory = RelationshipScoreFactory(first, second)
            once = factory.get_relationship_score()
        self.assertGreater(len(once.aspects), 0)
        self.assertIs(once.subjects[0], first)
        self.assertEqual(sum(row.points for row in once.score_breakdown), once.score_value)

    def test_public_mutations_and_constructor_aspects_have_separate_lifetimes(self):
        first, second = self.subjects()
        factory = RelationshipScoreFactory(first, second)
        before = factory.get_relationship_score()
        first.sun.abs_pos = (first.sun.abs_pos + 91.0) % 360
        after = factory.get_relationship_score()
        self.assertEqual(before.aspects, after.aspects)
        first.sun = None
        with self.assertRaisesRegex(Exception, "requires both subjects to include the Sun"):
            factory.get_relationship_score()

if __name__ == "__main__": unittest.main()
