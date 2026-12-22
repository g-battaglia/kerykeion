"""Installed public planetary-phenomena checks, not full Python 1:1 acceptance.

Exercises ``PlanetaryPhenomenaFactory.from_subject`` / ``from_julian_day``
through the installed wheel: source-exact signatures/defaults,
validation order and error texts, nine-planet coverage, per-call
agreement with the shared ``ephe.phenomena`` / ``ephe.calc_ut``
operations, solar-phase labeling, morning/evening geometry,
closed-handle lifecycle and explicit LEB serving. No Python astronomy
engine is imported; the analytical selection is explicitly labeled, not
default LibEphemeris parity. Remaining families (lunations, stations,
ingresses, nodes, transits) stay open.
"""

import argparse
import importlib.abc
import inspect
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
from kerykeion import AstrologicalSubjectFactory, PlanetaryPhenomenaFactory  # noqa: E402
from kerykeion.planetary_phenomena import (  # noqa: E402
    PlanetaryPhenomenaFactory as DirectFactory,
)
from kerykeion.planetary_phenomena.factory import classify_solar_phase  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, select_real_backend  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import (  # noqa: E402
    PlanetaryPhenomenaCollectionModel,
    PlanetaryPhenomenaModel,
    SolarPhaseThresholdsModel,
)

LEB_FILE = str(DEFAULT_LEB_FILE)

NINE_PLANETS = (
    "Moon", "Mercury", "Venus", "Mars", "Jupiter",
    "Saturn", "Uranus", "Neptune", "Pluto",
)

_PLANET_IDS = {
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


def birth_input():
    """Finite ordinary offline case; scalar astronomical outputs stay ephemeral."""
    return dict(name="Contract", year=2023, month=6, day=15, hour=14, minute=30,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)


def leb_available():
    return Path(LEB_FILE).is_file()


class PublicPlanetaryPhenomenaTests(unittest.TestCase):
    """Public phenomena ingress reads through the shared native boundary."""

    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        select_real_backend(backend.ephe)

    def test_export_surface_and_signatures(self):
        self.assertIs(kerykeion.PlanetaryPhenomenaFactory, PlanetaryPhenomenaFactory)
        self.assertIs(DirectFactory, PlanetaryPhenomenaFactory)
        self.assertIn("PlanetaryPhenomenaFactory", kerykeion.__all__)
        subject_params = inspect.signature(PlanetaryPhenomenaFactory.from_subject).parameters
        self.assertEqual(
            list(subject_params), ["subject", "planets", "solar_phase_thresholds"]
        )
        jd_params = inspect.signature(PlanetaryPhenomenaFactory.from_julian_day).parameters
        self.assertEqual(
            list(jd_params), ["julian_day", "planets", "solar_phase_thresholds"]
        )
        self.assertEqual(
            PlanetaryPhenomenaFactory.from_subject.__defaults__, (None, None)
        )
        self.assertEqual(
            PlanetaryPhenomenaFactory.from_julian_day.__defaults__, (None, None)
        )
        # The lazy schemas homes resolve to the landed canonical models.
        import kerykeion.schemas as schemas

        self.assertIs(schemas.PlanetaryPhenomenaModel, PlanetaryPhenomenaModel)
        self.assertIs(
            schemas.PlanetaryPhenomenaCollectionModel, PlanetaryPhenomenaCollectionModel
        )

    def test_from_subject_nine_planets_and_model_shapes(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        collection = PlanetaryPhenomenaFactory.from_subject(subject)
        self.assertIsInstance(collection, PlanetaryPhenomenaCollectionModel)
        self.assertEqual(collection.julian_day, subject.julian_day)
        self.assertEqual(
            collection.iso_datetime, subject.iso_formatted_utc_datetime
        )
        self.assertEqual(
            [entry.name for entry in collection.phenomena], list(NINE_PLANETS)
        )
        self.assertEqual(collection.solar_phase_thresholds, SolarPhaseThresholdsModel())
        for entry in collection.phenomena:
            self.assertIsInstance(entry, PlanetaryPhenomenaModel)
            self.assertIn(entry.solar_phase, ("cazimi", "combust", "under_the_beams", "free"))

    def test_entries_agree_with_per_call_operations(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        collection = PlanetaryPhenomenaFactory.from_subject(subject)
        sun_lon = float(backend.ephe.calc_ut(subject.julian_day, 0)[0][0])
        for entry in collection.phenomena:
            hit = backend.ephe.pheno_ut(subject.julian_day, _PLANET_IDS[entry.name], 258)
            self.assertEqual(entry.phase_angle, round(float(hit[0]), 6))
            self.assertEqual(entry.phase, round(float(hit[1]), 6))
            self.assertEqual(entry.elongation, round(float(hit[2]), 6))
            self.assertEqual(
                entry.apparent_diameter, round(float(hit[3]), 8)
            )
            self.assertEqual(
                entry.apparent_magnitude, round(float(hit[4]), 4)
            )
            self.assertEqual(
                entry.solar_phase,
                classify_solar_phase(
                    entry.elongation, collection.solar_phase_thresholds
                ),
            )
            if entry.name in ("Mercury", "Venus"):
                planet_lon = float(
                    backend.ephe.calc_ut(
                        subject.julian_day, _PLANET_IDS[entry.name]
                    )[0][0]
                )
                morning = ((planet_lon - sun_lon) % 360) > 180
                self.assertEqual(entry.is_morning_star, morning)
                self.assertEqual(entry.is_evening_star, not morning)
            else:
                self.assertIsNone(entry.is_morning_star)
                self.assertIsNone(entry.is_evening_star)
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_from_julian_day_matches_subject_path(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        via_subject = PlanetaryPhenomenaFactory.from_subject(subject)
        via_jd = PlanetaryPhenomenaFactory.from_julian_day(subject.julian_day)
        self.assertEqual(via_jd.iso_datetime, "")
        self.assertEqual(via_jd.julian_day, subject.julian_day)
        self.assertEqual(via_jd.model_dump(), {**via_subject.model_dump(), "iso_datetime": ""})

    def test_planet_subset_and_unknown_refusals(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        pair = PlanetaryPhenomenaFactory.from_subject(subject, planets=["Venus", "Mars"])
        self.assertEqual([entry.name for entry in pair.phenomena], ["Venus", "Mars"])
        with self.assertRaises(ValueError) as caught:
            PlanetaryPhenomenaFactory.from_subject(subject, planets=["mercury"])
        self.assertIn("Unknown planets: mercury", str(caught.exception))
        with self.assertRaises(ValueError) as caught:
            PlanetaryPhenomenaFactory.from_subject(subject, planets=["Venuss"])
        self.assertIn("Unknown planets: Venuss", str(caught.exception))
        with self.assertRaises(ValueError) as caught:
            PlanetaryPhenomenaFactory.from_julian_day(
                subject.julian_day, planets=["Sun"]
            )
        self.assertIn("Unknown planets: Sun", str(caught.exception))

    def test_solar_phase_thresholds_default_custom_and_boundaries(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        default = PlanetaryPhenomenaFactory.from_subject(subject)
        self.assertEqual(default.solar_phase_thresholds.cazimi_deg, 0.2833)
        custom = SolarPhaseThresholdsModel(
            cazimi_deg=1.0, combust_deg=10.0, under_beams_deg=20.0
        )
        relabeled = PlanetaryPhenomenaFactory.from_subject(
            subject, solar_phase_thresholds=custom
        )
        self.assertEqual(relabeled.solar_phase_thresholds, custom)
        for plain, relabeled_entry in zip(default.phenomena, relabeled.phenomena):
            self.assertEqual(
                relabeled_entry.solar_phase,
                classify_solar_phase(plain.elongation, custom),
            )
        # Strict cut-off walk: exactly on a cut-off takes the outer name.
        self.assertEqual(classify_solar_phase(0.1, custom), "cazimi")
        self.assertEqual(classify_solar_phase(1.0, custom), "combust")
        self.assertEqual(classify_solar_phase(10.0, custom), "under_the_beams")
        self.assertEqual(classify_solar_phase(20.0, custom), "free")
        with self.assertRaises(ValueError):
            SolarPhaseThresholdsModel(cazimi_deg=9.0, combust_deg=8.5, under_beams_deg=17.0)

    def test_moon_carries_a_solar_phase_label(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        collection = PlanetaryPhenomenaFactory.from_subject(subject, planets=["Moon"])
        self.assertEqual(len(collection.phenomena), 1)
        self.assertEqual(collection.phenomena[0].name, "Moon")
        self.assertIsNotNone(collection.phenomena[0].solar_phase)

    def test_missing_jd_and_non_finite_refusals(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        subject.julian_day = None
        with self.assertRaises(KerykeionException) as caught:
            PlanetaryPhenomenaFactory.from_subject(subject)
        self.assertIn("missing Julian Day", str(caught.exception))
        with self.assertRaises(ValueError) as caught:
            PlanetaryPhenomenaFactory.from_julian_day(float("nan"))
        self.assertEqual(str(caught.exception), "julian_day must be a finite number")
        with self.assertRaises(ValueError):
            PlanetaryPhenomenaFactory.from_julian_day(float("inf"))

    def test_closed_handle_refuses(self):
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            PlanetaryPhenomenaFactory.from_subject(subject)
        with self.assertRaises(backend.EpheSessionClosedError):
            PlanetaryPhenomenaFactory.from_julian_day(subject.julian_day)
        backend.ephe.reopen()
        collection = PlanetaryPhenomenaFactory.from_subject(subject)
        self.assertEqual(len(collection.phenomena), 9)

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves(self):
        backend.ephe.select_leb(LEB_FILE)
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        collection = PlanetaryPhenomenaFactory.from_subject(subject)
        self.assertEqual(len(collection.phenomena), 9)
        for entry in collection.phenomena:
            self.assertIn(
                entry.solar_phase, ("cazimi", "combust", "under_the_beams", "free")
            )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
