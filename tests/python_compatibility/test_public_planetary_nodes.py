"""Installed public planetary-nodes checks, not full Python 1:1 acceptance.

Exercises ``PlanetaryNodesFactory.from_subject`` / ``from_julian_day``
through the installed wheel: source-exact signatures/defaults, validation
order and error texts, planet subset/empty contracts, mean/osculating
methods, raw per-call ``ephe.nod_aps_ut`` reads with the source extended
sidereal rotation, generic-apsis derivation, closed-handle lifecycle and
explicit LEB serving. No Python astronomy engine is imported; the
analytical selection is explicitly labeled, not default LibEphemeris
parity. Remaining families (mundane aspects, transits) stay open.
"""

import argparse
import importlib.abc
import inspect
import math
import sys
import unittest
from pathlib import Path

from compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE, select_real_backend


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
import kerykeion  # noqa: E402
from kerykeion import AstrologicalSubjectFactory, PlanetaryNodesFactory, _native  # noqa: E402,F401
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.planetary_nodes.factory import (  # noqa: E402
    PlanetaryNodeModel,
    PlanetaryNodesCollectionModel,
)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402

LEB_FILE = str(DEFAULT_LEB_FILE)

EXPECTED_ORDER = (
    "Moon",
    "Mercury",
    "Venus",
    "Mars",
    "Jupiter",
    "Saturn",
    "Uranus",
    "Neptune",
    "Pluto",
)

PLANET_IDS = {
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


def birth_input(**overrides):
    base = dict(name="Nodes", year=2023, month=6, day=15, hour=14, minute=30,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)
    base.update(overrides)
    return base


def natal_subject(**overrides):
    return AstrologicalSubjectFactory.from_birth_data(**birth_input(**overrides))


class PublicPlanetaryNodesTests(unittest.TestCase):
    """Public nodes/apsides ingress over the shared native boundary."""

    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        select_real_backend(backend.ephe)

    def test_export_surface_and_signatures(self):
        self.assertIs(kerykeion.PlanetaryNodesFactory, PlanetaryNodesFactory)
        self.assertIn("PlanetaryNodesFactory", kerykeion.__all__)
        params = inspect.signature(PlanetaryNodesFactory.from_subject).parameters
        self.assertEqual(params["method"].default, "mean")
        self.assertIsNone(params["planets"].default)
        params = inspect.signature(PlanetaryNodesFactory.from_julian_day).parameters
        self.assertEqual(params["method"].default, "mean")
        self.assertIsNone(params["planets"].default)
        # Lazy schema homes resolve to the landed models.
        from kerykeion.schemas import PlanetaryNodeModel as LazySingle
        from kerykeion.schemas import PlanetaryNodesCollectionModel as LazyCollection

        self.assertIs(LazySingle, PlanetaryNodeModel)
        self.assertIs(LazyCollection, PlanetaryNodesCollectionModel)

    def test_from_subject_default_shape(self):
        subject = natal_subject()
        result = PlanetaryNodesFactory.from_subject(subject)
        self.assertIsInstance(result, PlanetaryNodesCollectionModel)
        self.assertEqual(result.method, "mean")
        self.assertEqual(result.julian_day, subject.julian_day)
        self.assertEqual(result.iso_datetime, subject.iso_formatted_utc_datetime)
        self.assertEqual([n.planet_name for n in result.nodes], list(EXPECTED_ORDER))
        for node in result.nodes:
            self.assertIsInstance(node, PlanetaryNodeModel)
            for point in (node.ascending_node, node.descending_node,
                          node.perihelion, node.aphelion,
                          node.periapsis, node.apoapsis):
                self.assertTrue(math.isfinite(point.abs_pos), node.planet_name)
                self.assertGreaterEqual(point.abs_pos, 0.0)
                self.assertLess(point.abs_pos, 360.0)
            # Generic names name the same two points as the legacy pair.
            self.assertEqual(node.periapsis.abs_pos, node.perihelion.abs_pos)
            self.assertEqual(node.apoapsis.abs_pos, node.aphelion.abs_pos)
            expected_kind = "geocentric" if node.planet_name == "Moon" else "heliocentric"  # noqa: E501
            self.assertEqual(node.apsis_kind, expected_kind)

    def test_per_call_agreement_bit_exact(self):
        subject = natal_subject()
        result = PlanetaryNodesFactory.from_subject(subject)
        by_name = {n.planet_name: n for n in result.nodes}
        for name, body_id in PLANET_IDS.items():
            served = backend.ephe.nod_aps_ut(subject.julian_day, body_id, 1, 258)
            node = by_name[name]
            self.assertAlmostEqual(node.ascending_node.abs_pos,
                                   served[0][0] % 360.0, places=9)
            self.assertAlmostEqual(node.descending_node.abs_pos,
                                   served[1][0] % 360.0, places=9)
            self.assertAlmostEqual(node.perihelion.abs_pos,
                                   served[2][0] % 360.0, places=9)
            self.assertAlmostEqual(node.aphelion.abs_pos,
                                   served[3][0] % 360.0, places=9)

    def test_osculating_method_serves(self):
        subject = natal_subject()
        result = PlanetaryNodesFactory.from_subject(subject, method="osculating")
        self.assertEqual(result.method, "osculating")
        served = backend.ephe.nod_aps_ut(subject.julian_day, PLANET_IDS["Mars"], 2, 258)
        mars = next(n for n in result.nodes if n.planet_name == "Mars")
        self.assertAlmostEqual(mars.ascending_node.abs_pos,
                               served[0][0] % 360.0, places=9)

    def test_subset_and_empty_contracts(self):
        subject = natal_subject()
        subset = PlanetaryNodesFactory.from_subject(subject, planets=["Mars", "Venus"])
        self.assertEqual([n.planet_name for n in subset.nodes], ["Venus", "Mars"])
        empty = PlanetaryNodesFactory.from_subject(subject, planets=[])
        self.assertEqual(empty.nodes, [])
        # JD entry agrees with the subject entry.
        via_jd = PlanetaryNodesFactory.from_julian_day(subject.julian_day)
        self.assertEqual(via_jd.julian_day, subject.julian_day)
        self.assertEqual(via_jd.iso_datetime, "")
        self.assertEqual([n.planet_name for n in via_jd.nodes], list(EXPECTED_ORDER))

    def test_method_and_planet_refusals(self):
        subject = natal_subject()
        with self.assertRaises(KerykeionException) as caught:
            PlanetaryNodesFactory.from_subject(subject, method="Mean")
        self.assertIn("Invalid nodes method 'Mean'", str(caught.exception))
        with self.assertRaises(KerykeionException) as caught:
            PlanetaryNodesFactory.from_subject(subject, planets=["Sun"])
        self.assertIn("no geocentric orbital nodes", str(caught.exception))
        with self.assertRaises(ValueError) as caught:
            PlanetaryNodesFactory.from_subject(subject, planets=["Pluot"])
        self.assertIn("Unknown planets: Pluot", str(caught.exception))
        with self.assertRaises(ValueError):
            PlanetaryNodesFactory.from_julian_day(float("nan"))

    def test_missing_julian_day_refuses(self):
        subject = natal_subject().model_copy(update={"julian_day": None})
        with self.assertRaises(KerykeionException) as caught:
            PlanetaryNodesFactory.from_subject(subject)
        self.assertIn("missing Julian Day", str(caught.exception))

    def test_zodiac_validation_texts(self):
        subject = natal_subject()
        def calculate(zodiac, mode=None):
            return PlanetaryNodesFactory.from_subject(subject.model_copy(update={
                'zodiac_type': zodiac, 'sidereal_mode': mode}), planets=['Mars'])
        with self.assertRaises(ValueError) as caught:
            calculate('Galactic')
        self.assertEqual(str(caught.exception),
                         "Unknown zodiac_type 'Galactic': "
                         "expected 'Tropical', 'Sidereal', or None.")
        self.assertIsNone(caught.exception.__cause__)
        self.assertEqual(calculate('Sidereal'), calculate('Sidereal', 'FAGAN_BRADLEY'))
        with self.assertRaises(ValueError) as caught:
            calculate('Sidereal', 'NOPE')
        self.assertEqual(str(caught.exception),
                         "Unknown sidereal_mode 'NOPE': the ephemeris backend "
                         "has no ayanamsa constant 'SIDM_NOPE'.")
        self.assertIsNone(caught.exception.__cause__)

    def test_sidereal_rotation_matches_ayanamsa(self):
        tropical = natal_subject()
        sidereal = natal_subject(zodiac_type="Sidereal", sidereal_mode="LAHIRI")
        trop_nodes = PlanetaryNodesFactory.from_subject(tropical)
        side_nodes = PlanetaryNodesFactory.from_subject(sidereal)
        jd = tropical.julian_day
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI") as iflag:  # noqa: E501
            ayanamsa = float(backend.ephe.get_ayanamsa_ex_ut(jd, iflag)[1])
        self.assertGreater(ayanamsa, 20.0)
        self.assertLess(ayanamsa, 30.0)
        trop_mars = next(n for n in trop_nodes.nodes if n.planet_name == "Mars")
        side_mars = next(n for n in side_nodes.nodes if n.planet_name == "Mars")
        expected = (trop_mars.ascending_node.abs_pos - ayanamsa) % 360.0
        self.assertAlmostEqual(side_mars.ascending_node.abs_pos, expected, places=6)

    def test_generic_apsis_derivation(self):
        template = PlanetaryNodesFactory.from_julian_day(
            natal_subject().julian_day, planets=["Mars"]).nodes[0]
        point = template.ascending_node.model_dump()
        node = PlanetaryNodeModel(
            planet_name="Mars",
            ascending_node=dict(point),
            descending_node=dict(point),
            perihelion=dict(point),
            aphelion=dict(point),
        )
        self.assertEqual(node.periapsis.abs_pos, node.perihelion.abs_pos)
        self.assertEqual(node.apoapsis.abs_pos, node.aphelion.abs_pos)
        self.assertEqual(node.apsis_kind, "heliocentric")
        moon = PlanetaryNodeModel(
            planet_name="Moon",
            ascending_node=dict(point),
            descending_node=dict(point),
            perihelion=dict(point),
            aphelion=dict(point),
        )
        self.assertEqual(moon.apsis_kind, "geocentric")

    def test_closed_handle_refuses(self):
        subject = natal_subject()
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            PlanetaryNodesFactory.from_subject(subject)
        backend.ephe.reopen()
        result = PlanetaryNodesFactory.from_subject(subject, planets=["Mars"])
        self.assertEqual(len(result.nodes), 1)

    @unittest.skipUnless(leb_available(), "explicit local LEB file is required")
    def test_explicit_leb_selection_serves(self):
        subject = natal_subject()
        backend.ephe.select_leb(LEB_FILE)
        result = PlanetaryNodesFactory.from_subject(subject, planets=["Mars"])
        self.assertEqual(len(result.nodes), 1)
        mars = result.nodes[0]
        served = backend.ephe.nod_aps_ut(subject.julian_day, PLANET_IDS["Mars"], 1, 258)
        self.assertAlmostEqual(mars.ascending_node.abs_pos,
                               served[0][0] % 360.0, places=6)

    def test_no_python_astronomy_import(self):
        natal_subject()
        PlanetaryNodesFactory.from_julian_day(natal_subject().julian_day,
                                              planets=["Mars"])
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))  # noqa: E501


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
