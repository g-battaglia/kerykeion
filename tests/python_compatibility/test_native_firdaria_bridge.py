"""Typed Firdaria fields, canonical aliases and documented calendar callbacks.

Manual subjects require no astronomical enrichment. Public values are captured
once and the shared native timeline constructs the canonical mutable graph.
"""

import unittest
from types import SimpleNamespace
from unittest.mock import patch

from kerykeion import FirdariaFactory
from kerykeion.ephemeris_backend import backend
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.schemas.models import (
    AstrologicalSubjectModel,
    FirdariaModel,
    FirdariaPeriodModel,
    FirdariaSubPeriodModel,
)


def subject(**updates):
    """Construct caller-owned civil fields without astronomical enrichment."""
    fields = {
        "name": "Synthetic",
        "year": 1990,
        "month": 6,
        "day": 15,
        "hour": 14,
        "minute": 30,
        "iso_formatted_local_datetime": "1990-06-15T14:30:00",
        "tz_str": "Europe/Rome",
        "is_diurnal": True,
    }
    fields.update(updates)
    return AstrologicalSubjectModel.model_construct(**fields)


class NativeFirdariaBridgeTests(unittest.TestCase):
    """Exercise observable branches that a value-only projection would miss."""

    def test_live_mutation_changes_sequence_and_anchor(self):
        data = subject()
        first = FirdariaFactory.from_subject(data, target_date="2026-06-04")
        data.is_diurnal = False
        data.hour = 7
        second = FirdariaFactory.from_subject(data, target_date="2026-06-04")
        self.assertEqual(first.periods[0].lord, "Sun")
        self.assertEqual(second.periods[0].lord, "Moon")
        self.assertEqual(second.periods[0].start, "1990-06-15T07:30:00")

    def test_canonical_nested_classes_and_aliases(self):
        result = FirdariaFactory.from_subject(subject(), target_date="2026-06-04")
        self.assertIs(type(result), FirdariaModel)
        self.assertTrue(all(type(p) is FirdariaPeriodModel for p in result.periods))
        self.assertTrue(
            all(
                type(s) is FirdariaSubPeriodModel
                for p in result.periods
                for s in p.sub_periods
            )
        )
        self.assertIs(
            result.current, next(p for p in result.periods if p is result.current)
        )
        self.assertIs(
            result.current_sub,
            next(s for s in result.current.sub_periods if s is result.current_sub),
        )
        result.current.lord = "Venus"
        self.assertEqual(
            next(p for p in result.periods if p is result.current).lord, "Venus"
        )

    def test_aliases_stay_in_selected_cycle_with_constant_calendar_labels(self):
        with patch.object(backend.ephe, "revjul", return_value=(2000, 1, 1, 0.0)):
            result = FirdariaFactory.from_subject(
                subject(), target_date="2090-06-04", life_cap_years=150
            )
        self.assertIsNotNone(result.current)
        self.assertTrue(
            any(s is result.current_sub for s in result.current.sub_periods)
        )

    def test_invalid_sect_precedes_target(self):
        with self.assertRaisesRegex(KerykeionException, "no boolean is_diurnal"):
            FirdariaFactory.from_subject(subject(is_diurnal=1), target_date="bad")

    def test_iso_only_duck_subject_and_fractional_seconds(self):
        data = SimpleNamespace(
            is_diurnal=True, iso_formatted_local_datetime="1990-06-15T14:30:12.345Z"
        )
        result = FirdariaFactory.from_subject(data, target_date="2026-06-04")
        self.assertEqual(result.periods[0].start, "1990-06-15T14:30:12")
        split = FirdariaFactory.from_subject(
            subject(iso_formatted_local_datetime="1990-06-15T14:30:12.345Z"),
            target_date="2026-06-04",
        )
        self.assertEqual(result.model_dump(), split.model_dump())

    def test_calendar_callback_exception_keeps_identity_and_notes(self):
        error = RuntimeError("calendar callback")
        error.add_note("caller note")
        with (
            patch.object(backend.ephe, "revjul", side_effect=error),
            self.assertRaises(RuntimeError) as caught,
        ):
            FirdariaFactory.from_subject(subject(), target_date="2026-06-04")
        self.assertIs(caught.exception, error)
        self.assertEqual(caught.exception.__notes__, ["caller note"])


if __name__ == "__main__":
    unittest.main()
