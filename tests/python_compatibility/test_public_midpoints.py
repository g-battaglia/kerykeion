"""Installed public midpoint checks, not full Python 1:1 acceptance.

Exercises the public ``MidpointFactory.compute`` /
``compute_active_midpoint_points`` ingress through the installed wheel:
export surface, ordinary-subject shape with shorter-arc math, sign/modulus
derivation, aspect activation with orb/filter semantics, deterministic
subset ordering, error contracts and the shared ``predictive`` helpers.
No Python astronomy engine is imported; the factory is pure subject
arithmetic over already-computed subjects, which is not default
LibEphemeris parity. Remaining families (transits and the other mapped
families) stay open.
"""

import importlib.abc
import inspect
import math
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
from kerykeion import AstrologicalSubjectFactory, MidpointFactory  # noqa: E402
from kerykeion.midpoints.factory import (  # noqa: E402
    MidpointAspectModel,
    MidpointFactory as DirectFactory,
    MidpointModel,
)
from kerykeion.predictive import PTOLEMAIC_ASPECTS  # noqa: E402
from kerykeion.predictive.utils import (  # noqa: E402
    build_aspect_settings,
    gather_active_points,
    validate_julian_day,
)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import KerykeionPointModel  # noqa: E402
from kerykeion.utilities.core import circular_mean, normalize_degree  # noqa: E402


def rome_subject():
    """Finite ordinary offline subject; scalar outputs stay ephemeral."""
    return AstrologicalSubjectFactory.from_birth_data(
        "Rome", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )


class PublicMidpointTests(unittest.TestCase):
    """Public midpoint ingress preserves the pinned factory contract."""

    def test_export_surface_and_signatures(self):
        import kerykeion.midpoints
        import kerykeion.predictive
        self.assertIs(kerykeion.MidpointFactory, MidpointFactory)
        self.assertIs(kerykeion.MidpointFactory, DirectFactory)
        self.assertIs(kerykeion.MidpointFactory, kerykeion.midpoints.MidpointFactory)
        self.assertEqual(
            list(kerykeion.midpoints.__all__),
            ["MidpointAspectModel", "MidpointFactory", "MidpointModel"],
        )
        self.assertIn("MidpointFactory", kerykeion.__all__)
        self.assertEqual(list(kerykeion.predictive.__all__), ["PTOLEMAIC_ASPECTS"])
        self.assertEqual(
            PTOLEMAIC_ASPECTS,
            ("conjunction", "opposition", "trine", "sextile", "square"),
        )
        params = inspect.signature(MidpointFactory.compute).parameters
        self.assertIsNone(params["active_points"].default)
        self.assertTrue(params["compute_aspects"].default)
        self.assertEqual(params["aspect_orb"].default, 1.0)
        self.assertIsNone(params["aspects"].default)
        # Lazy schema homes resolve to the landed models.
        from kerykeion.schemas import MidpointAspectModel as LazyAspect
        from kerykeion.schemas import MidpointModel as LazySingle
        self.assertIs(LazySingle, MidpointModel)
        self.assertIs(LazyAspect, MidpointAspectModel)

    def test_ordinary_subject_shape_and_count(self):
        subject = rome_subject()
        gathered = gather_active_points(subject, None)
        self.assertGreaterEqual(len(gathered), 2)
        results = MidpointFactory.compute(subject)
        expected = len(gathered) * (len(gathered) - 1) // 2
        self.assertEqual(len(results), expected)
        for entry in results:
            self.assertIsInstance(entry, MidpointModel)
            self.assertIsInstance(entry.aspects_to_midpoint, list)
            for activation in entry.aspects_to_midpoint:
                self.assertIsInstance(activation, MidpointAspectModel)
        # Deterministic pair order: input order drives iteration.
        names = [(m.point_a, m.point_b) for m in results]
        self.assertEqual(names, sorted(names, key=lambda pair: (
            [n for n, _ in gathered].index(pair[0]),
            [n for n, _ in gathered].index(pair[1]),
        )))

    def test_sun_moon_midpoint_math(self):
        subject = rome_subject()
        results = MidpointFactory.compute(
            subject, active_points=["Sun", "Moon"], compute_aspects=False,
        )
        self.assertEqual(len(results), 1)
        entry = results[0]
        self.assertEqual((entry.point_a, entry.point_b), ("Sun", "Moon"))
        expected = circular_mean(entry.point_a_abs_pos, entry.point_b_abs_pos)
        self.assertAlmostEqual(entry.midpoint_abs_pos, expected, places=9)
        self.assertAlmostEqual(entry.midpoint_modulus_90, expected % 90.0, places=9)
        self.assertEqual(entry.midpoint_position, expected - (int(expected // 30) % 12) * 30.0)
        self.assertEqual(normalize_degree(360.0), 0.0)

    def test_aspect_activation_orb_and_filter(self):
        subject = rome_subject()
        wide = MidpointFactory.compute(subject, aspect_orb=10.0)
        narrow = MidpointFactory.compute(subject, aspect_orb=0.0)
        self.assertGreaterEqual(
            sum(len(m.aspects_to_midpoint) for m in wide),
            sum(len(m.aspects_to_midpoint) for m in narrow),
        )
        conj_only = MidpointFactory.compute(subject, aspects=["conjunction"])
        for entry in conj_only:
            for activation in entry.aspects_to_midpoint:
                self.assertEqual(activation.aspect, "conjunction")
        silent = MidpointFactory.compute(subject, compute_aspects=False)
        for entry in silent:
            self.assertEqual(entry.aspects_to_midpoint, [])

    def test_subset_empty_and_single(self):
        subject = rome_subject()
        subset = MidpointFactory.compute(
            subject, active_points=["Sun", "Moon", "Mars"], compute_aspects=False,
        )
        self.assertEqual(
            [(m.point_a, m.point_b) for m in subset],
            [("Sun", "Moon"), ("Sun", "Mars"), ("Moon", "Mars")],
        )
        self.assertEqual(MidpointFactory.compute(subject, active_points=[]), [])
        self.assertEqual(MidpointFactory.compute(subject, active_points=["Sun"]), [])

    def test_active_points_contract_errors(self):
        subject = rome_subject()
        with self.assertRaises(KerykeionException):
            MidpointFactory.compute(subject, active_points="Sun")
        with self.assertRaises(KerykeionException):
            MidpointFactory.compute(subject, aspects="conjunction")
        with self.assertRaises(KerykeionException):
            MidpointFactory.compute(subject, aspect_orb=float("nan"))
        with self.assertRaises(KerykeionException):
            MidpointFactory.compute(subject, aspect_orb=-1.0)
        with self.assertRaises(KerykeionException):
            gather_active_points(subject, "Sun")
        with self.assertRaises(KerykeionException):
            build_aspect_settings(float("inf"), None)

    def test_gather_skips_missing_and_dedups(self):
        subject = rome_subject()
        gathered = gather_active_points(subject, ["Sun", "Sun", "NoSuchPoint"])
        names = [name for name, _ in gathered]
        self.assertEqual(names, ["Sun"])
        self.assertEqual(gather_active_points(subject, ["NoSuchPoint"]), [])

    def test_build_aspect_settings_uniform_orb(self):
        settings = build_aspect_settings(2.5, None)
        self.assertTrue(settings)
        for row in settings:
            self.assertEqual(row["orb"], 2.5)
        filtered = build_aspect_settings(2.5, ["conjunction"])
        self.assertEqual([row["name"] for row in filtered], ["conjunction"])
        self.assertEqual(build_aspect_settings(1.0, ["no-such-aspect"]), [])

    def test_validate_julian_day_rejects_nonfinite(self):
        validate_julian_day(2460000.5)
        for bad in (float("nan"), float("inf"), float("-inf"), "x", None):
            with self.assertRaises(ValueError):
                validate_julian_day(bad)

    def test_materialized_midpoint_points(self):
        subject = rome_subject()
        table = {f"{m.point_a}_{m.point_b}": m for m in MidpointFactory.compute(
            subject, active_points=["Sun", "Moon"], compute_aspects=False,
        )}
        points = MidpointFactory.compute_active_midpoint_points(subject, ["Sun_Moon"])
        self.assertEqual(len(points), 1)
        point = points[0]
        self.assertIsInstance(point, KerykeionPointModel)
        self.assertEqual(point.name, "Sun_Moon_Midpoint")
        self.assertEqual(point.point_type, "Midpoint")
        self.assertFalse(point.retrograde)
        self.assertAlmostEqual(
            point.abs_pos, table["Sun_Moon"].midpoint_abs_pos, places=9,
        )
        # Unknown pairs skip silently; reversed/duplicate twins emit once.
        self.assertEqual(
            MidpointFactory.compute_active_midpoint_points(subject, ["No_Such"]), [],
        )
        self.assertEqual(
            MidpointFactory.compute_active_midpoint_points(subject, []), [],
        )
        twins = MidpointFactory.compute_active_midpoint_points(
            subject, ["Sun_Moon", "Moon_Sun", "Sun_Moon"],
        )
        self.assertEqual(len(twins), 1)
        self.assertAlmostEqual(twins[0].abs_pos, point.abs_pos, places=9)
        # NaN longitudes never leak into materialized points on this path.
        self.assertTrue(math.isfinite(point.abs_pos))


if __name__ == "__main__":
    unittest.main()
