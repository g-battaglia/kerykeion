"""Public typed reader results preserve their canonical point/list owners."""
import json
from pathlib import Path
import unittest
from kerykeion.dominants import utils
from kerykeion.schemas.models import AstrologicalSubjectModel

class NativeDominantsUtilsTests(unittest.TestCase):
    def subject(self):
        return AstrologicalSubjectModel.model_validate(json.loads((Path(__file__).resolve().parents[2] /
            "validation/references/reference-chartdata/first_subject.json").read_text()))
    def test_scoring_points_keep_public_model_identity_and_order(self):
        subject = self.subject()
        result = utils.scoring_planets(subject)
        self.assertIs(result[0], subject.sun)
        self.assertIs(result[1], subject.moon)
        subject.sun = None
        self.assertIs(utils.scoring_planets(subject)[0], subject.moon)
    def test_angles_and_cusps_project_the_current_public_fields(self):
        subject = self.subject()
        subject.ascendant = None
        self.assertEqual(list(utils.angle_degrees(subject)), ["Ascendant", "Medium_Coeli", "Descendant", "Imum_Coeli"])
        self.assertIsNone(utils.angle_degrees(subject)["Ascendant"])
        subject.first_house.abs_pos = 17.25
        self.assertEqual(utils.house_cusps(subject)[0], 17.25)
    def test_custom_rulership_order_duplicates_unknowns_and_list_alias(self):
        table = {"Ari": ["Mars", "Mars"], "Tau": ["Venus"], "Gem": ["Mars"]}
        self.assertIs(utils.sign_ruler("Ari", table), table["Ari"])
        self.assertEqual(utils.sign_ruler("unknown", table), [])
        result = utils.rulers_inverse(table)
        self.assertEqual(list(result), ["Mars", "Venus"])
        self.assertEqual(result["Mars"], ["Ari", "Ari", "Gem"])

if __name__ == "__main__": unittest.main()
