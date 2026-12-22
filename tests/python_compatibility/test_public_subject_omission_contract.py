"""Public optional-point omissions through the supported ephe replacement seam.

Compare actual factory results with pinned Source on identical synthetic input.
Retain safe warning fields/order, duplicate selection, coverage policy and callback
errors/cancellation; do not recreate private generators or producer envelopes.
"""
from __future__ import annotations

import contextlib
import io
import json
import logging
import os
from pathlib import Path
import struct
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT, real_backend
from installed_differential import snapshot_package_root
from test_differential_subjects import SubjectEphe, subject_provider

ROOT = Path(__file__).resolve().parents[2]
MODES = ("missing-coverage", "inside", "outside", "coverage-error", "cancel")
FAILURE = "synthetic optional Chiron failure /fixture/PRIVATE"


class Coverage(dict):
    """Ordinary declared coverage fields; no operator or getter side effects."""
    def __getattr__(self, name):
        try:
            return self[name]
        except KeyError:
            raise AttributeError(name) from None

    def contains(self, day):
        return self["jd_start"] <= day <= self["jd_end"]


class OmissionProvider(SubjectEphe):
    def __init__(self, mode):
        super().__init__()
        self.mode = mode
        self.coverage_calls = []
        self.problem = KeyboardInterrupt("public callback cancelled") if mode == "cancel" else LookupError("public coverage failed")
        self.cause = ValueError("supplied coverage cause")
        self.problem.__cause__ = self.cause
        self.problem.add_note("supplied callback note")

    def calc_ut(self, day, body, flags=2):
        if body == 15:
            if self.mode == "cancel":
                raise self.problem
            raise ValueError(FAILURE)
        return super().calc_ut(day, body, flags)

    def get_body_coverage(self, body, day):
        if body == 15:
            self.coverage_calls.append([body, type(body).__name__, struct.pack(">d", day).hex()])
            if self.mode == "coverage-error":
                raise self.problem
        if self.mode == "missing-coverage":
            return None
        start, end = (10.0, 20.0) if self.mode == "outside" else (-1e10, 1e10)
        return Coverage(precision_class="synthetic", jd_start=start, jd_end=end, reviewed=False)


def snapshot():
    from kerykeion.astrological_subject.factory import AstrologicalSubjectFactory
    from kerykeion.ephemeris_backend import backend

    observations = {}
    for mode in MODES:
        provider = OmissionProvider(mode)
        events = []
        logs = []

        class Capture(logging.Handler):
            def emit(self, record):
                if record.levelno >= logging.WARNING:
                    logs.append([record.name, record.levelname, record.getMessage()])
                    events.append("log")

        logger = logging.getLogger("kerykeion")
        handler = Capture()
        previous_level = logger.level
        logger.setLevel(logging.WARNING)
        logger.addHandler(handler)
        try:
            with subject_provider(provider), patch.object(
                    backend.ephe, "get_body_coverage", provider.get_body_coverage, create=True):
                try:
                    subject = AstrologicalSubjectFactory.from_birth_data(
                        name="Public omissions", year=2000, month=1, day=3,
                        hour=12, minute=34, seconds=17, lng=0.0, lat=45.0,
                        tz_str="UTC", city="Manual", nation="XX", online=False,
                        active_points=["Sun", "Moon", "Chiron", "Chiron"],
                        calculate_lunar_phase=False,
                    )
                except BaseException as error:  # Explicit public cancellation assertion.
                    events.append("error")
                    outcome = {"error": [type(error).__name__, str(error)],
                               "same_exception": error is provider.problem,
                               "same_cause": error.__cause__ is provider.cause,
                               "notes": getattr(error, "__notes__", [])}
                else:
                    events.append("return")
                    outcome = {"warnings": [warning.model_dump(mode="json")
                                            for warning in subject.ephemeris_warnings],
                               "warning_types": [type(warning).__module__ + "." + type(warning).__qualname__
                                                 for warning in subject.ephemeris_warnings],
                               "warning_fields_sets": [sorted(warning.model_fields_set)
                                                       for warning in subject.ephemeris_warnings],
                               "active_points": list(subject.active_points),
                               "omitted": subject.chiron is None,
                               "luminaries": subject.sun is not None and subject.moon is not None}
        finally:
            logger.removeHandler(handler)
            logger.setLevel(previous_level)
        observations[mode] = dict(outcome, logs=logs, events=events,
                                  coverage_calls=provider.coverage_calls)
    return observations


class PublicSubjectOmissionContractTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children

        outputs = run_children({
            "source": [str(SOURCE_PYTHON), "-B", str(Path(__file__).resolve()),
                       "--snapshot", str(SOURCE_ROOT)],
            "candidate": [sys.executable, "-B", str(Path(__file__).resolve()), "--snapshot"],
        }, dict(os.environ), parallel=False)
        cls.reference, cls.actual = (json.loads(outputs[name]) for name in ("source", "candidate"))

    def test_safe_public_omission_records_coverage_and_duplicate_selection(self):
        for mode in ("missing-coverage", "inside", "outside"):
            with self.subTest(mode=mode):
                expected, actual = self.reference[mode], self.actual[mode]
                self.assertEqual(expected, actual)
                self.assertTrue(expected["omitted"])
                self.assertTrue(expected["luminaries"])
                self.assertNotIn("Chiron", expected["active_points"])
                self.assertEqual(len(expected["warnings"]), 1)
                self.assertTrue(expected["warning_types"][0].endswith(".EphemerisWarningModel"))
                warning = expected["warnings"][0]
                self.assertEqual(warning["point_name"], "Chiron")
                self.assertIs(type(warning["body_id"]), int)
                self.assertEqual(warning["body_id"], 15)
                code = ("date_outside_ephemeris_coverage"
                        if mode == "outside" and real_backend() == "libephemeris"
                        else "ephemeris_calculation_failed")
                self.assertEqual(warning["code"], code)
                self.assertNotIn("PRIVATE", warning["message"])
                self.assertTrue(any(FAILURE in row[2] for row in expected["logs"]))
                self.assertEqual(expected["events"][-1], "return")

    def test_coverage_callback_failure_and_cancellation_preserve_original_error(self):
        for mode in ("coverage-error", "cancel"):
            with self.subTest(mode=mode):
                expected, actual = self.reference[mode], self.actual[mode]
                self.assertEqual(expected, actual)
                if mode == "cancel" or real_backend() == "libephemeris":
                    self.assertTrue(expected["same_exception"])
                    self.assertTrue(expected["same_cause"])
                    self.assertEqual(expected["notes"], ["supplied callback note"])
                    self.assertEqual(expected["events"][-1], "error")
                else:
                    self.assertEqual(expected["coverage_calls"], [])
                    self.assertTrue(expected["omitted"])


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--snapshot":
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import verify_source

        if len(sys.argv) > 2:
            verify_source(Path(sys.argv[2]), SOURCE_REPOSITORY)
            sys.path.insert(0, sys.argv[2])
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion
            package = Path(sys.argv[2]) if len(sys.argv) > 2 else snapshot_package_root(ROOT)
            assert Path(kerykeion.__file__).resolve().is_relative_to(package.resolve())
            value = snapshot()
        if len(sys.argv) > 2:
            verify_source(Path(sys.argv[2]), SOURCE_REPOSITORY)
        print(json.dumps(value))
    else:
        unittest.main()
