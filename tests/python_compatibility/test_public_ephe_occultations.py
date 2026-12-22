"""Installed per-call occultation checks, not full Python 1:1 acceptance.

Exercises ``ephe.occultation_global`` / ``ephe.occultation_local``
through the installed wheel: the forward any-type lunar-occultation
searches (``lun_occult_when_glob`` / ``lun_occult_when_loc``-equivalent)
with no session inheritance (the pinned factory searches inside an empty
session), validation/lifecycle errors and explicit LEB serving. No Python
astronomy engine is imported; the analytical selection is explicitly
labeled, not default LibEphemeris parity. Remaining per-call families
(heliacal, tracing, data discovery, non-LEB modes) stay open.
"""

import argparse
import importlib.abc
import math
from pathlib import Path
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, select_real_backend  # noqa: E402

LEB_FILE = str(DEFAULT_LEB_FILE)

# 2024-01-01 00:00 UT: a Venus occultation stands ahead globally (~98d)
# and over Rome (~628d); the same anchor proves Some on the sealed LEB
# side, where both maxima agree with the analytical ones to seconds.
JD_2024 = 2460310.5
VENUS = 3
ROME_LAT = 41.9
ROME_LON = 12.5

# Source `_classify_occultation` labels, capitalized unlike the eclipse sets.
OCCULTATION_KINDS = {"Total", "Annular", "Partial", "Unknown"}


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicEpheOccultationTests(unittest.TestCase):
    """Shared native boundary serves global/local lunar occultations."""

    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_analytical_global_bounded_ahead(self):
        hit = backend.ephe.occultation_global(JD_2024, VENUS)
        self.assertIsNotNone(hit)
        assert hit is not None
        self.assertTrue(math.isfinite(hit["time_maximum_jd"]))
        self.assertGreater(hit["time_maximum_jd"], JD_2024)
        self.assertLessEqual(hit["time_maximum_jd"] - JD_2024, 200.0)
        self.assertIn(hit["kind"], OCCULTATION_KINDS)
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_analytical_local_bounded_ahead(self):
        hit = backend.ephe.occultation_local(JD_2024, VENUS, ROME_LAT, ROME_LON)
        self.assertIsNotNone(hit)
        assert hit is not None
        self.assertTrue(math.isfinite(hit["time_maximum_jd"]))
        self.assertGreater(hit["time_maximum_jd"], JD_2024)
        self.assertLessEqual(hit["time_maximum_jd"] - JD_2024, 800.0)
        self.assertIn(hit["kind"], OCCULTATION_KINDS)

    def test_open_session_steers_nothing(self):
        plain_global = backend.ephe.occultation_global(JD_2024, VENUS)
        plain_local = backend.ephe.occultation_local(JD_2024, VENUS, ROME_LAT, ROME_LON)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            blocked_global = backend.ephe.occultation_global(JD_2024, VENUS)
            blocked_local = backend.ephe.occultation_local(JD_2024, VENUS, ROME_LAT, ROME_LON)
        # Occultation searches take no session flags: the block steers nothing.
        self.assertEqual(blocked_global, plain_global)
        self.assertEqual(blocked_local, plain_local)

    def test_invalid_configuration(self):
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.occultation_global(float("nan"), VENUS)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.occultation_global(JD_2024, 999)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.occultation_local(float("nan"), VENUS, ROME_LAT, ROME_LON)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.occultation_local(JD_2024, VENUS, 91.0, ROME_LON)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.occultation_local(JD_2024, VENUS, ROME_LAT, 181.0)
        self.assertEqual(caught.exception.args[0], "invalid_configuration")

    def test_closed_handle_refuses(self):
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.occultation_global(JD_2024, VENUS)
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.occultation_local(JD_2024, VENUS, ROME_LAT, ROME_LON)
        backend.ephe.reopen()
        hit = backend.ephe.occultation_global(JD_2024, VENUS)
        self.assertIsNotNone(hit)
        assert hit is not None
        self.assertTrue(math.isfinite(hit["time_maximum_jd"]))

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves(self):
        backend.ephe.select_leb(LEB_FILE)
        occult_global = backend.ephe.occultation_global(JD_2024, VENUS)
        self.assertIsNotNone(occult_global)
        assert occult_global is not None
        self.assertTrue(math.isfinite(occult_global["time_maximum_jd"]))
        self.assertGreater(occult_global["time_maximum_jd"], JD_2024)
        self.assertLessEqual(occult_global["time_maximum_jd"] - JD_2024, 200.0)
        self.assertIn(occult_global["kind"], OCCULTATION_KINDS)
        occult_local = backend.ephe.occultation_local(JD_2024, VENUS, ROME_LAT, ROME_LON)
        self.assertIsNotNone(occult_local)
        assert occult_local is not None
        self.assertTrue(math.isfinite(occult_local["time_maximum_jd"]))
        self.assertGreater(occult_local["time_maximum_jd"], JD_2024)
        self.assertLessEqual(occult_local["time_maximum_jd"] - JD_2024, 800.0)
        self.assertIn(occult_local["kind"], OCCULTATION_KINDS)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
