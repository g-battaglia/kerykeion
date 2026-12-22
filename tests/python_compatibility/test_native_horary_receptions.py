"""Public horary/receptions delegates use typed native computations."""
import json
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from kerykeion import _native
from kerykeion.horary import HoraryIndicatorsFactory
from kerykeion.receptions import MutualReceptionsFactory
from kerykeion.utilities.core import has_terrestrial_frame
from kerykeion.schemas.models import AstrologicalSubjectModel

class NativeSignal(Exception): pass

class NativeHoraryReceptionsTests(unittest.TestCase):
    def subject(self):
        return AstrologicalSubjectModel.model_validate(json.loads((Path(__file__).resolve().parents[2] / "validation/references/reference-chartdata/first_subject.json").read_text()))
    def test_explicit_public_routes(self):
        subject = self.subject()
        for name, call in (
            ("horary_from_subject", lambda: HoraryIndicatorsFactory.from_subject(subject)),
            ("receptions_from_subject", lambda: MutualReceptionsFactory.from_subject(subject)),
            ("utility_has_terrestrial_frame", lambda: has_terrestrial_frame(subject)),
        ):
            with patch.object(_native, name, side_effect=NativeSignal):
                with self.assertRaises(NativeSignal): call()
    def test_horary_reuses_native_receptions_without_python_reentry(self):
        subject = self.subject()
        with patch.object(MutualReceptionsFactory, "from_subject", side_effect=AssertionError("Python computation")):
            result = HoraryIndicatorsFactory.from_subject(subject, is_moon_void=True)
        self.assertEqual((result.querent.house, result.quesited.house), (1, 7))
        self.assertIn("moon_void", [row.key for row in result.considerations])
    def test_frame_helper_keeps_missing_or_none_default(self):
        self.assertTrue(has_terrestrial_frame(SimpleNamespace()))
        self.assertTrue(has_terrestrial_frame(SimpleNamespace(perspective_type=None)))
        self.assertFalse(has_terrestrial_frame(SimpleNamespace(perspective_type="Heliocentric")))

if __name__ == "__main__": unittest.main()
