"""Native chart analysis preserves the canonical half-even distance rule."""

import json
from pathlib import Path
import unittest

from kerykeion import ChartDataFactory
from kerykeion.schemas import AstrologicalSubjectModel


class NativeChartAnalysisTests(unittest.TestCase):
    def test_public_chart_producer_uses_source_half_even_tie(self):
        root = Path(__file__).resolve().parents[2]
        fields = json.loads(
            (
                root / "validation/references/reference-chartdata/first_subject.json"
            ).read_text()
        )
        for name in (
            "moon",
            "mercury",
            "venus",
            "mars",
            "jupiter",
            "saturn",
            "medium_coeli",
            "descendant",
            "imum_coeli",
        ):
            fields[name] = None
        fields["sun"].update(abs_pos=0.03125, position=0.03125, house="First_House")
        fields["ascendant"].update(abs_pos=0.0, position=0.0, house="First_House")
        fields["active_points"] = ["Sun", "Ascendant"]
        result = ChartDataFactory.create_chart_data(
            "Natal",
            AstrologicalSubjectModel.model_validate(fields),
            active_points=["Sun", "Ascendant"],
            active_aspects=[],
            include_house_comparison=False,
            include_relationship_score=False,
        )
        self.assertEqual(result.angularities[0].distance, 0.0312)


if __name__ == "__main__":
    unittest.main()
