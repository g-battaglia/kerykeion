"""Typed profection conversion, public mutations and canonical model aliases."""

import json
from pathlib import Path
import unittest
from unittest.mock import patch

from kerykeion import _native
from kerykeion.profections import factory
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.schemas.models import AstrologicalSubjectModel, ProfectionsModel, ProfectionYearModel


class NativeSignal(Exception):
    """A disabled native delegate must prevent the public computation."""


class NativeProfectionsFactoryTests(unittest.TestCase):
    def subject(self):
        fields = json.loads((Path(__file__).resolve().parents[2] /
            "validation/references/reference-chartdata/first_subject.json").read_text())
        return AstrologicalSubjectModel.model_validate(fields)

    def test_public_factory_passes_explicit_arguments_to_native(self):
        subject = self.subject()
        with patch.object(_native, "profections_from_subject", side_effect=NativeSignal) as route:
            with self.assertRaises(NativeSignal):
                factory.ProfectionsFactory.from_subject(subject, target_date="2026-06-04", years_before=2, years_after=5)
        route.assert_called_once_with(subject=subject, target_date="2026-06-04", years_before=2, years_after=5)

    def test_current_entry_alias_and_mutable_cusp_reads(self):
        subject = self.subject()
        before = factory.ProfectionsFactory.from_subject(subject, target_date="2026-06-04", years_before=0, years_after=0)
        subject.first_house.sign = "Sco"
        updated = factory.ProfectionsFactory.from_subject(subject, target_date="2026-06-04", years_before=0, years_after=0)
        self.assertIs(updated.current, updated.years[0])
        before.current.lord = "Moon"
        self.assertEqual(before.years[0].lord, "Moon")
        self.assertIs(type(updated), ProfectionsModel)
        self.assertTrue(all(type(row) is ProfectionYearModel for row in updated.years))
        self.assertEqual(updated.current.lord, "Mars")

    def test_default_model_dump_is_never_an_executor(self):
        with patch.object(AstrologicalSubjectModel, "model_dump", side_effect=NativeSignal):
            result = factory.ProfectionsFactory.from_subject(self.subject(), target_date="2026-06-04")
        self.assertTrue(result.years)

    def test_missing_cusp_precedes_invalid_birth_and_target(self):
        subject = self.subject()
        subject.first_house = None
        subject.iso_formatted_local_datetime = "bad"
        with self.assertRaisesRegex(KerykeionException, "'first_house' is missing"):
            factory.ProfectionsFactory.from_subject(subject, target_date="bad")


if __name__ == "__main__":
    unittest.main()
