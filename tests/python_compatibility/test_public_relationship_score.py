"""Installed public relationship-score checks, not full Python 1:1 acceptance.

Exercises the public ``kerykeion.relationship_score`` ingress through the
installed wheel: export surface (factory plus top-level re-export), live
offline Discepolo scoring, destiny-sign rule, breakdown/total consistency,
major-only filtering order, reentrant calls, mixed-frame refusal and the
documented missing-Sun failure. No Python astronomy engine is imported;
the overlay rides on the already-served synastry-aspect path, which is not
default LibEphemeris parity. Remaining families (primary directions,
astro-cartography and the other mapped families) stay open.
"""

import importlib.abc
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
import kerykeion  # noqa: E402
import kerykeion.relationship_score  # noqa: E402
from kerykeion.relationship_score import RelationshipScoreFactoryV1 as RelationshipScoreFactory  # noqa: E402
from kerykeion.relationship_score.factory import (  # noqa: E402
    RelationshipScoreFactoryV1 as DirectFactory,
)


def make_subject(name, day):
    from kerykeion import AstrologicalSubjectFactory

    return AstrologicalSubjectFactory.from_birth_data(
        name, 1990, 6, day, 14, 30, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )


class PublicRelationshipScoreTests(unittest.TestCase):
    """Public relationship-score ingress preserves the pinned overlay contract."""

    def test_export_surface(self):
        self.assertIs(RelationshipScoreFactory, DirectFactory)
        self.assertIs(kerykeion.RelationshipScoreFactoryV1, RelationshipScoreFactory)
        self.assertIn("RelationshipScoreFactory", kerykeion.__all__)
        self.assertEqual(
            list(kerykeion.relationship_score.__all__),
            ["RelationshipScoreFactory", "RelationshipScoreV2Model", "ScoreContactV2Model",
             "ScoreMetadataV2Model", "RelationshipScoreFactoryV1", "RelationshipScoreFactoryV2"],
        )

    def test_factory_reexports_keep_their_owners_and_version_boundaries(self):
        from kerykeion import relationship_score
        from kerykeion.relationship_score import factory, v2

        for name in ("RelationshipScoreFactory", "RelationshipScoreFactoryV1", "RelationshipScoreFactoryV2"):
            with self.subTest(factory=name):
                owner = v2.factory if name == "RelationshipScoreFactoryV2" else factory
                self.assertIs(getattr(relationship_score, name), getattr(owner, name))
                self.assertIs(getattr(kerykeion, name), getattr(owner, name))
                self.assertIn(name, dir(relationship_score))
        self.assertIs(v2.RelationshipScoreFactoryV2, v2.factory.RelationshipScoreFactoryV2)
        self.assertIn("RelationshipScoreFactoryV2", dir(v2))
        for package, missing in ((v2, "RelationshipScoreFactoryV1"), (relationship_score, "UnknownScoreModel")):
            with self.subTest(name=missing), self.assertRaises(AttributeError):
                getattr(package, missing)

    def test_v2_models_have_one_identity_across_public_namespaces(self):
        from kerykeion import relationship_score, schemas
        from kerykeion.relationship_score.v2 import models

        for name in ("RelationshipScoreV2Model", "ScoreContactV2Model", "ScoreMetadataV2Model"):
            for module in (schemas, relationship_score):
                with self.subTest(model=name, namespace=module.__name__):
                    self.assertIn(name, module.__all__)
                    self.assertIn(name, dir(module))
                    model = getattr(module, name)
                    self.assertIs(model, getattr(models, name))
                    self.assertIs(model, getattr(schemas.models, name))
                    self.assertEqual(model.__module__, models.__name__)
                    self.assertIs(schemas.__getattr__(name), model)

    def test_live_score_shape(self):
        first = make_subject("Rome A", 15)
        second = make_subject("Rome B", 16)
        result = RelationshipScoreFactory(first, second).get_relationship_score()
        self.assertIsInstance(result.score_value, int)
        self.assertGreaterEqual(result.score_value, 0)
        self.assertIn(
            result.score_description,
            {"Minimal", "Medium", "Important", "Very Important", "Exceptional", "Rare Exceptional"},
        )
        self.assertEqual(len(result.subjects), 2)

    def test_description_follows_mapping(self):
        first = make_subject("Rome A", 15)
        second = make_subject("Rome B", 16)
        result = RelationshipScoreFactory(first, second).get_relationship_score()
        value = result.score_value
        if value < 5:
            expected = "Minimal"
        elif value < 10:
            expected = "Medium"
        elif value < 15:
            expected = "Important"
        elif value < 20:
            expected = "Very Important"
        elif value < 30:
            expected = "Exceptional"
        else:
            expected = "Rare Exceptional"
        self.assertEqual(result.score_description, expected)

    def test_breakdown_sums_to_total(self):
        first = make_subject("Rome A", 15)
        second = make_subject("Rome B", 16)
        result = RelationshipScoreFactory(first, second).get_relationship_score()
        self.assertEqual(
            sum(item.points for item in result.score_breakdown), result.score_value
        )

    def test_destiny_sign_same_quality(self):
        # Both mid-June births share the Sun quality, so the 5-point rule fires.
        first = make_subject("Rome A", 15)
        second = make_subject("Rome B", 16)
        self.assertEqual(first.sun["quality"], second.sun["quality"])
        result = RelationshipScoreFactory(first, second).get_relationship_score()
        self.assertTrue(result.is_destiny_sign)
        rules = [item.rule for item in result.score_breakdown]
        self.assertIn("destiny_sign", rules)

    def test_minor_filter_monotone(self):
        first = make_subject("Rome A", 15)
        second = make_subject("Rome B", 16)
        major_only = RelationshipScoreFactory(
            first, second, use_only_major_aspects=True
        ).get_relationship_score()
        with_minor = RelationshipScoreFactory(
            first, second, use_only_major_aspects=False
        ).get_relationship_score()
        self.assertGreaterEqual(with_minor.score_value, major_only.score_value)
        self.assertGreaterEqual(len(with_minor.aspects), len(major_only.aspects))

    def test_aspect_entries_have_fields(self):
        first = make_subject("Rome A", 15)
        second = make_subject("Rome B", 16)
        result = RelationshipScoreFactory(first, second).get_relationship_score()
        for aspect in result.aspects:
            self.assertTrue(aspect["p1_name"])
            self.assertTrue(aspect["p2_name"])
            self.assertTrue(aspect["aspect"])
            self.assertGreaterEqual(aspect["orbit"], 0)

    def test_reentrant_calls_agree(self):
        first = make_subject("Rome A", 15)
        second = make_subject("Rome B", 16)
        factory = RelationshipScoreFactory(first, second)
        once = factory.get_relationship_score()
        twice = factory.get_relationship_score()
        self.assertEqual(once.score_value, twice.score_value)
        self.assertEqual(once.score_description, twice.score_description)
        self.assertEqual(len(once.aspects), len(twice.aspects))

    def test_mixed_frame_refused(self):
        from kerykeion import AstrologicalSubjectFactory
        from kerykeion.schemas.exceptions import KerykeionException

        tropical = AstrologicalSubjectFactory.from_birth_data(
            "Rome", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
            tz_str="Europe/Rome", online=False, zodiac_type="Tropical",
        )
        sidereal = AstrologicalSubjectFactory.from_birth_data(
            "Rome", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
            tz_str="Europe/Rome", online=False, zodiac_type="Sidereal",
        )
        with self.assertRaises(KerykeionException):
            RelationshipScoreFactory(tropical, sidereal)

    def test_missing_sun_refused(self):
        from kerykeion import AstrologicalSubjectFactory
        from kerykeion.schemas.exceptions import KerykeionException

        nosun = AstrologicalSubjectFactory.from_birth_data(
            "No Sun", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
            tz_str="Europe/Rome", online=False, active_points=["Moon", "Mercury"],
        )
        other = make_subject("Rome B", 16)
        factory = RelationshipScoreFactory(nosun, other)
        with self.assertRaises(KerykeionException):
            factory.get_relationship_score()

    def test_top_level_identity(self):
        self.assertIs(kerykeion.RelationshipScoreFactoryV1, DirectFactory)


if __name__ == "__main__":
    unittest.main()
