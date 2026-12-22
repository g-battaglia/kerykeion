"""Public dominant geometry, frozen dataclasses and sect behavior."""
import dataclasses
import json
from pathlib import Path
import unittest
from kerykeion.dominants import utils
from kerykeion.schemas.models import AstrologicalSubjectModel
from kerykeion.utilities.core import resolve_sect_is_diurnal

class NativeDominantsPureTests(unittest.TestCase):
    def subject(self):
        return AstrologicalSubjectModel.model_validate(json.loads((Path(__file__).resolve().parents[2] /
            "validation/references/reference-chartdata/first_subject.json").read_text()))
    def test_numeric_domain_sign_boundaries_and_frozen_result(self):
        for value, sign, position in ((-0.5, "Pis", 29.5), (0.0, "Ari", 0.0), (360.0, "Ari", 0.0), (100.0, "Can", 10.0)):
            actual = utils.zodiac_breakdown(value)
            self.assertEqual((actual.sign, actual.position), (sign, position))
            self.assertIs(type(actual), utils.ZodiacPosition)
            with self.assertRaises(dataclasses.FrozenInstanceError): actual.position = 0.0
    def test_fortune_prefers_public_point_then_uses_day_and_night(self):
        subject = self.subject()
        subject.pars_fortunae = None
        for sect in (True, False):
            subject.is_diurnal = sect
            expected = (subject.ascendant.abs_pos + subject.moon.abs_pos - subject.sun.abs_pos if sect else subject.ascendant.abs_pos + subject.sun.abs_pos - subject.moon.abs_pos) % 360
            self.assertEqual(utils.part_of_fortune_degree(subject), expected)
        subject.pars_fortunae = subject.sun
        self.assertEqual(utils.part_of_fortune_degree(subject), subject.sun.abs_pos)
    def test_sidereal_conversion_and_public_sect_helper(self):
        subject = self.subject()
        subject.zodiac_type, subject.ayanamsa_value = "Sidereal", 24.0
        self.assertEqual(utils.to_subject_zodiac(10.0, subject), 346.0)
        for value, expected in ((True, True), (False, False), (None, True)):
            subject.is_diurnal = value
            self.assertIs(resolve_sect_is_diurnal(subject), expected)

if __name__ == "__main__": unittest.main()
