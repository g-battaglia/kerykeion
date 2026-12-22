"""Installed public horary-indicators checks.

Exercises the public ``HoraryIndicatorsFactory.from_subject`` ingress
through the installed wheel: export surface, ordinary-subject shape,
cusp-rulership agreement, Ascendant early/late/judgeable bands, Moon
void-of-course flags, Saturn considerations, terrestrial-frame refusal,
receptions agreement and mutable canonical models. No Python astronomy
engine is imported; the factory is pure dignity/sign/house-cusp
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
    HoraryIndicatorsFactory,
    MutualReceptionsFactory,
)
from kerykeion.dignities.rulers import get_domicile_ruler  # noqa: E402
from kerykeion.horary.factory import (  # noqa: E402
    EARLY_ASC_DEGREE,
    LATE_ASC_DEGREE,
    HOUSE_CUSP_FIELDS,
    HOUSE_NAME_TO_NUMBER,
    HoraryIndicatorsFactory as DirectFactory,
)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import HoraryIndicatorsModel  # noqa: E402


def rome_subject():
    """Finite ordinary offline subject; scalar outputs stay ephemeral."""
    return AstrologicalSubjectFactory.from_birth_data(
        "Question", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )


class PublicHoraryTests(unittest.TestCase):
    """Public horary ingress preserves the pinned factory contract."""

    def test_export_surface(self):
        import kerykeion
        import kerykeion.horary
        self.assertIs(kerykeion.HoraryIndicatorsFactory, kerykeion.horary.HoraryIndicatorsFactory)
        self.assertIs(kerykeion.HoraryIndicatorsFactory, DirectFactory)
        self.assertEqual(list(kerykeion.horary.__all__), ["HoraryIndicatorsFactory"])
        self.assertIn("HoraryIndicatorsFactory", kerykeion.__all__)
        self.assertTrue(inspect.ismethod(HoraryIndicatorsFactory.from_subject))
        self.assertEqual(EARLY_ASC_DEGREE, 3.0)
        self.assertEqual(LATE_ASC_DEGREE, 27.0)
        self.assertEqual(len(HOUSE_CUSP_FIELDS), 12)
        self.assertEqual(HOUSE_CUSP_FIELDS[0], "first_house")
        self.assertEqual(HOUSE_CUSP_FIELDS[6], "seventh_house")
        self.assertEqual(HOUSE_NAME_TO_NUMBER["First_House"], 1)
        self.assertEqual(HOUSE_NAME_TO_NUMBER["Seventh_House"], 7)
        params = inspect.signature(HoraryIndicatorsFactory.from_subject).parameters
        self.assertIn("subject", params)
        self.assertIn("is_moon_void", params)
        self.assertIsNone(params["is_moon_void"].default)
        self.assertEqual(params["is_moon_void"].kind, inspect.Parameter.KEYWORD_ONLY)

    def test_ordinary_subject_shape(self):
        model = HoraryIndicatorsFactory.from_subject(rome_subject())
        self.assertIsInstance(model, HoraryIndicatorsModel)
        self.assertEqual(model.querent.house, 1)
        self.assertEqual(model.quesited.house, 7)
        self.assertIsNotNone(model.ascendant_degree)
        self.assertGreaterEqual(model.ascendant_degree, 0.0)
        self.assertLess(model.ascendant_degree, 30.0)
        asc_keys = {c.key for c in model.considerations} & {
            "asc_early_degree", "asc_late_degree", "asc_judgeable",
        }
        self.assertEqual(len(asc_keys), 1)
        self.assertIsInstance(model.mutual_receptions, list)

    def test_significators_follow_cusp_rulership(self):
        subject = rome_subject()
        model = HoraryIndicatorsFactory.from_subject(subject)
        first_cusp = getattr(subject, "first_house")
        seventh_cusp = getattr(subject, "seventh_house")
        self.assertEqual(model.querent.sign, first_cusp.sign)
        self.assertEqual(model.quesited.sign, seventh_cusp.sign)
        self.assertEqual(model.querent.ruler, get_domicile_ruler(first_cusp.sign))
        self.assertEqual(model.quesited.ruler, get_domicile_ruler(seventh_cusp.sign))
        for spec in (model.querent, model.quesited):
            ruler_point = getattr(subject, spec.ruler.lower())
            self.assertEqual(spec.ruler_sign, ruler_point.sign)
            self.assertEqual(spec.ruler_house, ruler_point.house)

    def test_asc_early_degree(self):
        subject = rome_subject()
        subject.ascendant.position = 1.0
        model = HoraryIndicatorsFactory.from_subject(subject)
        keys = {c.key: c.status for c in model.considerations}
        self.assertEqual(keys.get("asc_early_degree"), "caution")
        self.assertNotIn("asc_late_degree", keys)
        self.assertNotIn("asc_judgeable", keys)

    def test_asc_late_degree(self):
        subject = rome_subject()
        subject.ascendant.position = 28.0
        model = HoraryIndicatorsFactory.from_subject(subject)
        keys = {c.key: c.status for c in model.considerations}
        self.assertEqual(keys.get("asc_late_degree"), "caution")
        self.assertNotIn("asc_early_degree", keys)
        self.assertNotIn("asc_judgeable", keys)

    def test_moon_void_flags(self):
        voided = HoraryIndicatorsFactory.from_subject(rome_subject(), is_moon_void=True)
        clear = HoraryIndicatorsFactory.from_subject(rome_subject(), is_moon_void=False)
        silent = HoraryIndicatorsFactory.from_subject(rome_subject())
        void_keys = {c.key: c.status for c in voided.considerations}
        clear_keys = {c.key: c.status for c in clear.considerations}
        silent_keys = {c.key for c in silent.considerations}
        self.assertEqual(void_keys.get("moon_void"), "caution")
        self.assertEqual(clear_keys.get("moon_not_void"), "favorable")
        self.assertNotIn("moon_void", silent_keys)
        self.assertNotIn("moon_not_void", silent_keys)

    def test_saturn_considerations(self):
        first = rome_subject()
        first.saturn.house = "First_House"
        seventh = rome_subject()
        seventh.saturn.house = "Seventh_House"
        first_keys = {c.key: c.status for c in HoraryIndicatorsFactory.from_subject(first).considerations}
        seventh_keys = {c.key: c.status for c in HoraryIndicatorsFactory.from_subject(seventh).considerations}
        self.assertEqual(first_keys.get("saturn_in_first"), "caution")
        self.assertEqual(seventh_keys.get("saturn_in_seventh"), "caution")

    def test_heliocentric_chart_is_refused(self):
        helio = AstrologicalSubjectFactory.from_birth_data(
            "Helio", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
            tz_str="Europe/Rome", online=False, perspective_type="Heliocentric",
        )
        with self.assertRaises(KerykeionException) as raised:
            HoraryIndicatorsFactory.from_subject(helio)
        self.assertIn("terrestrial", str(raised.exception))

    def test_receptions_agree_with_receptions_factory(self):
        subject = rome_subject()
        model = HoraryIndicatorsFactory.from_subject(subject)
        expected = MutualReceptionsFactory.from_subject(subject).receptions
        self.assertEqual(
            [e.model_dump() for e in model.mutual_receptions],
            [e.model_dump() for e in expected],
        )

    def test_models_are_mutable_canonical(self):
        model = HoraryIndicatorsFactory.from_subject(rome_subject())
        dumped = model.model_dump()
        self.assertIn("querent", dumped)
        self.assertIn("quesited", dumped)
        self.assertIn("considerations", dumped)
        self.assertIn("mutual_receptions", dumped)
        model.quesited.house = 7
        self.assertEqual(model.quesited.house, 7)


if __name__ == "__main__":
    unittest.main()
