"""Installed public moon-phase-utils checks, not full Python 1:1 acceptance.

Exercises the importable ``kerykeion.moon_phase_details.utils``
lunar-phase engine through the installed wheel: module presence (absent
before this slice), single-implementation identity with the factory's
engine, backend-free fast paths (instant validation) and end-to-end
agreement between direct engine calls and
``MoonPhaseDetailsFactory.from_subject`` over the shared per-call
boundary. No Python astronomy engine is imported; the selected
native Swiss backend remains the numerical authority.
"""

import importlib
import importlib.abc
import sys
from datetime import timezone
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
import kerykeion  # noqa: E402
from kerykeion import AstrologicalSubjectFactory, MoonPhaseDetailsFactory  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.moon_phase_details import utils as moon_utils  # noqa: E402
from kerykeion.moon_phase_details import factory as moon_factory  # noqa: E402
from kerykeion.moon_phase_details.utils import safe_parse_iso_datetime  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.utilities import datetime_to_julian, julian_to_datetime  # noqa: E402

def rome_subject():
    """Finite ordinary offline subject; scalar outputs stay ephemeral."""
    return AstrologicalSubjectFactory.from_birth_data(
        "Jane", 1990, 6, 15, 12, 0, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )


class PublicMoonPhaseUtilsTests(unittest.TestCase):
    """The utils lunar-phase engine as an importable, shared implementation."""



    def test_utils_module_surface(self):
        module = importlib.import_module("kerykeion.moon_phase_details.utils")
        self.assertIs(module, moon_utils)
        self.assertIn("safe_parse_iso_datetime", module.__all__)
        self.assertTrue(callable(safe_parse_iso_datetime))
        self.assertIs(moon_factory.safe_parse_iso_datetime, safe_parse_iso_datetime)



    def test_backend_free_fast_paths_need_no_backend(self):
        # Instant validation refuses before any ephemeris read.
        for bad in (None, "", "not-a-date"):
            with self.assertRaises(KerykeionException):
                safe_parse_iso_datetime(bad)
        parsed = safe_parse_iso_datetime("1990-06-15T12:00:00Z")
        self.assertEqual(str(parsed.tzinfo), "UTC")
        naive = safe_parse_iso_datetime("1990-06-15T12:00:00")
        self.assertEqual(str(naive.tzinfo), "UTC")
        self.assertEqual(naive, parsed)



    def test_public_flag_labels_and_shared_geometry(self):
        self.assertEqual(moon_utils.AU_KM,149597870.7)
        self.assertEqual(moon_utils.describe_solar_eclipse_type(moon_utils.ECL_TOTAL),'Total Solar Eclipse')
        self.assertEqual(moon_utils.describe_solar_eclipse_type(moon_utils.ECL_ANNULAR_TOTAL),'Hybrid Solar Eclipse')
        self.assertEqual(moon_utils.describe_lunar_eclipse_type(moon_utils.ECL_PARTIAL),'Partial Lunar Eclipse')
        self.assertEqual(moon_utils.describe_lunar_eclipse_type(moon_utils.ECL_PENUMBRAL),'Penumbral Lunar Eclipse')

    def test_public_engine_agrees_with_factory(self):
        subject=rome_subject();model=MoonPhaseDetailsFactory.from_subject(subject)
        base=moon_utils.safe_parse_iso_datetime(subject.iso_formatted_utc_datetime)
        jd=datetime_to_julian(base)
        solved=moon_utils.compute_lunar_phase_jd(jd,180.,forward=True)
        self.assertIsNotNone(solved)
        self.assertEqual(model.moon.detailed.upcoming_phases.full_moon.next.timestamp,int(julian_to_datetime(solved).replace(tzinfo=timezone.utc).timestamp()))
        direct=moon_utils.compute_next_solar_eclipse_jd(jd)
        self.assertIsNotNone(direct)
        flags,event=direct
        self.assertEqual(model.sun.next_solar_eclipse.timestamp,int(julian_to_datetime(event).replace(tzinfo=timezone.utc).timestamp()))
        self.assertEqual(model.sun.next_solar_eclipse.type,moon_utils.describe_solar_eclipse_type(flags))


if __name__ == "__main__":
    unittest.main()
