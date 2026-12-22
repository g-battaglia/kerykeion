"""Installed public profections checks.

Exercises the public ``ProfectionsFactory.from_subject`` ingress through
the installed wheel: export surface, age/house/lord shape, 12-year cycling,
Feb-29 anniversary roll, window clamping, pre-birth/missing-cusp/malformed
refusals, a BCE timeline and domicile-lord agreement. No Python astronomy
engine is imported. The factory uses civil dates and supplied house cusps.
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
    ProfectionsFactory,
)
from kerykeion.dignities.rulers import get_domicile_ruler  # noqa: E402
from kerykeion.profections.factory import (  # noqa: E402
    HOUSE_CUSP_FIELDS,
    ProfectionsFactory as DirectFactory,
)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402


def rome_subject():
    """Finite ordinary offline subject; scalar outputs stay ephemeral."""
    return AstrologicalSubjectFactory.from_birth_data(
        "Rome", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )


class PublicProfectionsTests(unittest.TestCase):
    """Public profections ingress preserves the pinned factory contract."""

    def test_export_surface(self):
        import kerykeion
        import kerykeion.profections
        self.assertIs(kerykeion.ProfectionsFactory, kerykeion.profections.ProfectionsFactory)
        self.assertIs(kerykeion.ProfectionsFactory, DirectFactory)
        self.assertEqual(list(kerykeion.profections.__all__), ["ProfectionsFactory"])
        self.assertIn("ProfectionsFactory", kerykeion.__all__)
        parameters = inspect.signature(ProfectionsFactory.from_subject).parameters
        self.assertIsNone(parameters["target_date"].default)
        self.assertEqual(parameters["years_before"].default, 3)
        self.assertEqual(parameters["years_after"].default, 4)
        self.assertEqual(len(HOUSE_CUSP_FIELDS), 12)
        self.assertEqual(HOUSE_CUSP_FIELDS[0], "first_house")
        self.assertEqual(HOUSE_CUSP_FIELDS[-1], "twelfth_house")

    def test_age_house_window_shape(self):
        # 1990-06-15 birth, 2026-06-04 target: anniversary not yet reached.
        model = ProfectionsFactory.from_subject(rome_subject(), target_date="2026-06-04")
        self.assertEqual(model.current.age, 35)
        self.assertEqual(model.current.house, (35 % 12) + 1)
        self.assertEqual(len(model.years), 3 + 4 + 1)
        ages = [entry.age for entry in model.years]
        self.assertEqual(ages, list(range(32, 40)))
        self.assertIs(model.current, model.years[3])
        for entry in model.years:
            self.assertEqual(entry.house, (entry.age % 12) + 1)
            self.assertEqual(entry.lord, get_domicile_ruler(entry.sign))

    def test_birth_anniversary_opens_first_house(self):
        model = ProfectionsFactory.from_subject(rome_subject(), target_date="1990-06-15")
        self.assertEqual(model.current.age, 0)
        self.assertEqual(model.current.house, 1)
        self.assertEqual(model.current.year_start, "1990-06-15")

    def test_feb29_rolls_to_march_in_common_years(self):
        leap = AstrologicalSubjectFactory.from_birth_data(
            "Leap", 2000, 2, 29, 12, 0, lng=12.5, lat=41.9,
            tz_str="Europe/Rome", online=False,
        )
        model = ProfectionsFactory.from_subject(leap, target_date="2001-06-01")
        self.assertEqual(model.current.age, 1)
        by_age = {entry.age: entry for entry in model.years}
        self.assertEqual(by_age[0].year_start, "2000-02-29")
        self.assertEqual(by_age[0].year_end, "2001-03-01")
        self.assertEqual(by_age[1].year_start, "2001-03-01")

    def test_window_clamps_negative_counts(self):
        model = ProfectionsFactory.from_subject(
            rome_subject(), target_date="2026-06-04", years_before=-5, years_after=0,
        )
        self.assertEqual([entry.age for entry in model.years], [35])
        self.assertEqual(model.current.age, 35)

    def test_pre_birth_target_is_refused(self):
        with self.assertRaises(KerykeionException) as raised:
            ProfectionsFactory.from_subject(rome_subject(), target_date="1980-01-01")
        self.assertIn("no profection year exists yet", str(raised.exception))

    def test_missing_cusp_is_refused(self):
        subject = rome_subject()
        subject.first_house = None
        with self.assertRaises(KerykeionException) as raised:
            ProfectionsFactory.from_subject(subject, target_date="2026-06-04")
        self.assertIn("twelve house cusps", str(raised.exception))
        self.assertIn("first_house", str(raised.exception))

    def test_malformed_target_is_refused(self):
        with self.assertRaises(KerykeionException):
            ProfectionsFactory.from_subject(rome_subject(), target_date="not-a-date")

    def test_bce_timeline(self):
        # Profections depend on civil dates and supplied cusps. The selected
        # base LEB does not cover -550, so use those same public inputs directly.
        ancient = rome_subject().model_copy(update={
            "year": -550,
            "month": 10,
            "day": 7,
            "iso_formatted_local_datetime": "-0550-10-07T12:00:00",
        })
        model = ProfectionsFactory.from_subject(ancient, target_date="-0500-01-01")
        self.assertEqual(model.current.age, 49)
        self.assertEqual(model.current.house, (49 % 12) + 1)
        self.assertIsNotNone(model.current.year_start)

    def test_models_are_mutable_canonical(self):
        model = ProfectionsFactory.from_subject(rome_subject(), target_date="2026-06-04")
        dumped = model.model_dump()
        self.assertIn("current", dumped)
        self.assertIn("years", dumped)
        self.assertIn("lord", dumped["current"])


if __name__ == "__main__":
    unittest.main()
