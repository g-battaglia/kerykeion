"""Negative controls for the exact order of versioned score exports."""
import unittest

from public_api_extension_support import root_exports_with_score_versions


class ScoringRootExtensionTests(unittest.TestCase):
    def test_only_two_ordered_factory_exports_are_added_without_mutating_reference(self):
        reference = ["Before", "RelationshipScoreFactory", "Middle", "RelationshipScoreModel", "After"]
        original = reference.copy()
        expected = [
            "Before", "RelationshipScoreFactory", "RelationshipScoreFactoryV1",
            "RelationshipScoreFactoryV2", "Middle", "RelationshipScoreModel",
            "RelationshipScoreV2Model", "After",
        ]
        self.assertEqual(root_exports_with_score_versions(reference), expected)
        self.assertEqual(reference, original)

    def test_an_already_extended_or_missing_anchor_reference_is_rejected(self):
        anchors = ["RelationshipScoreFactory", "RelationshipScoreModel"]
        for extra in ("RelationshipScoreFactoryV1", "RelationshipScoreFactoryV2", "RelationshipScoreV2Model"):
            with self.subTest(extra=extra), self.assertRaises(AssertionError):
                root_exports_with_score_versions([*anchors, extra])
        for anchor in anchors:
            for reference in ([anchor], [*anchors, anchor]):
                with self.subTest(reference=reference), self.assertRaises(ValueError):
                    root_exports_with_score_versions(reference)


if __name__ == "__main__":
    unittest.main()
