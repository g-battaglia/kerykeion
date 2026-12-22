"""Installed public fixed-star checks over the documented ``backend.ephe`` seam.

Catalog metadata is always the public native catalog, never an injected module.
Synthetic readers exercise application rules without Python astronomy; native
reads exercise provenance and sidereal frames using the selected engine and its
actual resources. Duplicate catalog rows, absent catalog magnitudes and empty
catalog inputs remain typed Core tests: discovery exposes no catalog argument.
"""

import argparse
import ast
import contextlib
import importlib.abc
import inspect
import math
import os
import subprocess
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

from tests.python_compatibility.compatibility_paths import LEB_FILE as DEFAULT_LEB_FILE
from tests.python_compatibility.test_public_factory_import_aliases import source_tree


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
import kerykeion  # noqa: E402
import kerykeion.fixed_stars  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.fixed_stars import FixedStarDiscoveryFactory  # noqa: E402
from kerykeion.fixed_stars.catalog import FixedStarCatalog  # noqa: E402
from kerykeion.fixed_stars.factory import (  # noqa: E402
    FixedStarDiscoveryFactory as DirectFactory,
)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import KerykeionPointModel  # noqa: E402

# The installed runner sets KERYKEION_LEB_FILE rather than invoking __main__.
LEB_FILE = str(DEFAULT_LEB_FILE)
LOGGER = "kerykeion.fixed_stars.factory"


def birth_input(**overrides):
    base = dict(name="Stars", year=2023, month=6, day=15, hour=14, minute=30,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False)
    base.update(overrides)
    return base


def make_subject(**overrides):
    from kerykeion import AstrologicalSubjectFactory

    return AstrologicalSubjectFactory.from_birth_data(**birth_input(**overrides))


def nearest_conjunction(star_deg, subject):
    """Mirror the wrap-aware nearest-point search only for result assertions."""
    best = None
    for point_name in subject.active_points:
        point = subject.get(str(point_name).lower())
        if point is None or not hasattr(point, "abs_pos"):
            continue
        diff = abs(star_deg - point.abs_pos) % 360.0
        diff = min(diff, 360.0 - diff)
        if best is None or diff < best[1]:
            best = (str(point_name), diff)
    return best


def catalog_warning(unresolved, scanned):
    """The public Swiss diagnostic, including the selected public data path."""
    path = backend.EPHE_DATA_PATH or "<unset>"
    share = unresolved / scanned * 100.0
    return (
        f"FixedStarDiscoveryFactory could not resolve {unresolved} of {scanned} catalog stars "
        f"({share:.0f}%) on the swisseph backend; the returned list is incomplete. "
        "Most catalog names are Bayer abbreviations that swisseph does not address, "
        "and the catalog file 'sefstars.txt' is not bundled with kerykeion due to licensing. "
        "Download it from https://github.com/aloistr/swisseph/tree/master/ephe and place it "
        f"in KERYKEION_EPHE_PATH ({path}). Alternatively use "
        "KERYKEION_BACKEND=libephemeris (ships its own catalog)."
    )


class PublicFixedStarsTests(unittest.TestCase):
    """Public discovery preserves validation, ordering and selected-engine rules."""

    def setUp(self):
        if backend.BACKEND_NAME == "swisseph":
            backend.ephe.select_analytical()

    def tearDown(self):
        if backend.BACKEND_NAME == "swisseph":
            backend.ephe.select_analytical()

    def select_star_data(self):
        """Use explicit LEB data only for the primary engine; never fall back."""
        if backend.BACKEND_NAME == "libephemeris":
            self.assertTrue(Path(LEB_FILE).is_file(), f"required LEB file is missing: {LEB_FILE}")
            backend.ephe.select_leb(LEB_FILE)

    def warning_child(self):
        """Obtain genuine first-call state without accessing a private reset."""
        method = self._testMethodName
        marker = "KERYKEION_TEST_FIXED_STAR_WARNING_CHILD"
        if os.environ.get(marker) == method:
            return False
        environment = dict(os.environ, **{marker: method})
        result = subprocess.run(
            [sys.executable, "-m", "tests.python_compatibility.test_public_fixed_stars",
             "--leb-file", LEB_FILE, f"{type(self).__name__}.{method}"],
            cwd=Path(__file__).resolve().parents[2], env=environment,
            capture_output=True, text=True, timeout=120,
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return True

    def test_export_surface(self):
        self.assertIs(FixedStarDiscoveryFactory, DirectFactory)
        self.assertIs(kerykeion.FixedStarDiscoveryFactory, FixedStarDiscoveryFactory)
        self.assertIn("FixedStarDiscoveryFactory", kerykeion.__all__)
        original = next(
            ast.literal_eval(node.value)
            for node in source_tree("kerykeion/fixed_stars/__init__.py").body
            if isinstance(node, ast.Assign)
            and any(isinstance(target, ast.Name) and target.id == "__all__"
                    for target in node.targets)
        )
        self.assertEqual(list(kerykeion.fixed_stars.__all__), original)
        from kerykeion.fixed_stars.catalog import FixedStarMetadataModel, star_slug
        self.assertIs(kerykeion.fixed_stars.FixedStarCatalog, FixedStarCatalog)
        self.assertIs(kerykeion.fixed_stars.FixedStarMetadataModel, FixedStarMetadataModel)
        self.assertTrue(callable(star_slug))
        parameters = inspect.signature(FixedStarDiscoveryFactory.find_prominent_stars).parameters
        self.assertEqual(list(parameters), ["subject", "orb"])
        self.assertIs(parameters["subject"].default, inspect.Parameter.empty)
        self.assertEqual(parameters["orb"].default, 1.0)
        self.assertTrue(all(value.kind is inspect.Parameter.POSITIONAL_OR_KEYWORD
                            for value in parameters.values()))

    def test_orb_validation(self):
        subject = make_subject()
        # Orb admission precedes missing-date validation and the empty fast path.
        invalid_subject = subject.model_copy(update={"julian_day": None, "active_points": []})
        with patch.object(backend.ephe, "fixstar_ut", side_effect=AssertionError("unexpected star read")) as raw:
            for value in (subject, invalid_subject):
                for bad in (float("nan"), float("inf"), -1.0):
                    with self.subTest(orb=bad, empty=value is invalid_subject):
                        with self.assertRaises(KerykeionException) as caught:
                            FixedStarDiscoveryFactory.find_prominent_stars(value, orb=bad)
                        prefix = "orb must be a finite number >= 0, got "
                        if math.isnan(bad):
                            # The typed compatibility contract requires a clear error for pathological NaN,
                            # not Python's spelling of a non-finite scalar.
                            self.assertTrue(str(caught.exception).startswith(prefix))
                            self.assertTrue(str(caught.exception)[len(prefix):])
                        else:
                            self.assertEqual(str(caught.exception), prefix + format(bad, "g"))
            raw.assert_not_called()
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_missing_julian_day(self):
        subject = make_subject()
        messages = (
            (None, "Subject is missing Julian Day — cannot search fixed stars "
             "(composite subjects are not supported here)."),
            (float("nan"), "Subject Julian Day must be a finite number, got nan."),
        )
        with patch.object(backend.ephe, "fixstar_ut", side_effect=AssertionError("unexpected star read")) as raw:
            for day, message in messages:
                for active in (subject.active_points, []):
                    with self.subTest(day=day, empty=not active):
                        with self.assertRaises(KerykeionException) as caught:
                            FixedStarDiscoveryFactory.find_prominent_stars(
                                subject.model_copy(update={"julian_day": day, "active_points": active})
                            )
                        if day is not None and math.isnan(day):
                            prefix = "Subject Julian Day must be a finite number, got "
                            self.assertTrue(str(caught.exception).startswith(prefix))
                            self.assertTrue(str(caught.exception)[len(prefix):])
                        else:
                            self.assertEqual(str(caught.exception), message)
            raw.assert_not_called()

    def test_empty_active_points_returns_empty_without_backend(self):
        subject = make_subject()
        empty = subject.model_copy(update={"active_points": []})
        with patch.object(backend.ephe, "fixstar_ut", side_effect=AssertionError("unexpected star read")) as raw:
            self.assertEqual(FixedStarDiscoveryFactory.find_prominent_stars(empty, orb=0.0), [])
            raw.assert_not_called()

    def test_leb_discovery_fields(self):
        # The historical method name is retained; the selected native engine is
        # the numerical authority. Swiss does not claim LEB trace provenance.
        subject = make_subject()
        self.select_star_data()
        quiet = (self.assertNoLogs(LOGGER, level="WARNING")
                 if backend.BACKEND_NAME == "libephemeris" else contextlib.nullcontext())
        with quiet:
            found = FixedStarDiscoveryFactory.find_prominent_stars(subject, orb=180.0)
        self.assertTrue(found)
        metadata = {}
        for entry in FixedStarCatalog.list_all():
            metadata.setdefault(entry.name, entry)
        ordered = sorted(metadata, key=lambda name: metadata[name].magnitude
                         if metadata[name].magnitude is not None else 99.0)
        names = [point.name for point in found]
        surviving_names = set(names)
        self.assertEqual(names, [name for name in ordered if name in surviving_names])
        self.assertIn("Sirius", names)
        self.assertIn("Regulus", names)
        for point in found:
            self.assertIsInstance(point, KerykeionPointModel)
            self.assertEqual(point.magnitude, metadata[point.name].magnitude)
        sirius = next(point for point in found if point.name == "Sirius")
        self.assertEqual(sirius.aspect, "conjunction")
        self.assertIs(sirius.retrograde, False)
        if backend.BACKEND_NAME == "libephemeris":
            self.assertEqual(sirius.source, "LEB")
            self.assertEqual(sirius.precision_class, "ephemeris")
        flags = backend.ephe.FLG_SWIEPH | backend.ephe.FLG_SPEED
        native = backend.ephe.fixstar_ut("Sirius", subject.julian_day, flags)[0]
        self.assertAlmostEqual(sirius.longitude, native[0], places=9)
        expected_name, expected_orb = nearest_conjunction(sirius.longitude, subject)
        self.assertEqual(sirius.near_point, expected_name)
        self.assertAlmostEqual(sirius.orb, expected_orb, places=3)
        self.assertAlmostEqual(sirius.longitude, sirius.abs_pos, places=9)
        self.assertAlmostEqual(sirius.degree, sirius.position, places=9)
        self.assertTrue(math.isfinite(sirius.latitude))
        self.assertTrue(math.isfinite(sirius.speed))
        self.assertIsNotNone(sirius.house)
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_orb_window_filters(self):
        subject = make_subject().model_copy(update={"active_points": ["Sun"]})
        longitude = subject.sun.abs_pos

        def read(name, day, flags):
            offset = {"Sirius": 1.5, "Regulus": 2.5}.get(name, 180.0)
            position = 0.0 if flags & backend.ephe.FLG_EQUATORIAL else (longitude + offset) % 360.0
            return (position, 0.0, 1.0, 0.0, 0.0, 0.0), name, flags

        with patch.object(backend.ephe, "fixstar_ut", side_effect=read) as raw:
            narrow = FixedStarDiscoveryFactory.find_prominent_stars(subject, orb=2.0)
            self.assertEqual([point.name for point in narrow], ["Sirius"])
            self.assertEqual(FixedStarDiscoveryFactory.find_prominent_stars(subject), [])
            self.assertTrue(raw.called)

    def test_catalog_magnitudes_and_stable_order(self):
        # Equal synthetic positions must not collapse distinct real names.
        # Invented duplicate rows/None magnitudes are Core catalog inputs only.
        subject = make_subject().model_copy(update={"active_points": ["Sun"]})
        entries_by_name = {}
        for entry in FixedStarCatalog.list_all():
            entries_by_name.setdefault(entry.name, entry)
        entries = list(entries_by_name.values())
        self.assertGreater(len(entries), 1)

        def read(name, day, flags):
            position = 0.0 if flags & backend.ephe.FLG_EQUATORIAL else subject.sun.abs_pos
            return (position, 0.0, 1.0, 0.0, 0.0, 0.0), name, flags

        expected = sorted(entries, key=lambda entry: entry.magnitude if entry.magnitude is not None else 99.0)
        with patch.object(backend.ephe, "fixstar_ut", side_effect=read):
            first = FixedStarDiscoveryFactory.find_prominent_stars(subject, orb=0.0)
            second = FixedStarDiscoveryFactory.find_prominent_stars(subject, orb=0.0)
        self.assertEqual([point.name for point in first], [entry.name for entry in expected])
        self.assertEqual([point.magnitude for point in first], [entry.magnitude for entry in expected])
        self.assertEqual(first, second)

    def test_leb_partial_unresolved_has_no_swiss_warning(self):
        # Check both selected-engine policies in fresh state, not a private reset.
        if self.warning_child():
            return
        subject = make_subject().model_copy(update={"active_points": ["Sun"]})
        names = list(dict.fromkeys(entry.name for entry in FixedStarCatalog.list_all()))
        self.assertGreater(len(names), 1)
        missing = names[0]

        def read(name, day, flags):
            if name == missing:
                raise RuntimeError("synthetic catalog entry unavailable")
            position = 0.0 if flags & backend.ephe.FLG_EQUATORIAL else subject.sun.abs_pos
            return (position, 0.0, 1.0, 0.0, 0.0, 0.0), name, flags

        with patch.object(backend.ephe, "fixstar_ut", side_effect=read):
            if backend.BACKEND_NAME == "swisseph":
                with self.assertLogs(LOGGER, level="WARNING") as logged:
                    found = FixedStarDiscoveryFactory.find_prominent_stars(subject, orb=0.0)
                self.assertEqual([record.getMessage() for record in logged.records],
                                 [catalog_warning(1, len(names))])
            else:
                with self.assertNoLogs(LOGGER, level="WARNING"):
                    found = FixedStarDiscoveryFactory.find_prominent_stars(subject, orb=0.0)
            self.assertEqual(set(point.name for point in found), set(names) - {missing})
            with self.assertNoLogs(LOGGER, level="WARNING"):
                repeated = FixedStarDiscoveryFactory.find_prominent_stars(subject, orb=0.0)
            self.assertEqual(found, repeated)

    def test_analytical_without_catalog_warns_and_returns_empty(self):
        subject = make_subject()
        scanned = len({entry.name for entry in FixedStarCatalog.list_all()})
        self.assertGreater(scanned, 0)
        # Deliberately unresolved public reads model missing resources without
        # changing data paths, catalog metadata, backend labels or private flags.
        with patch.object(backend.ephe, "fixstar_ut", side_effect=RuntimeError("no catalog")) as raw:
            for attempt in range(2):
                with self.subTest(attempt=attempt):
                    if backend.BACKEND_NAME == "swisseph":
                        with self.assertLogs(LOGGER, level="WARNING") as logged:
                            found = FixedStarDiscoveryFactory.find_prominent_stars(subject, orb=20.0)
                        self.assertEqual([record.getMessage() for record in logged.records],
                                         [catalog_warning(scanned, scanned)])
                    else:
                        with self.assertNoLogs(LOGGER, level="WARNING"):
                            found = FixedStarDiscoveryFactory.find_prominent_stars(subject, orb=20.0)
                    self.assertEqual(found, [])
            self.assertEqual(raw.call_count, 2 * scanned)

    def test_sidereal_frame_consistency(self):
        subject = make_subject()
        sidereal = subject.model_copy(update={"zodiac_type": "Sidereal", "sidereal_mode": "LAHIRI"})
        self.select_star_data()
        found = FixedStarDiscoveryFactory.find_prominent_stars(sidereal, orb=180.0)
        sirius = next((point for point in found if point.name == "Sirius"), None)
        self.assertIsNotNone(sirius, "the selected native catalog must resolve Sirius")
        flags = backend.ephe.FLG_SWIEPH | backend.ephe.FLG_SPEED
        tropical = backend.ephe.fixstar_ut("Sirius", sidereal.julian_day, flags)[0]
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            inherited = backend.ephe.fixstar_ut("Sirius", sidereal.julian_day,
                                               flags | backend.ephe.FLG_SIDEREAL)[0]
            equatorial = backend.ephe.fixstar_ut("Sirius", sidereal.julian_day,
                                                flags | backend.ephe.FLG_EQUATORIAL)[0]
        self.assertAlmostEqual(sirius.longitude, inherited[0], places=9)
        self.assertAlmostEqual(sirius.declination, equatorial[1], places=9)
        self.assertNotAlmostEqual(sirius.longitude, tropical[0], places=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
