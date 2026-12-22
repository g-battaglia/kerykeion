"""Installed public dominants checks.

Exercises the public ``DominantsFactory`` ingress through the installed
wheel: export surface, the three built-in schools on an ordinary offline
subject, custom-strategy dispatch, refusal paths, the ``from_birth_data``
convenience, ruler-table agreement and mutable canonical models. The
prenatal syzygy must resolve through the shared native position service;
only actual backend failures drop this optional place. Source bisection,
tropical acquisition and conversion to the subject's zodiac stay unchanged.
The fixture uses the selected native owner without importing a Python engine.
"""

import logging
import importlib.abc
import inspect
import sys
import unittest
from types import SimpleNamespace
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import (  # noqa: E402
    AstrologicalSubjectFactory,
    DominantsFactory,
)
from kerykeion.dominants import (  # noqa: E402
    AlmutenFigurisStrategy,
    BaseDominantStrategy,
    DominantStrategy,
    ElementalBalanceStrategy,
    ModernDominantStrategy,
)
from kerykeion.dominants.base import DominantsConfig  # noqa: E402
from kerykeion.dominants.factory import (  # noqa: E402
    DominantsFactory as DirectFactory,
)
from kerykeion.dominants.utils import (  # noqa: E402
    part_of_fortune_degree,
    prenatal_syzygy,
)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import DominantsModel  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.dominants import utils  # noqa: E402
from compatibility_paths import select_real_backend  # noqa: E402


def rome_subject():
    """Finite ordinary offline subject; scalar outputs stay ephemeral."""
    return AstrologicalSubjectFactory.from_birth_data(
        "John", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )


class PublicDominantsTests(unittest.TestCase):
    """Public dominants ingress preserves the pinned factory contract."""

    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_export_surface(self):
        import kerykeion
        import kerykeion.dominants
        self.assertIs(kerykeion.DominantsFactory, kerykeion.dominants.DominantsFactory)
        self.assertIs(kerykeion.DominantsFactory, DirectFactory)
        self.assertIn("DominantsFactory", kerykeion.__all__)
        self.assertEqual(
            sorted(DominantsFactory.available_methods()),
            ["almuten_figuris", "elemental", "modern"],
        )
        params = inspect.signature(DominantsFactory.from_subject).parameters
        self.assertIn("subject", params)
        self.assertIn("strategy", params)
        self.assertEqual(params["strategy"].default, "modern")
        self.assertEqual(params["strategy"].kind, inspect.Parameter.KEYWORD_ONLY)
        self.assertIn("DominantStrategy", dir(kerykeion.dominants))
        self.assertTrue(issubclass(ModernDominantStrategy, BaseDominantStrategy))
        self.assertTrue(isinstance(ModernDominantStrategy(), DominantStrategy))

    def test_strategy_name_and_method_declarations(self):
        cases = (
            (BaseDominantStrategy, "base", None),
            (AlmutenFigurisStrategy, "almuten_figuris", "almuten_figuris"),
            (ElementalBalanceStrategy, "elemental", "elemental"),
            (ModernDominantStrategy, "modern", "modern"),
        )
        for strategy, name, method in cases:
            with self.subTest(strategy=strategy.__name__):
                self.assertEqual((strategy.name, strategy.method), (name, method))
                instance = strategy()
                self.assertEqual((instance.name, instance.method), (name, method))

    def test_modern_ordinary_shape(self):
        model = DominantsFactory.from_subject(rome_subject())
        self.assertIsInstance(model, DominantsModel)
        self.assertEqual(model.strategy_name, "modern")
        self.assertEqual(model.method, "modern")
        self.assertTrue(len(model.planets) >= 10)
        self.assertIsNotNone(model.dominant_planet)
        self.assertIsNotNone(model.dominant_sign)
        self.assertIsNotNone(model.dominant_element)
        total = sum(entry.percentage for entry in model.planets)
        self.assertAlmostEqual(total, 100.0, delta=1.0)
        ranks = [entry.rank for entry in model.planets]
        self.assertEqual(ranks, sorted(ranks))
        self.assertEqual(ranks[0], 1)

    def test_elemental_populates_only_its_categories(self):
        model = DominantsFactory.from_subject(rome_subject(), strategy="elemental")
        self.assertEqual(model.strategy_name, "elemental")
        self.assertTrue(len(model.elements) == 4)
        self.assertTrue(len(model.qualities) == 3)
        self.assertTrue(len(model.polarities) == 2)
        self.assertEqual(model.planets, [])
        self.assertEqual(model.signs, [])
        self.assertIsNotNone(model.dominant_element)
        self.assertIsNotNone(model.dominant_quality)
        self.assertIsNone(model.dominant_planet)
        total = sum(entry.percentage for entry in model.elements)
        self.assertAlmostEqual(total, 100.0, delta=1.0)

    def test_almuten_resolves_the_fifth_place(self):
        subject = rome_subject()
        syzygy = prenatal_syzygy(subject)
        self.assertIsNotNone(syzygy)
        self.assertLess(syzygy.julian_day, subject.julian_day)
        self.assertGreater(subject.julian_day - syzygy.julian_day, 0.0)
        self.assertLess(subject.julian_day - syzygy.julian_day, 30.0)
        self.assertIn(syzygy.kind, {"New", "Full"})
        model = DominantsFactory.from_subject(subject, strategy="almuten_figuris")
        self.assertEqual(model.strategy_name, "almuten_figuris")
        self.assertIsNotNone(model.dominant_planet)
        classical = {"Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn"}
        self.assertTrue({entry.name for entry in model.planets} <= classical)
        self.assertTrue(len(model.planets) == 7)
        # All five hylegiacal places are available, including the native syzygy.
        self.assertIsNotNone(part_of_fortune_degree(subject))
        self.assertIsNotNone(subject.sun)
        self.assertIsNotNone(subject.moon)
        self.assertIsNotNone(subject.ascendant)

    def test_syzygy_uses_patchable_native_sun_then_moon_reads(self):
        subject = rome_subject()
        with patch.object(backend.ephe, "calc_ut", wraps=backend.ephe.calc_ut) as read:
            syzygy = prenatal_syzygy(subject)
        self.assertIsNotNone(syzygy)
        self.assertGreaterEqual(read.call_count, 6)
        self.assertLessEqual(read.call_count, 124)
        self.assertEqual(read.call_count % 2, 0)
        for sun, moon in zip(read.call_args_list[::2], read.call_args_list[1::2]):
            self.assertEqual(sun.args[0], moon.args[0])
            self.assertEqual(sun.args[1:], (backend.ephe.SUN, 258))
            self.assertEqual(moon.args[1:], (backend.ephe.MOON, 258))
            for call in (sun, moon):
                self.assertEqual(call.kwargs, {})

    def test_full_moon_degree_uses_the_birth_sect_without_changing_the_instant(self):
        subject = rome_subject()
        day = prenatal_syzygy(subject.model_copy(update={"is_diurnal": True}))
        night = prenatal_syzygy(subject.model_copy(update={"is_diurnal": False}))
        self.assertIsNotNone(day)
        self.assertIsNotNone(night)
        self.assertEqual(day.kind, "Full")
        self.assertEqual(night.kind, "Full")
        self.assertEqual(day.julian_day, night.julian_day)
        with backend.ephemeris_session():
            sun = backend.ephe.calc_ut(day.julian_day, backend.ephe.SUN, 258)[0][0]
            moon = backend.ephe.calc_ut(day.julian_day, backend.ephe.MOON, 258)[0][0]
        self.assertEqual(day.degree, sun % 360.0)
        self.assertEqual(night.degree, moon % 360.0)

    def test_sidereal_syzygy_converts_only_the_final_tropical_degree(self):
        subject = AstrologicalSubjectFactory.from_birth_data(
            "John", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
            tz_str="Europe/Rome", online=False,
            zodiac_type="Sidereal", sidereal_mode="LAHIRI",
        )
        tropical_view = subject.model_copy(update={"zodiac_type": "Tropical"})
        tropical = prenatal_syzygy(tropical_view)
        sidereal = prenatal_syzygy(subject)
        self.assertIsNotNone(tropical)
        self.assertIsNotNone(sidereal)
        self.assertEqual(tropical.julian_day, sidereal.julian_day)
        self.assertEqual(tropical.kind, sidereal.kind)
        self.assertEqual(sidereal.degree, (tropical.degree - subject.ayanamsa_value) % 360.0)

    def test_backend_failure_drops_only_the_optional_place_and_resets_context(self):
        subject = rome_subject()
        failure = RuntimeError("injected Sun/Moon acquisition failure")
        with patch.object(backend.ephe, "calc_ut", side_effect=failure) as read, \
             self.assertLogs(logging.getLogger("kerykeion.dominants.utils"), level="DEBUG") as logged:
            self.assertIsNone(prenatal_syzygy(subject))
        self.assertEqual(read.call_count, 1)
        self.assertEqual(logged.records[0].msg, "Prenatal syzygy skipped (ephemeris unavailable): %s")
        self.assertIs(logged.records[0].args[0], failure)
        with patch.object(backend.ephe, "calc_ut", side_effect=failure):
            model = DominantsFactory.from_subject(subject, strategy="almuten_figuris")
        self.assertIsInstance(model, DominantsModel)
        self.assertEqual(len(model.planets), 7)

    def test_mid_search_backend_failure_remains_optional(self):
        subject = rome_subject()
        original = backend.ephe.calc_ut
        calls = 0
        failure = RuntimeError("injected bracket acquisition failure")

        def read(*args, **kwargs):
            nonlocal calls
            calls += 1
            if calls == 5:
                raise failure
            return original(*args, **kwargs)

        with patch.object(backend.ephe, "calc_ut", side_effect=read), \
             self.assertLogs(logging.getLogger("kerykeion.dominants.utils"), level="DEBUG") as logged:
            self.assertIsNone(prenatal_syzygy(subject))
        self.assertEqual(calls, 5)
        self.assertIs(logged.records[0].args[0], failure)

    def test_missing_birth_jd_never_acquires_astronomy(self):
        with patch.object(backend.ephe, "calc_ut", side_effect=AssertionError("unexpected read")):
            self.assertIsNone(prenatal_syzygy(SimpleNamespace(julian_day=None)))

    def test_unknown_method_is_refused(self):
        with self.assertRaises(KerykeionException) as raised:
            DominantsFactory.from_subject(rome_subject(), strategy="vedic")
        self.assertIn("Unknown dominant method", str(raised.exception))

    def test_invalid_strategy_object_is_refused(self):
        with self.assertRaises(KerykeionException) as raised:
            DominantsFactory.from_subject(rome_subject(), strategy=object())
        self.assertIn("strategy must be", str(raised.exception))

    def test_custom_strategy_dispatch(self):
        seen = {}

        class MySchool(BaseDominantStrategy):
            name = "my_school"

            def compute(self, subject, config):
                seen["config"] = config
                self.build_model(categories={})
                return self.build_model(categories={})

        model = DominantsFactory.from_subject(rome_subject(), strategy=MySchool())
        self.assertIsInstance(model, DominantsModel)
        self.assertEqual(model.strategy_name, "my_school")
        self.assertIsNone(model.method)
        self.assertIsInstance(seen["config"], DominantsConfig)

    def test_from_birth_data_convenience(self):
        model = DominantsFactory.from_birth_data(
            "John", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
            tz_str="Europe/Rome", online=False, strategy="elemental",
        )
        self.assertIsInstance(model, DominantsModel)
        self.assertEqual(model.strategy_name, "elemental")
        self.assertIsNotNone(model.dominant_element)

    def test_sign_entries_carry_known_domicile_rulers(self):
        from kerykeion.dignities.rulers import get_domicile_ruler
        from kerykeion.schemas.literals import SIGN_CODES
        subject = rome_subject()
        model = DominantsFactory.from_subject(subject, strategy="modern")
        self.assertTrue(len(model.signs) > 0)
        for entry in model.signs:
            self.assertIn(entry.name, SIGN_CODES)
            self.assertTrue(get_domicile_ruler(entry.name))

    def test_models_are_mutable_canonical(self):
        model = DominantsFactory.from_subject(rome_subject(), strategy="modern")
        dumped = model.model_dump()
        for key in ("planets", "signs", "elements", "qualities", "houses"):
            self.assertIn(key, dumped)
        model.dominant_planet = model.dominant_planet
        self.assertIsNotNone(model.dominant_planet)


if __name__ == "__main__":
    unittest.main()
