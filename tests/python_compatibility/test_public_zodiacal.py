"""Installed public zodiacal-releasing checks.

Exercises the public ``ZodiacalReleasingFactory.from_subject`` ingress
through the installed wheel: export surface, ordinary-subject fortune
shape, spirit-lot mirror, subdivision levels with target-date path,
loosing-of-the-bond jumps, Fortune-anchored angularity, refusal texts
and mutable canonical models. No Python astronomy engine is imported;
the factory is pure lot/sign arithmetic over already-computed
subjects, which is not default LibEphemeris parity.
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
    ZodiacalReleasingFactory,
)
from kerykeion.dignities.rulers import get_domicile_ruler  # noqa: E402
from kerykeion.zodiacal_releasing.factory import (  # noqa: E402
    DEFAULT_LIFE_CAP_YEARS,
    GENERAL_YEARS,
    TROPICAL_YEAR_DAYS,
    ZodiacalReleasingFactory as DirectFactory,
)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import ZodiacalReleasingModel  # noqa: E402


def rome_subject():
    """Finite ordinary offline subject; scalar outputs stay ephemeral."""
    return AstrologicalSubjectFactory.from_birth_data(
        "Jane", 1990, 6, 15, 12, 0, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )


class PublicZodiacalTests(unittest.TestCase):
    """Public zodiacal-releasing ingress preserves the pinned factory contract."""

    def test_export_surface(self):
        import kerykeion
        import kerykeion.zodiacal_releasing
        self.assertIs(kerykeion.ZodiacalReleasingFactory, kerykeion.zodiacal_releasing.ZodiacalReleasingFactory)
        self.assertIs(kerykeion.ZodiacalReleasingFactory, DirectFactory)
        self.assertEqual(list(kerykeion.zodiacal_releasing.__all__), ["ZodiacalReleasingFactory"])
        self.assertIn("ZodiacalReleasingFactory", kerykeion.__all__)
        self.assertTrue(inspect.ismethod(ZodiacalReleasingFactory.from_subject))
        params = inspect.signature(ZodiacalReleasingFactory.from_subject).parameters
        self.assertIn("subject", params)
        self.assertEqual(params["lot"].default, "fortune")
        self.assertEqual(params["levels"].default, 2)
        self.assertIsNone(params["target_date"].default)
        self.assertEqual(params["life_cap_years"].default, DEFAULT_LIFE_CAP_YEARS)
        for name in ("lot", "levels", "target_date", "life_cap_years"):
            self.assertEqual(params[name].kind, inspect.Parameter.KEYWORD_ONLY)
        self.assertEqual(DEFAULT_LIFE_CAP_YEARS, 100)
        self.assertEqual(GENERAL_YEARS["Aqu"], 30)
        self.assertAlmostEqual(TROPICAL_YEAR_DAYS, 365.2422)

    def test_fortune_shape(self):
        model = ZodiacalReleasingFactory.from_subject(rome_subject())
        self.assertIsInstance(model, ZodiacalReleasingModel)
        self.assertEqual(model.lot, "fortune")
        self.assertGreaterEqual(model.lot_degree, 0.0)
        self.assertLess(model.lot_degree, 360.0)
        self.assertTrue(len(model.periods) > 0)
        first = model.periods[0]
        self.assertEqual(first.sign, model.lot_sign)
        self.assertEqual(first.level, 1)
        self.assertFalse(first.is_loosing_the_bond)
        self.assertEqual(model.current_path, [])
        for period in model.periods:
            self.assertEqual(period.ruler, get_domicile_ruler(period.sign))
            self.assertEqual(period.years, GENERAL_YEARS[period.sign])
            for child in period.subperiods:
                self.assertEqual(child.level, 2)
                self.assertAlmostEqual(child.years, GENERAL_YEARS[child.sign] / 12.0)

    def test_spirit_lot_mirrors_fortune(self):
        subject = rome_subject()
        fortune = ZodiacalReleasingFactory.from_subject(subject, lot="fortune")
        spirit = ZodiacalReleasingFactory.from_subject(subject, lot="spirit")
        self.assertEqual(spirit.lot, "spirit")
        self.assertNotEqual(spirit.lot_sign, fortune.lot_sign)
        self.assertNotAlmostEqual(spirit.lot_degree, fortune.lot_degree)

    def test_levels_and_current_path(self):
        dated = ZodiacalReleasingFactory.from_subject(
            rome_subject(), levels=3, target_date="2026-06-04")
        self.assertEqual(len(dated.current_path), 3)
        self.assertEqual([p.level for p in dated.current_path], [1, 2, 3])
        self.assertIn(dated.current_path[0].sign, [p.sign for p in dated.periods])
        self.assertIn(dated.current_path[1].sign,
                      [c.sign for c in dated.current_path[0].subperiods])
        clamped = ZodiacalReleasingFactory.from_subject(rome_subject(), levels=99)
        self.assertTrue(all(len(p.subperiods) > 0 for p in clamped.periods))
        self.assertTrue(all(len(c.subperiods) == 0 for p in clamped.periods for c in p.subperiods))

    def test_loosing_of_the_bond_jump(self):
        model = ZodiacalReleasingFactory.from_subject(
            rome_subject(), levels=1, life_cap_years=250)
        lobs = [p for p in model.periods if p.is_loosing_the_bond]
        self.assertTrue(len(lobs) > 0)
        idx = model.periods.index(lobs[0])
        self.assertGreater(idx, 0)
        self.assertFalse(model.periods[0].is_loosing_the_bond)

    def test_angularity_counts_from_fortune(self):
        from kerykeion.schemas.literals import SIGN_CODES
        subject = rome_subject()
        fortune = ZodiacalReleasingFactory.from_subject(subject, lot="fortune")
        spirit = ZodiacalReleasingFactory.from_subject(subject, lot="spirit")
        fortune_idx = SIGN_CODES.index(fortune.lot_sign)
        for model in (fortune, spirit):
            for period in model.periods:
                expected = (SIGN_CODES.index(period.sign) - fortune_idx) % 12 in (0, 3, 6, 9)
                self.assertEqual(period.is_angular, expected, period.sign)

    def test_unknown_lot_is_refused(self):
        with self.assertRaises(KerykeionException) as raised:
            ZodiacalReleasingFactory.from_subject(rome_subject(), lot="luck")
        self.assertIn("Unknown lot", str(raised.exception))

    def test_bad_target_date_is_refused(self):
        with self.assertRaises(KerykeionException) as raised:
            ZodiacalReleasingFactory.from_subject(rome_subject(), target_date="not-a-date")
        self.assertIn("target_date", str(raised.exception))
        with self.assertRaises(KerykeionException) as raised:
            ZodiacalReleasingFactory.from_subject(
                rome_subject(), target_date="2026-06-04T00:00:00+00:00")
        self.assertIn("timezone-naive", str(raised.exception))

    def test_missing_ascendant_is_refused(self):
        subject = rome_subject()
        subject.ascendant = None
        with self.assertRaises(KerykeionException) as raised:
            ZodiacalReleasingFactory.from_subject(subject)
        self.assertIn("birth time", str(raised.exception))

    def test_models_are_mutable_canonical(self):
        model = ZodiacalReleasingFactory.from_subject(rome_subject())
        dumped = model.model_dump()
        self.assertIn("lot", dumped)
        self.assertIn("lot_sign", dumped)
        self.assertIn("periods", dumped)
        self.assertIn("current_path", dumped)
        model.lot_sign = model.lot_sign
        self.assertEqual(model.periods[0].level, 1)


if __name__ == "__main__":
    unittest.main()
