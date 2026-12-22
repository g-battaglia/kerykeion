"""Mutation tests for the optional flattened score extension, without a Git oracle."""

from pathlib import Path
import unittest

if __package__:
    from .model_field_order import score_fields
else:
    from model_field_order import score_fields

ROOT = Path(__file__).resolve().parents[2]


class ScoreFieldOrder(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.base = (ROOT / "src/analysis/relationship.rs").read_text()
        cls.details = (ROOT / "src/analysis/relationship/v2/models.rs").read_text()
        cls.models = (ROOT / "python/kerykeion/relationship_score/v2/models.py").read_text()

    def test_v1_prefix_and_flattened_v2_suffix(self):
        keys = score_fields(self.base, self.details, self.models)
        self.assertEqual(keys[5:7], ["subjects", "contacts"])
        self.assertEqual(keys[-1], "subject_names")
        self.assertNotIn("v2", keys)

    def test_extension_must_be_optional_flattened_and_last(self):
        for old, new in (
            ("flatten, deserialize_with", 'rename = "v2", deserialize_with'),
            ("Option<v2::ScoreV2Details>", "v2::ScoreV2Details"),
            ("pub v2: Option<v2::ScoreV2Details>,", ""),
            (
                "pub v2: Option<v2::ScoreV2Details>,",
                "pub v2: Option<v2::ScoreV2Details>,\n    pub extra: bool,",
            ),
        ):
            with self.subTest(replacement=new):
                mutated = self.base.replace(old, new)
                self.assertNotEqual(mutated, self.base)
                with self.assertRaisesRegex(ValueError, "flattened"):
                    score_fields(mutated, self.details, self.models)

    def test_python_subclass_must_retain_the_v1_prefix(self):
        models = self.models.replace("(RelationshipScoreModel):", "(object):")
        with self.assertRaisesRegex(ValueError, "V1 prefix"):
            score_fields(self.base, self.details, models)

    def test_reordered_or_missing_nested_fields_are_rejected(self):
        for name, old, new in (
            ("ScoreV2Details", "pub subject_names: Vec<String>,", ""),
            ("ScoreContactV2", "pub p1_name: String,", "pub first: String,"),
            ("ScoreMetadataV2", "pub aspect_orbs:", "pub point_awards:"),
            ("ScoreV2Details", "pub destiny_bonus_awarded:", "pub destiny_bonus_suppressed:"),
        ):
            with self.subTest(name=name):
                if new and new in self.details:
                    # Swap existing declarations; the set of keys still matches.
                    mutated = (
                        self.details.replace(new, "PLACEHOLDER").replace(old, new).replace("PLACEHOLDER", old)
                    )
                else:
                    mutated = self.details.replace(old, new)
                self.assertNotEqual(mutated, self.details)
                with self.assertRaisesRegex(ValueError, name):
                    score_fields(self.base, mutated, self.models)
