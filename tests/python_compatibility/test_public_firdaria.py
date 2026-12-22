"""Installed public firdaria checks.

Exercises the public ``FirdariaFactory.from_subject`` ingress through the
installed wheel: day/night sequences, 75-year cycle shape, sub-period rings,
current-period resolution on the whole-second grid, life-cap bounding, sect
refusal on horizon-less composites, malformed targets and a BCE timeline.
No Python astronomy engine is imported; the factory is pure civil/JD
arithmetic over already-computed subjects, which is not default
LibEphemeris parity.
"""

import importlib.abc
import inspect
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import (  # noqa: E402
    AstrologicalSubjectFactory,
    CompositeSubjectFactory,
    FirdariaFactory,
)
from kerykeion.firdaria.factory import (  # noqa: E402
    DEFAULT_LIFE_CAP_YEARS,
    DIURNAL_SEQUENCE,
    JULIAN_YEAR_DAYS,
    NOCTURNAL_SEQUENCE,
)
from kerykeion.firdaria.factory import FirdariaFactory as DirectFactory  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402


def day_subject():
    """Finite ordinary diurnal offline subject; scalar outputs stay ephemeral."""
    return AstrologicalSubjectFactory.from_birth_data(
        "Rome", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )


def night_subject():
    """Finite ordinary nocturnal offline subject."""
    return AstrologicalSubjectFactory.from_birth_data(
        "Rome", 1990, 1, 15, 2, 0, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )


def midpoint_composite():
    """Horizon-less midpoint composite carrying ``is_diurnal=None``."""
    first = AstrologicalSubjectFactory.from_birth_data(
        "Rome", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )
    second = AstrologicalSubjectFactory.from_birth_data(
        "Paris", 1992, 3, 10, 9, 0, lng=2.35, lat=48.85,
        tz_str="Europe/Paris", online=False,
    )
    return CompositeSubjectFactory(first, second).get_midpoint_composite_subject_model()


class PublicFirdariaTests(unittest.TestCase):
    """Public firdaria ingress preserves the pinned factory contract."""

    def test_export_surface(self):
        import kerykeion
        import kerykeion.firdaria
        self.assertIs(kerykeion.FirdariaFactory, kerykeion.firdaria.FirdariaFactory)
        self.assertIs(kerykeion.FirdariaFactory, DirectFactory)
        self.assertEqual(list(kerykeion.firdaria.__all__), ["FirdariaFactory"])
        self.assertIn("FirdariaFactory", kerykeion.__all__)
        parameters = inspect.signature(FirdariaFactory.from_subject).parameters
        self.assertIsNone(parameters["target_date"].default)
        self.assertEqual(parameters["life_cap_years"].default, 120)
        self.assertEqual(JULIAN_YEAR_DAYS, 365.25)
        self.assertEqual(DEFAULT_LIFE_CAP_YEARS, 120)
        self.assertEqual(sum(years for _, years in DIURNAL_SEQUENCE), 75)
        self.assertEqual(sum(years for _, years in NOCTURNAL_SEQUENCE), 75)

    def test_diurnal_timeline_shape(self):
        model = FirdariaFactory.from_subject(day_subject(), target_date="2026-06-04")
        self.assertTrue(model.is_diurnal)
        first = model.periods[0]
        self.assertEqual((first.lord, first.years, first.age_start, first.age_end), ("Sun", 10, 0, 10))
        self.assertEqual([lord for lord, _ in DIURNAL_SEQUENCE[:7]],
                         ["Sun", "Venus", "Mercury", "Moon", "Saturn", "Jupiter", "Mars"])
        self.assertEqual([p.lord for p in model.periods[7:9]], ["North_Node", "South_Node"])
        for period in model.periods:
            if period.lord in ("North_Node", "South_Node"):
                self.assertEqual(period.sub_periods, [])
            else:
                self.assertEqual(len(period.sub_periods), 7)
                self.assertEqual(period.sub_periods[0].lord, period.lord)
        # Contiguous coverage from birth past the life cap.
        self.assertEqual(model.periods[0].age_start, 0)
        for previous, current in zip(model.periods, model.periods[1:]):
            self.assertEqual(current.age_start, previous.age_end)
        self.assertGreaterEqual(model.periods[-1].age_end, 120)

    def test_nocturnal_sequence_opens_with_moon(self):
        model = FirdariaFactory.from_subject(night_subject(), target_date="2026-06-04")
        self.assertFalse(model.is_diurnal)
        self.assertEqual(model.periods[0].lord, "Moon")
        self.assertEqual(model.periods[0].sub_periods[0].lord, "Moon")

    def test_current_resolution_and_grid_refeed(self):
        model = FirdariaFactory.from_subject(day_subject(), target_date="2026-06-04")
        self.assertIsNotNone(model.current)
        assert model.current is not None
        # June 1990 birth: Sun 0-10, Venus 10-18, Mercury 18-31, Moon 31-40.
        self.assertEqual(model.current.lord, "Moon")
        self.assertIsNotNone(model.current_sub)
        # A serialized boundary re-fed as target resolves the same period.
        refed = FirdariaFactory.from_subject(day_subject(), target_date=model.current.start)
        self.assertIsNotNone(refed.current)
        assert refed.current is not None
        self.assertEqual(refed.current.lord, model.current.lord)
        self.assertEqual(refed.current.start, model.current.start)

    def test_birth_moment_selects_first_period(self):
        # Periods open at the birth time of day, so a bare birth date
        # (midnight) predates the timeline and selects nothing; the birth
        # timestamp itself lands in the opening period.
        pre = FirdariaFactory.from_subject(day_subject(), target_date="1990-06-15")
        self.assertIsNone(pre.current)
        model = FirdariaFactory.from_subject(day_subject(), target_date="1990-06-15T14:30:00")
        self.assertIsNotNone(model.current)
        assert model.current is not None
        self.assertEqual(model.current.lord, "Sun")
        self.assertIsNotNone(model.current_sub)
        assert model.current_sub is not None
        self.assertEqual(model.current_sub.lord, "Sun")

    def test_life_cap_clamps_output(self):
        model = FirdariaFactory.from_subject(day_subject(), target_date="2026-06-04", life_cap_years=0)
        self.assertEqual(len(model.periods), 1)
        self.assertEqual(model.periods[0].lord, "Sun")

    def test_composite_without_sect_is_refused(self):
        composite = midpoint_composite()
        self.assertIsNone(composite.is_diurnal)
        with self.assertRaises(KerykeionException) as raised:
            FirdariaFactory.from_subject(composite, target_date="2026-06-04")
        self.assertIn("is_diurnal", str(raised.exception))

    def test_malformed_target_is_refused(self):
        with self.assertRaises(KerykeionException):
            FirdariaFactory.from_subject(day_subject(), target_date="not-a-date")

    def test_bce_timeline(self):
        # Keep the ancient civil anchor and a supplied sect, independently of
        # whether the selected ephemeris covers the birth date.
        ancient = day_subject().model_copy(update={
            "year": -550,
            "month": 10,
            "day": 7,
            "iso_formatted_local_datetime": "-0550-10-07T12:00:00",
        })
        model = FirdariaFactory.from_subject(ancient, target_date="-0500-01-01")
        self.assertIsInstance(model.is_diurnal, bool)
        self.assertEqual(model.periods[0].age_start, 0)
        self.assertIsNotNone(model.current)

    def test_models_are_mutable_canonical(self):
        model = FirdariaFactory.from_subject(day_subject(), target_date="2026-06-04")
        dumped = model.model_dump()
        self.assertIn("periods", dumped)
        self.assertIn("current", dumped)
        self.assertIn("current_sub", dumped)


if __name__ == "__main__":
    unittest.main()
