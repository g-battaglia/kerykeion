"""Typed prenatal search and the documented public ephemeris callback seam."""
import dataclasses
import importlib
import json
import logging
from pathlib import Path
import unittest
from unittest.mock import patch
from kerykeion.dominants.utils import prenatal_syzygy, SyzygyInfo
from kerykeion.schemas.models import AstrologicalSubjectModel

backend = importlib.import_module("kerykeion.ephemeris_backend.backend")

class NativePrenatalSyzygyTests(unittest.TestCase):
    def subject(self):
        return AstrologicalSubjectModel.model_validate(json.loads((Path(__file__).resolve().parents[2] /
            "validation/references/reference-chartdata/first_subject.json").read_text()))
    def read(self, calls):
        def callback(day, body, flags):
            calls.append((day, body, flags))
            degree = ((day - 2451545.0) * (1.0 if body == 0 else 13.0) + (10.0 if body == 0 else 145.0)) % 360.0
            return ((degree, 0.0, 1.0, 1.0, 0.0, 0.0), flags)
        return callback
    def test_public_provider_is_captured_and_reads_sun_then_moon(self):
        calls = []
        with patch.object(backend.ephe, "calc_ut", self.read(calls)):
            result = prenatal_syzygy(self.subject())
        self.assertIs(type(result), SyzygyInfo)
        self.assertTrue(calls)
        self.assertEqual(len(calls) % 2, 0)
        for sun, moon in zip(calls[::2], calls[1::2]):
            self.assertEqual(sun[0], moon[0])
            self.assertEqual(sun[1:], (0, 258))
            self.assertEqual(moon[1:], (1, 258))
        with self.assertRaises(dataclasses.FrozenInstanceError): result.degree = 0.0
    def test_callback_failure_is_optional_and_logged_with_original_error(self):
        marker = ValueError("owned ephemeris callback")
        with patch.object(backend.ephe, "calc_ut", side_effect=marker), self.assertLogs("kerykeion.dominants.utils", level="DEBUG") as logged:
            self.assertIsNone(prenatal_syzygy(self.subject()))
        self.assertIs(logged.records[0].args[0], marker)
        self.assertEqual(logged.records[0].getMessage(), "Prenatal syzygy skipped (ephemeris unavailable): owned ephemeris callback")
    def test_cancellation_from_the_callback_is_not_an_optional_place_failure(self):
        marker = KeyboardInterrupt("owned cancellation")
        with patch.object(backend.ephe, "calc_ut", side_effect=marker):
            with self.assertRaises(KeyboardInterrupt) as caught: prenatal_syzygy(self.subject())
        self.assertIs(caught.exception, marker)
    def test_missing_public_birth_jd_skips_provider_acquisition(self):
        subject = self.subject()
        subject.julian_day = None
        with patch.object(backend.ephe, "calc_ut", side_effect=AssertionError("unexpected read")):
            self.assertIsNone(prenatal_syzygy(subject))

if __name__ == "__main__": unittest.main()
