"""Public BaseDominantStrategy assembly and canonical mutable results."""
import unittest
from unittest.mock import patch
from kerykeion import _native
from kerykeion.dominants.base import BaseDominantStrategy, Category, BreakdownItem
from kerykeion.schemas.models import DominantsModel, DominantScoreModel, DominantBreakdownItemModel

class NativeDominantsBuildTests(unittest.TestCase):
    def test_public_assembly_requires_native(self):
        marker = RuntimeError("owned assembly")
        with patch.object(_native, "dominants_build_model", side_effect=marker):
            with self.assertRaises(RuntimeError) as caught: BaseDominantStrategy().build_model(categories={})
        self.assertIs(caught.exception, marker)

    def test_rank_percentage_rounding_winner_and_mutable_models(self):
        class School(BaseDominantStrategy): name = "custom"
        result = School().build_model(categories={"planets": Category(scores={"Moon": 2.0, "Sun": 1.23445}, dominant={"Sun"})},
            breakdown=[BreakdownItem("manual", "Sun", "owned", 1.23445)])
        self.assertIs(type(result), DominantsModel)
        self.assertEqual([value.name for value in result.planets], ["Moon", "Sun"])
        self.assertTrue(all(type(value) is DominantScoreModel for value in result.planets))
        self.assertEqual(result.planets[1].score, round(1.23445, 4))
        self.assertEqual(sum(value.percentage for value in result.planets), 100.0)
        self.assertEqual(result.dominant_planet, "Sun")
        self.assertIs(type(result.score_breakdown[0]), DominantBreakdownItemModel)
        self.assertEqual(result.score_breakdown[0].points, round(1.23445, 4))
        result.planets[0].score = 8.0
        self.assertEqual(result.model_dump()["planets"][0]["score"], 8.0)

if __name__ == "__main__": unittest.main()
