"""Installed public occultation-factory checks, not full Python 1:1 acceptance.

Exercises ``OccultationFactory.search_global`` / ``search_local``
through the installed wheel: source-exact signatures/defaults,
validation order and error texts, count guards, forward scans over the
shared per-call occultation operations, planet-name/id resolution,
per-call agreement, closed-handle lifecycle and explicit LEB serving.
No Python astronomy engine is imported; the analytical selection is
explicitly labeled, not default LibEphemeris parity. Remaining
families (heliacal factory, tracing, data discovery, non-LEB modes)
stay open.
"""

import argparse
import importlib.abc
import inspect
import math
import re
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
import kerykeion  # noqa: E402
from kerykeion import OccultationFactory  # noqa: E402
from kerykeion.occultations import OccultationFactory as DirectFactory  # noqa: E402
from kerykeion.occultations import OccultationModel  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, select_real_backend  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402

LEB_FILE = str(DEFAULT_LEB_FILE)

# 2024-01-01 00:00 UT: a Venus occultation stands ahead globally (~98d)
# and over Rome (~628d); the same anchors prove Some on the sealed LEB
# side, where both maxima agree with the analytical ones to seconds.
JD_2024 = 2460310.5
VENUS = 3
ROME_LAT = 41.9
ROME_LNG = 12.5

# Source `_classify_occultation` labels, capitalized unlike the eclipse sets.
OCCULTATION_KINDS = {"Total", "Annular", "Partial", "Unknown"}
ISO_STAMP = re.compile(r"^-?\d{4,}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$")


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicOccultationFactoryTests(unittest.TestCase):
    """Public occultation ingress scans through the shared native boundary."""

    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_export_surface_and_signatures(self):
        self.assertIs(kerykeion.OccultationFactory, OccultationFactory)
        self.assertIs(DirectFactory, OccultationFactory)
        self.assertIn("OccultationFactory", kerykeion.__all__)
        for entry in (
            OccultationFactory().search_global,
            OccultationFactory().search_local,
        ):
            params = inspect.signature(entry).parameters
            self.assertEqual(params["count"].default, 5)
            self.assertEqual(params["julian_day"].default, inspect.Parameter.empty)
        params = inspect.signature(OccultationFactory().search_local).parameters
        self.assertEqual(
            list(params), ["julian_day", "planet_id", "lat", "lng", "count"]
        )
        # The lazy schemas home now resolves to the landed model.
        import kerykeion.schemas as schemas

        self.assertIs(schemas.OccultationModel, OccultationModel)

    def test_global_search_shape(self):
        factory = OccultationFactory()
        events = factory.search_global(JD_2024, VENUS, count=2)
        self.assertEqual(len(events), 2)
        for event in events:
            self.assertIsInstance(event, OccultationModel)
            self.assertEqual(event.planet_name, "Venus")
            self.assertIn(event.type, OCCULTATION_KINDS)
            self.assertTrue(math.isfinite(event.maximum_jd))
            self.assertGreater(event.maximum_jd, JD_2024)
            self.assertRegex(event.datestamp, ISO_STAMP)
        jds = [event.maximum_jd for event in events]
        self.assertEqual(jds, sorted(jds))
        # The first hit stands ~98 days ahead of the 2024 anchor.
        self.assertLessEqual(jds[0] - JD_2024, 200.0)

    def test_global_agrees_with_per_call_search(self):
        factory = OccultationFactory()
        events = factory.search_global(JD_2024, VENUS, count=1)
        # Compare the requested-source raw getter actually used by the factory.
        # The neutral convenience method keeps its owner's Moshier source.
        with backend.ephemeris_session():
            raw_flag, raw_times = backend.ephe.lun_occult_when_glob(JD_2024, VENUS, 2, 0, False)
        self.assertNotEqual(raw_flag, 0)
        hit = backend.ephe.occultation_global(JD_2024, VENUS)
        self.assertIsNotNone(hit)
        assert hit is not None
        self.assertAlmostEqual(
            events[0].maximum_jd, raw_times[0], places=9
        )
        self.assertEqual(events[0].type, hit["kind"])
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_global_name_and_id_agree(self):
        factory = OccultationFactory()
        by_name = factory.search_global(JD_2024, "Venus", count=1)
        by_id = factory.search_global(JD_2024, VENUS, count=1)
        self.assertEqual(by_name[0].maximum_jd, by_id[0].maximum_jd)
        self.assertEqual(by_name[0].planet_name, "Venus")

    def test_local_search_shape(self):
        factory = OccultationFactory()
        events = factory.search_local(JD_2024, "Venus", ROME_LAT, ROME_LNG, count=1)
        self.assertEqual(len(events), 1)
        event = events[0]
        self.assertEqual(event.planet_name, "Venus")
        self.assertIn(event.type, OCCULTATION_KINDS)
        self.assertTrue(math.isfinite(event.maximum_jd))
        self.assertGreater(event.maximum_jd, JD_2024)
        self.assertLessEqual(event.maximum_jd - JD_2024, 800.0)
        self.assertRegex(event.datestamp, ISO_STAMP)
        hit = backend.ephe.occultation_local(JD_2024, VENUS, ROME_LAT, ROME_LNG)
        self.assertIsNotNone(hit)
        assert hit is not None
        with backend.ephemeris_session():
            raw_flag, raw_times, _ = backend.ephe.lun_occult_when_loc(
                JD_2024, VENUS, (ROME_LNG, ROME_LAT, 0.0), 2, False,
            )
        self.assertNotEqual(raw_flag, 0)
        self.assertAlmostEqual(event.maximum_jd, raw_times[0], places=9)
        self.assertEqual(event.type, hit["kind"])

    def test_validation_order_and_texts(self):
        factory = OccultationFactory()
        with self.assertRaises(ValueError):
            factory.search_global(float("nan"), VENUS)
        with self.assertRaises(ValueError):
            factory.search_global(JD_2024, VENUS, count=-1)
        with self.assertRaises(ValueError):
            factory.search_global(JD_2024, VENUS, count=1001)
        self.assertEqual(factory.search_global(JD_2024, VENUS, count=0), [])
        self.assertEqual(
            factory.search_local(JD_2024, VENUS, ROME_LAT, ROME_LNG, count=0), []
        )
        with self.assertRaises(KerykeionException) as caught:
            factory.search_global(JD_2024, "NoSuchPlanet")
        self.assertIn("Unknown planet name", str(caught.exception))
        with self.assertRaises(KerykeionException) as caught:
            factory.search_global(JD_2024, "Mean_North_Lunar_Node")
        self.assertIn("not a physically occultable body", str(caught.exception))
        with self.assertRaises(KerykeionException) as caught:
            factory.search_global(JD_2024, 999)
        self.assertIn("not a physically occultable body", str(caught.exception))
        with self.assertRaises(TypeError):
            factory.search_global(JD_2024, True)
        with self.assertRaises(TypeError):
            factory.search_global(JD_2024, 3.5)
        with self.assertRaises(KerykeionException):
            factory.search_local(JD_2024, VENUS, 91.0, ROME_LNG)
        with self.assertRaises(KerykeionException):
            factory.search_local(JD_2024, VENUS, ROME_LAT, 181.0)
        with self.assertRaises(ValueError):
            factory.search_local(float("nan"), VENUS, ROME_LAT, ROME_LNG)

    def test_closed_handle_refuses(self):
        factory = OccultationFactory()
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            factory.search_global(JD_2024, VENUS, count=1)
        with self.assertRaises(backend.EpheSessionClosedError):
            factory.search_local(JD_2024, VENUS, ROME_LAT, ROME_LNG, count=1)
        backend.ephe.reopen()
        events = factory.search_global(JD_2024, VENUS, count=1)
        self.assertEqual(len(events), 1)

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves(self):
        backend.ephe.select_leb(LEB_FILE)
        factory = OccultationFactory()
        events = factory.search_global(JD_2024, VENUS, count=1)
        self.assertEqual(len(events), 1)
        self.assertEqual(events[0].planet_name, "Venus")
        self.assertIn(events[0].type, OCCULTATION_KINDS)
        local = factory.search_local(JD_2024, "Venus", ROME_LAT, ROME_LNG, count=1)
        self.assertEqual(len(local), 1)
        self.assertIn(local[0].type, OCCULTATION_KINDS)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
