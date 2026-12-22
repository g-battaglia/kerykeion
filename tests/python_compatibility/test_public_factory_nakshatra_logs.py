"""Installed nakshatra log-parity checks (step 3b-9).

Exercises the pinned source rule that the public factory emits one
nakshatra log per subject when ``calculate_nakshatra`` is on: debug on a
sidereal chart (own ayanamsa is the answer), warning on the legacy
``nakshatra_ayanamsa=None`` opt-in, info with the applied offset on an
explicit mode, and silence when the enrichment is off. Runs against the
installed wheel; no Python astronomy engine is imported.
"""

import importlib.abc
import logging
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory  # noqa: E402

LOGGER = "kerykeion.astrological_subject.factory"


def birth_input(**overrides):
    base = dict(name="Nak", year=2023, month=6, day=15, hour=12, minute=0,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)
    base.update(overrides)
    return base


class NakshatraLogParityTests(unittest.TestCase):
    """Source-exact nakshatra log level/text on the public factory logger."""

    def test_sidereal_chart_logs_debug(self):
        with self.assertLogs(LOGGER, level="DEBUG") as logs:
            AstrologicalSubjectFactory.from_birth_data(
                **birth_input(zodiac_type="Sidereal",
                               calculate_nakshatra=True))
        self.assertIn("not consulted on a sidereal chart",
                      "\n".join(logs.output))

    def test_none_ayanamsa_logs_legacy_warning(self):
        with self.assertLogs(LOGGER, level="WARNING") as logs:
            AstrologicalSubjectFactory.from_birth_data(
                **birth_input(calculate_nakshatra=True,
                               nakshatra_ayanamsa=None))
        self.assertIn("legacy behaviour", "\n".join(logs.output))

    def test_explicit_mode_logs_info_with_offset(self):
        with self.assertLogs(LOGGER, level="INFO") as logs:
            AstrologicalSubjectFactory.from_birth_data(
                **birth_input(calculate_nakshatra=True,
                               nakshatra_ayanamsa="LAHIRI"))
        self.assertIn("for the 27-fold division only",
                      "\n".join(logs.output))

    def test_enrichment_off_stays_silent(self):
        records = []

        class Capture(logging.Handler):
            def emit(self, record):
                records.append(record)

        logger = logging.getLogger(LOGGER)
        handler = Capture()
        level = logger.level
        logger.addHandler(handler)
        logger.setLevel(logging.DEBUG)
        try:
            AstrologicalSubjectFactory.from_birth_data(
                **birth_input(calculate_nakshatra=False))
        finally:
            logger.removeHandler(handler)
            logger.setLevel(level)
        self.assertEqual(
            [record.getMessage() for record in records if "nakshatra" in record.getMessage().lower()],
            [],
        )


if __name__ == "__main__":
    unittest.main()
