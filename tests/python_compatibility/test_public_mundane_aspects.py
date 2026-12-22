"""Installed public mundane-aspects checks, not full Python 1:1 acceptance.

Exercises ``MundaneAspectFactory.from_iso_range`` / ``from_julian_day``
through the installed wheel: source-exact signatures/defaults, validation
order and error texts, canonical fast-to-slow ordering, the 6-hour grid plus
bisection solver over the shared per-call ``calc_ut`` longitudes/speeds,
genuine-crossing filtering, chronological ordering with second-rounded
dedupe, ISO datestamps, Moon opt-in, sidereal time-invariance with shifted
signs, closed-handle lifecycle and explicit LEB serving. No Python astronomy
engine is imported; the analytical selection is explicitly labeled, not
default LibEphemeris parity. Remaining families (transits and the other
mapped families) stay open.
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
from kerykeion import MundaneAspectFactory, _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.mundane_aspects.factory import (  # noqa: E402
    MundaneAspectModel,
    MundaneAspectsCollectionModel,
)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, select_real_backend  # noqa: E402

LEB_FILE = str(DEFAULT_LEB_FILE)
ISO_STAMP = re.compile(r"^-?\d{4,}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$")

PLANET_IDS = {
    "Sun": 0,
    "Moon": 1,
    "Mercury": 2,
    "Venus": 3,
    "Mars": 4,
    "Jupiter": 5,
    "Saturn": 6,
    "Uranus": 7,
    "Neptune": 8,
    "Pluto": 9,
}


def leb_available():
    return Path(LEB_FILE).is_file()


def lon(jd, body):
    return float(backend.ephe.calc_ut(jd, body, zodiac_type="Tropical")[0][0]) % 360.0


def ang_diff(a, b):
    return (a - b + 180.0) % 360.0 - 180.0


class PublicMundaneAspectTests(unittest.TestCase):
    """Public mundane-aspect scans through the shared native boundary."""

    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        select_real_backend(backend.ephe)

    def test_export_surface_and_signatures(self):
        self.assertIs(kerykeion.MundaneAspectFactory, MundaneAspectFactory)
        self.assertIn("MundaneAspectFactory", kerykeion.__all__)
        for entry in (
            MundaneAspectFactory.from_iso_range,
            MundaneAspectFactory.from_julian_day,
        ):
            params = inspect.signature(entry).parameters
            self.assertIsNone(params["points"].default)
            self.assertIsNone(params["aspects"].default)
            self.assertEqual(params["zodiac_type"].default, "Tropical")
            self.assertIsNone(params["sidereal_mode"].default)
        # Lazy schema homes resolve to the landed models.
        from kerykeion.schemas import MundaneAspectModel as LazySingle
        from kerykeion.schemas import MundaneAspectsCollectionModel as LazyCollection

        self.assertIs(LazySingle, MundaneAspectModel)
        self.assertIs(LazyCollection, MundaneAspectsCollectionModel)

    def test_great_conjunction_anchor(self):
        result = MundaneAspectFactory.from_iso_range("2020-12-01", "2020-12-31")
        self.assertIsInstance(result, MundaneAspectsCollectionModel)
        jupsat = [
            a
            for a in result.aspects
            if {a.point_a, a.point_b} == {"Jupiter", "Saturn"}
            and a.aspect == "conjunction"
        ]
        self.assertEqual(len(jupsat), 1)
        event = jupsat[0]
        self.assertTrue(event.iso_utc.startswith("2020-12-21T18:2"))
        # Canonical fast-to-slow ordering: Jupiter before Saturn.
        self.assertEqual((event.point_a, event.point_b), ("Jupiter", "Saturn"))
        self.assertFalse(event.point_a_retrograde)
        self.assertFalse(event.point_b_retrograde)
        self.assertEqual(event.point_a_sign, "Aqu")
        self.assertEqual(event.point_b_sign, "Aqu")
        self.assertEqual(event.aspect_degrees, 0.0)
        self.assertRegex(event.iso_utc, ISO_STAMP)

    def test_retrograde_triple_perfection(self):
        result = MundaneAspectFactory.from_iso_range(
            "2019-01-01", "2019-12-31", points=["Jupiter", "Neptune"], aspects=["square"]
        )
        self.assertEqual(len(result.aspects), 3)
        dates = [a.iso_utc[:10] for a in result.aspects]
        self.assertEqual(dates, ["2019-01-13", "2019-06-16", "2019-09-21"])
        self.assertTrue(result.aspects[1].point_a_retrograde)
        self.assertFalse(result.aspects[1].point_b_retrograde)
        self.assertFalse(result.aspects[2].point_a_retrograde)
        self.assertTrue(result.aspects[2].point_b_retrograde)

    def test_reported_instants_are_exact(self):
        result = MundaneAspectFactory.from_iso_range("2025-03-01", "2025-03-31")
        self.assertTrue(result.aspects)
        jds = [a.julian_day for a in result.aspects]
        self.assertEqual(jds, sorted(jds))
        for event in result.aspects:
            self.assertTrue(result.start_jd <= event.julian_day <= result.end_jd)
            self.assertLessEqual(
                abs(abs(ang_diff(event.point_a_longitude, event.point_b_longitude)) - event.aspect_degrees),
                5e-4,
            )
            self.assertLessEqual(
                abs(abs(ang_diff(lon(event.julian_day, PLANET_IDS[event.point_a]), lon(event.julian_day, PLANET_IDS[event.point_b]))) - event.aspect_degrees),
                5e-4,
            )

    def test_default_excludes_moon_and_nodes(self):
        result = MundaneAspectFactory.from_iso_range("2025-01-01", "2025-01-31")
        self.assertTrue(result.aspects)
        for event in result.aspects:
            self.assertNotIn("Moon", (event.point_a, event.point_b))
            self.assertNotIn("Mean_North_Lunar_Node", (event.point_a, event.point_b))
            self.assertNotIn("True_North_Lunar_Node", (event.point_a, event.point_b))

    def test_moon_opt_in_and_canonical_order(self):
        result = MundaneAspectFactory.from_iso_range(
            "2025-01-01", "2025-01-31", points=["Moon", "Sun"]
        )
        self.assertTrue(6 <= len(result.aspects) <= 10)
        self.assertTrue(all({a.point_a, a.point_b} == {"Moon", "Sun"} for a in result.aspects))
        # Moon is the faster body: always point_a.
        self.assertTrue(all(a.point_a == "Moon" for a in result.aspects))
        # Caller list order does not change canonical point_a/point_b.
        swapped = MundaneAspectFactory.from_iso_range(
            "2025-01-01", "2025-01-31", points=["Sun", "Moon"]
        )
        self.assertEqual(
            [(a.point_a, a.point_b, a.aspect) for a in result.aspects],
            [(a.point_a, a.point_b, a.aspect) for a in swapped.aspects],
        )

    def test_sidereal_times_invariant_signs_shift(self):
        tropical = MundaneAspectFactory.from_iso_range("2020-12-01", "2020-12-31")
        sidereal = MundaneAspectFactory.from_iso_range(
            "2020-12-01", "2020-12-31", zodiac_type="Sidereal", sidereal_mode="LAHIRI"
        )
        tro = {(a.point_a, a.point_b, a.aspect): a for a in tropical.aspects}
        sid = {(a.point_a, a.point_b, a.aspect): a for a in sidereal.aspects}
        self.assertEqual(set(tro), set(sid))
        for key, event in tro.items():
            self.assertLess(abs(event.julian_day - sid[key].julian_day) * 86400.0, 1.0)
        jupsat = sid[("Jupiter", "Saturn", "conjunction")]
        self.assertEqual(jupsat.point_a_sign, "Cap")

    def test_contract_guards(self):
        with self.assertRaises(ValueError) as ctx:
            MundaneAspectFactory.from_iso_range("2025-01-01", "2025-01-31", points=["Vulcan"])
        self.assertIn("Unknown points", str(ctx.exception))
        with self.assertRaises(ValueError) as ctx:
            MundaneAspectFactory.from_iso_range("2025-01-01", "2025-01-31", aspects=["parallel"])
        self.assertIn("Unknown aspects", str(ctx.exception))
        with self.assertRaises(KerykeionException) as ctx:
            MundaneAspectFactory.from_iso_range("not-a-date", "2025-01-31")
        self.assertIn("Invalid ISO", str(ctx.exception))
        with self.assertRaises(ValueError) as ctx:
            MundaneAspectFactory.from_julian_day(0.0, 600_000_000.0)
        self.assertIn("too large", str(ctx.exception))
        for bad in (float("nan"), float("inf")):
            with self.assertRaises(ValueError) as ctx:
                MundaneAspectFactory.from_julian_day(bad, 2451546.0, points=[])
            self.assertIn("finite", str(ctx.exception))
        with self.assertRaises(KerykeionException) as ctx:
            MundaneAspectFactory.from_iso_range(
                "2025-01-01", "2025-01-31", zodiac_type="Sidereal"
            )
        self.assertIn("sidereal_mode is required", str(ctx.exception))
        with self.assertRaises(KerykeionException) as ctx:
            MundaneAspectFactory.from_iso_range(
                "2025-01-01", "2025-01-31", zodiac_type="Sidereal", sidereal_mode="USER"
            )
        self.assertIn("MundaneAspectFactory", str(ctx.exception))
        # Empty/single-point requests scan nothing; inverted ranges scan nothing.
        self.assertEqual(
            MundaneAspectFactory.from_iso_range("2025-01-01", "2025-01-31", points=[]).aspects, []
        )
        self.assertEqual(
            MundaneAspectFactory.from_iso_range("2025-01-01", "2025-01-31", points=["Sun"]).aspects,
            [],
        )
        self.assertEqual(
            MundaneAspectFactory.from_julian_day(2460000.0, 2459000.0).aspects, []
        )
        # Date-only end widening includes the last day's perfection.
        result = MundaneAspectFactory.from_iso_range(
            "2020-12-15", "2020-12-21", points=["Jupiter", "Saturn"], aspects=["conjunction"]
        )
        self.assertEqual(len(result.aspects), 1)
        # Duplicate inputs do not duplicate events.
        deduped = MundaneAspectFactory.from_iso_range(
            "2020-12-01",
            "2020-12-31",
            points=["Jupiter", "Saturn", "Jupiter"],
            aspects=["conjunction", "conjunction"],
        )
        self.assertEqual(len(deduped.aspects), 1)
        # Minor aspects are searchable.
        minors = MundaneAspectFactory.from_iso_range(
            "2025-01-01", "2025-02-28", aspects=["quincunx", "semi-sextile"]
        )
        self.assertTrue(minors.aspects)
        self.assertTrue(all(a.aspect in ("quincunx", "semi-sextile") for a in minors.aspects))
        self.assertTrue(all(a.aspect_degrees in (150.0, 30.0) for a in minors.aspects))

    def test_closed_handle_refusal_and_reopen(self):
        backend.ephe.close()
        try:
            with self.assertRaises(Exception) as ctx:
                MundaneAspectFactory.from_iso_range("2026-01-01", "2026-02-01")
            self.assertIn("closed", str(ctx.exception).lower())
        finally:
            select_real_backend(backend.ephe)
        result = MundaneAspectFactory.from_iso_range(
            "2026-01-01", "2026-02-01", points=["Mars", "Jupiter"], aspects=["conjunction"]
        )
        self.assertIsInstance(result.aspects, list)

    def test_leb_selection_serves(self):
        if not leb_available():
            self.skipTest("no approved LEB data installed")
        backend.ephe.select_leb(LEB_FILE)
        try:
            result = MundaneAspectFactory.from_iso_range(
                "2020-12-01", "2020-12-31", points=["Jupiter", "Saturn"], aspects=["conjunction"]
            )
        finally:
            select_real_backend(backend.ephe)
        self.assertEqual(len(result.aspects), 1)
        self.assertTrue(result.aspects[0].iso_utc.startswith("2020-12-21T18:2"))
        backend.ephe.select_leb(LEB_FILE)
        try:
            for event in result.aspects:
                self.assertLessEqual(
                    abs(
                        abs(
                            ang_diff(
                                lon(event.julian_day, PLANET_IDS[event.point_a]),
                                lon(event.julian_day, PLANET_IDS[event.point_b]),
                            )
                        )
                        - event.aspect_degrees
                    ),
                    0.05,
                )
        finally:
            select_real_backend(backend.ephe)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--leb-file", default=None)
    args, remaining = parser.parse_known_args()
    if args.leb_file:
        LEB_FILE = args.leb_file
    unittest.main(argv=[sys.argv[0], *remaining])
