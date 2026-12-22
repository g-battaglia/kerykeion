"""Installed public mutual-receptions checks.

Exercises the public ``MutualReceptionsFactory.from_subject`` ingress
through the installed wheel: export surface, ordinary-subject shape,
planted domicile/exaltation detections with ruler agreement,
deterministic negatives, deduplication, heliocentric refusal,
missing-planet tolerance, classical-only participation and mutable
canonical models. No Python astronomy engine is imported; the factory
is pure dignity/sign arithmetic over already-computed subjects, which
is not default LibEphemeris parity.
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
    MutualReceptionsFactory,
)
from kerykeion.dignities.rulers import (  # noqa: E402
    get_domicile_ruler,
    get_exaltation_ruler,
)
from kerykeion.receptions.factory import (  # noqa: E402
    CLASSICAL_PLANET_FIELDS,
    MutualReceptionsFactory as DirectFactory,
)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import MutualReceptionsModel  # noqa: E402


def rome_subject():
    """Finite ordinary offline subject; scalar outputs stay ephemeral."""
    return AstrologicalSubjectFactory.from_birth_data(
        "Rome", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False,
    )


def planted_subject(signs):
    """Ordinary subject with every classical planet moved to fixed signs."""
    subject = rome_subject()
    for field, sign in zip(CLASSICAL_PLANET_FIELDS, signs):
        getattr(subject, field).sign = sign
    return subject


class PublicReceptionsTests(unittest.TestCase):
    """Public receptions ingress preserves the pinned factory contract."""

    def test_export_surface(self):
        import kerykeion
        import kerykeion.receptions
        self.assertIs(kerykeion.MutualReceptionsFactory, kerykeion.receptions.MutualReceptionsFactory)
        self.assertIs(kerykeion.MutualReceptionsFactory, DirectFactory)
        self.assertEqual(list(kerykeion.receptions.__all__), ["MutualReceptionsFactory"])
        self.assertIn("MutualReceptionsFactory", kerykeion.__all__)
        self.assertTrue(inspect.ismethod(MutualReceptionsFactory.from_subject))
        self.assertEqual(
            CLASSICAL_PLANET_FIELDS,
            ("sun", "moon", "mercury", "venus", "mars", "jupiter", "saturn"),
        )

    def test_ordinary_subject_shape(self):
        model = MutualReceptionsFactory.from_subject(rome_subject())
        self.assertIsInstance(model, MutualReceptionsModel)
        self.assertIsInstance(model.receptions, list)
        for entry in model.receptions:
            self.assertIn(entry.reception_type, ("domicile", "exaltation"))
            self.assertNotEqual(entry.first_planet, entry.second_planet)

    def test_planted_domicile_reception(self):
        # Sun in Libra (Venus-ruled) and Venus in Leo (Sun-ruled).
        subject = planted_subject(("Lib", "Can", "Gem", "Leo", "Sag", "Pis", "Aqu"))
        model = MutualReceptionsFactory.from_subject(subject)
        pairs = {(e.first_planet, e.second_planet, e.reception_type) for e in model.receptions}
        self.assertIn(("Sun", "Venus", "domicile"), pairs)
        for entry in model.receptions:
            if entry.reception_type != "domicile":
                continue
            first = getattr(subject, entry.first_planet.lower())
            second = getattr(subject, entry.second_planet.lower())
            self.assertEqual(get_domicile_ruler(first.sign), entry.second_planet)
            self.assertEqual(get_domicile_ruler(second.sign), entry.first_planet)

    def test_planted_exaltation_reception(self):
        # Sun in Capricorn (Mars-exalted) and Mars in Aries (Sun-exalted).
        subject = planted_subject(("Cap", "Can", "Gem", "Lib", "Ari", "Pis", "Aqu"))
        model = MutualReceptionsFactory.from_subject(subject)
        pairs = {(e.first_planet, e.second_planet, e.reception_type) for e in model.receptions}
        self.assertIn(("Sun", "Mars", "exaltation"), pairs)
        for entry in model.receptions:
            if entry.reception_type != "exaltation":
                continue
            first = getattr(subject, entry.first_planet.lower())
            second = getattr(subject, entry.second_planet.lower())
            self.assertEqual(get_exaltation_ruler(first.sign), entry.second_planet)
            self.assertEqual(get_exaltation_ruler(second.sign), entry.first_planet)

    def test_all_leo_has_no_reception(self):
        model = MutualReceptionsFactory.from_subject(planted_subject(("Leo",) * 7))
        self.assertEqual(model.receptions, [])

    def test_entries_are_deduplicated(self):
        model = MutualReceptionsFactory.from_subject(rome_subject())
        keys = [
            (tuple(sorted((e.first_planet, e.second_planet))), e.reception_type)
            for e in model.receptions
        ]
        self.assertEqual(len(keys), len(set(keys)))

    def test_heliocentric_chart_is_refused(self):
        helio = AstrologicalSubjectFactory.from_birth_data(
            "Helio", 1990, 6, 15, 14, 30, lng=12.5, lat=41.9,
            tz_str="Europe/Rome", online=False, perspective_type="Heliocentric",
        )
        with self.assertRaises(KerykeionException) as raised:
            MutualReceptionsFactory.from_subject(helio)
        self.assertIn("terrestrial", str(raised.exception))

    def test_missing_planet_is_skipped(self):
        subject = rome_subject()
        subject.saturn = None
        model = MutualReceptionsFactory.from_subject(subject)
        for entry in model.receptions:
            self.assertNotIn("Saturn", (entry.first_planet, entry.second_planet))

    def test_only_classical_planets_participate(self):
        model = MutualReceptionsFactory.from_subject(rome_subject())
        classical = {"Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn"}
        for entry in model.receptions:
            self.assertIn(entry.first_planet, classical)
            self.assertIn(entry.second_planet, classical)

    def test_models_are_mutable_canonical(self):
        model = MutualReceptionsFactory.from_subject(rome_subject())
        dumped = model.model_dump()
        self.assertIn("receptions", dumped)
        self.assertIsInstance(dumped["receptions"], list)


if __name__ == "__main__":
    unittest.main()
