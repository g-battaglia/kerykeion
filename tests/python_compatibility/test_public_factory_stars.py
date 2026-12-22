"""Installed catalog-aware fixed-star redirect checks (step 3b-8).

Exercises the pinned source rule that ``active_points`` star names known
to ``kerykeion.fixed_stars.catalog.FixedStarCatalog`` redirect to the
fixed-star channel with a warning, with the v5-era set as fallback when
the catalog is unavailable. Runs against the installed wheel; no Python
astronomy engine is imported.
"""

import importlib.abc
import struct
import sys
import unittest
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.fixed_stars.catalog import FixedStarCatalog  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from compatibility_paths import EPHE_DIR  # noqa: E402

LOGGER = "kerykeion.astrological_subject.factory"
CATALOG_ONLY_STAR = "Vindemiatrix"


def birth_input(**overrides):
    base = dict(name="Stars", year=2023, month=6, day=15, hour=12, minute=0,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)
    base.update(overrides)
    return base


class CatalogStarRedirectTests(unittest.TestCase):
    """Use the actual native catalog and retain legacy aliases."""

    def test_catalog_only_star_redirects_with_warning(self):
        backend.ephe.set_ephe_path(EPHE_DIR)
        self.assertTrue(FixedStarCatalog.is_known_name(CATALOG_ONLY_STAR))
        with self.assertLogs(LOGGER, level="WARNING") as logs:
            redirected = AstrologicalSubjectFactory.from_birth_data(
                **birth_input(active_points=["Sun", CATALOG_ONLY_STAR]),
            )
        direct = AstrologicalSubjectFactory.from_birth_data(
            **birth_input(active_points=["Sun"], active_fixed_stars=[CATALOG_ONLY_STAR]),
        )
        self.assertIn("redirecting them to active_fixed_stars", logs.records[0].getMessage())
        self.assertIn(CATALOG_ONLY_STAR, logs.records[0].getMessage())
        self.assertIsNotNone(redirected.sun)
        self.assertEqual([star.name for star in direct.fixed_stars], [CATALOG_ONLY_STAR])
        self.assertEqual(redirected.fixed_stars, direct.fixed_stars)
        self.assertNotIn(CATALOG_ONLY_STAR, redirected.active_points)

    def test_catalog_present_unknown_name_still_raises(self):
        self.assertTrue(FixedStarCatalog.is_known_name(CATALOG_ONLY_STAR))
        with self.assertLogs(LOGGER, level="WARNING") as logs:
            with self.assertRaisesRegex(KerykeionException, r"Unknown active_points \['Sunn'\]"):
                AstrologicalSubjectFactory.from_birth_data(
                    **birth_input(active_points=["Sun", CATALOG_ONLY_STAR, "Sunn"]),
                )
        self.assertEqual(len(logs.records), 1)
        self.assertIn(CATALOG_ONLY_STAR, logs.records[0].getMessage())

    def test_legacy_star_redirects_without_python_catalog_lookup(self):
        with patch.object(FixedStarCatalog, "is_known_name", side_effect=AssertionError("Python catalog lookup")) as lookup:
            with self.assertLogs(LOGGER, level="WARNING") as logs:
                subject = AstrologicalSubjectFactory.from_birth_data(
                    **birth_input(active_points=["Sun", "Regulus"]),
                )
        self.assertIn("redirecting them to active_fixed_stars", logs.records[0].getMessage())
        lookup.assert_not_called()
        self.assertIsNotNone(subject.sun)

    def test_unknown_name_still_raises_without_python_catalog_lookup(self):
        with patch.object(FixedStarCatalog, "is_known_name", side_effect=AssertionError("Python catalog lookup")) as lookup:
            with self.assertRaisesRegex(KerykeionException, "Unknown active_points"):
                AstrologicalSubjectFactory.from_birth_data(**birth_input(active_points=["Catalog_Only_Star"]))
        lookup.assert_not_called()

    def test_topocentric_star_callback_uses_cast_site_and_restores_raw_observer(self):
        ephe = backend.ephe
        backend.reset_ephemeris_session()
        ephe.set_ephe_path(EPHE_DIR)
        raw = ephe.fixstar_ut
        values = birth_input(perspective_type="Topocentric", active_points=["Sun"])
        day = AstrologicalSubjectFactory.from_birth_data(**values).julian_day
        flags = ephe.FLG_SWIEPH | ephe.FLG_SPEED | ephe.FLG_TOPOCTR
        masks = (flags, flags | ephe.FLG_EQUATORIAL)

        def words(result):
            positions, name, returned_flags = result
            return struct.pack(">6d", *positions), name, returned_flags

        self.addCleanup(backend.reset_ephemeris_session)
        ephe.set_topo(values["lng"], values["lat"], 0.0)
        expected = [words(raw("Sirius", day, mask)) for mask in masks]
        ephe.set_topo(-0.1276, 51.5072, 120.0)
        previous = [words(raw("Sirius", day, mask)) for mask in masks]
        self.assertNotEqual(expected[0][0], previous[0][0])

        for fail in (False, True):
            with self.subTest(fail=fail):
                observations = []

                def read(name, jd, mask):
                    result = raw(name, jd, mask)
                    observations.append(((name, jd, mask), words(result)))
                    if fail and mask & ephe.FLG_EQUATORIAL:
                        raise RuntimeError("topocentric equatorial failure")
                    return result

                with patch.object(ephe, "fixstar_ut", side_effect=read):
                    subject = AstrologicalSubjectFactory.from_birth_data(
                        **values, active_fixed_stars=["Sirius"],
                    )
                self.assertEqual(observations, list(zip(
                    [("Sirius", day, mask) for mask in masks], expected, strict=True,
                )))
                self.assertEqual([point.name for point in subject.fixed_stars],
                                 [] if fail else ["Sirius"])
                self.assertEqual([words(raw("Sirius", day, mask)) for mask in masks], previous)


if __name__ == "__main__":
    unittest.main()
