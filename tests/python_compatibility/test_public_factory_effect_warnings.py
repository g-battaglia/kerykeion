"""Installed degraded-effect warning-timing checks (runbook step 3b-10).

Exercises the pinned source rule that the public factory warns at the
sect/ayanamsa stage even when a later required calculation fails: at
year -10000 (outside Moshier body coverage) the native execution
records an ``assumed_diurnal`` degraded decision and then fails on the
required Sun position. The factory must emit the source-exact sect
warning on the factory logger exactly once before translating the
required failure into ``KerykeionException``. Runs against the
installed wheel; no Python astronomy engine is imported.
"""

import importlib.abc
import logging
import sys
import unittest
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory  # noqa: E402
from kerykeion.schemas import KerykeionException  # noqa: E402

LOGGER = "kerykeion.astrological_subject.factory"

SECT_TEXT = "Could not compute Sun altitude for sect classification"


def out_of_range_input(**overrides):
    base = dict(name="Deep", year=-10000, month=1, day=1, hour=12, minute=0,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)
    base.update(overrides)
    return base


def ordinary_input(**overrides):
    base = dict(name="Ord", year=2023, month=6, day=15, hour=12, minute=0,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)
    base.update(overrides)
    return base


class EffectWarningTimingTests(unittest.TestCase):
    """Source-exact degraded-effect warnings on the failing path."""

    def test_sect_degradation_warns_before_required_failure(self):
        with self.assertLogs(LOGGER, level="WARNING") as logs:
            with self.assertRaises(KerykeionException) as caught:
                AstrologicalSubjectFactory.from_birth_data(
                    **out_of_range_input())
        output = "\n".join(logs.output)
        self.assertIn(SECT_TEXT, output)
        self.assertIn("Defaulting to diurnal (day chart).", output)
        self.assertTrue(str(caught.exception).startswith("Cannot calculate Sun for JD "))
        self.assertTrue(str(caught.exception).endswith(
            "The date is likely outside the range covered by the loaded ephemeris data."))

    def test_sect_warning_emitted_exactly_once(self):
        with self.assertLogs(LOGGER, level="WARNING") as logs:
            with self.assertRaises(KerykeionException):
                AstrologicalSubjectFactory.from_birth_data(
                    **out_of_range_input())
        sect_records = [line for line in logs.output if SECT_TEXT in line]
        self.assertEqual(len(sect_records), 1,
                         f"expected one sect warning, got {len(sect_records)}")

    def test_ordinary_subject_emits_no_sect_warning(self):
        records = []

        class CaptureHandler(logging.Handler):
            def emit(self, record):
                records.append(record)

        factory_logger = logging.getLogger(LOGGER)
        handler = CaptureHandler()
        factory_logger.addHandler(handler)
        try:
            AstrologicalSubjectFactory.from_birth_data(**ordinary_input())
        finally:
            factory_logger.removeHandler(handler)
        self.assertEqual(
            [r.getMessage() for r in records if "sect classification" in r.getMessage()],
            [],
        )

    def test_actual_pipeline_empty_repeat_and_abort_identity(self):
        # Retain the public factory warning/abort contract; the retired private
        # once flag, lazy logging arguments and namespace dispatcher are not API.
        from compatibility_paths import real_backend, select_real_backend
        from kerykeion.ephemeris_backend import backend

        select_real_backend(backend.ephe)
        swiss = real_backend() == "swisseph"
        selection = "swiss" if swiss else "leb"
        warning_calls = []
        star_calls = []
        marker = LookupError("synthetic warning handler abort")

        def missing_star(name, *args):
            star_calls.append(name)
            raise ValueError("synthetic missing star")

        class Capture(logging.Handler):
            def emit(self, record):
                message = record.getMessage()
                if record.levelno >= logging.WARNING and message.startswith("Only 0 of 2 requested fixed stars"):
                    warning_calls.append(message)
                    if len(warning_calls) == 3:
                        raise marker

        logger = logging.getLogger("kerykeion.astrological_subject.factory")
        handler = Capture()
        logger.addHandler(handler)
        arguments = ordinary_input(active_fixed_stars=["Regulus", "Sirius"])
        try:
            with patch.object(backend.ephe, "fixstar_ut", side_effect=missing_star):
                for _ in range(2):
                    subject = AstrologicalSubjectFactory.from_birth_data(**arguments)
                    self.assertEqual(subject.fixed_stars, [])
                    self.assertEqual(backend.ephe.selected_backend, selection)
                if swiss:
                    with self.assertRaises(LookupError) as caught:
                        AstrologicalSubjectFactory.from_birth_data(**arguments)
                    self.assertIs(caught.exception, marker)
        finally:
            logger.removeHandler(handler)
        self.assertEqual(len(warning_calls), 3 if swiss else 0)
        self.assertEqual(star_calls, ["Regulus", "Sirius"] * (3 if swiss else 2))


if __name__ == "__main__":
    unittest.main()
