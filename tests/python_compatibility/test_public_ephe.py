"""Installed shared ephemeris handle, factory callbacks and owner lifecycle."""

import argparse
import importlib.abc
import os
from pathlib import Path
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
from kerykeion import AstrologicalSubjectFactory, _native  # noqa: E402
from kerykeion.astrological_subject import factory  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
import kerykeion.ephemeris_backend as package  # noqa: E402
from kerykeion.schemas.exceptions import KerykeionException  # noqa: E402
from kerykeion.schemas.models import AstrologicalSubjectModel  # noqa: E402

LEB_FILE = os.environ.get("KERYKEION_LEB_FILE", str(Path.home() / ".libephemeris/leb/base_core.leb2"))


def birth_input():
    """Finite ordinary offline case; scalar astronomical outputs stay ephemeral."""
    return dict(name="Contract", year=2023, month=6, day=15, hour=14, minute=30,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False,
                active_points=["Sun", "Moon"])


class PublicEpheTests(unittest.TestCase):
    """Shared native boundary preserves the pinned dispatch contract."""

    def setUp(self):
        self.engine = os.environ.get("KERYKEION_TEST_BACKEND", backend.BACKEND_NAME)
        self.select_backend()
        self.addCleanup(self.select_backend)

    def select_backend(self):
        if self.engine == "libephemeris":
            backend.ephe.select_leb(LEB_FILE)
        else:
            backend.ephe.select_analytical()

    def test_ephe_is_the_patch_shared_actual_handle(self):
        self.assertIs(backend.ephe, factory.ephe)
        self.assertIs(package.ephe, backend.ephe)
        self.assertIs(backend.EPHEMERIS_LOCK, package.EPHEMERIS_LOCK)
        self.assertEqual(backend.BACKEND_NAME, self.engine)
        self.assertEqual(package.BACKEND_NAME, backend.BACKEND_NAME)
        self.assertIs(package.EPHE_DATA_PATH, backend.EPHE_DATA_PATH)
        sentinel = object()
        with patch.object(backend.ephe, "_compatibility_sentinel", sentinel, create=True):
            self.assertIs(factory.ephe._compatibility_sentinel, sentinel)
            self.assertIs(package.ephe._compatibility_sentinel, sentinel)
        self.assertFalse(hasattr(backend.ephe, "_compatibility_sentinel"))
        for name in (
            "Error", "CalculationError", "ConfigurationError", "CoordinateError",
            "DataNotFoundError", "IllegalBodyError", "InputValidationError",
            "StarNotFoundError", "UnknownBodyError",
        ):
            with self.subTest(error=name):
                self.assertIs(getattr(backend.ephe, name), getattr(backend, name))
        for name in ("CALC_RISE", "CALC_SET", "CALC_MTRANSIT"):
            with self.subTest(selector=name):
                alias = getattr(backend.ephe, f"SE_{name}")
                self.assertIs(type(alias), int)
                self.assertEqual(alias, getattr(backend.ephe, name))

    def test_factory_executes_through_the_shared_boundary(self):
        original = backend.ephe.calc_ut
        with patch.object(backend.ephe, "calc_ut", wraps=original) as spied:
            subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        self.assertEqual([call.args[1] for call in spied.call_args_list], [0, 0, 0, 1, 1, -1])
        self.assertIsInstance(subject, AstrologicalSubjectModel)
        self.assertEqual(subject.iso_formatted_local_datetime, "2023-06-15T14:30:00+02:00")
        self.assertEqual(subject.julian_day, 2460111.0208333335)
        self.assertFalse(any(name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))

    def test_session_records_effective_configuration(self):
        self.assertIsNone(backend.ephe.current_config)
        with backend.ephemeris_session(
            zodiac_type="Sidereal",
            sidereal_mode="LAHIRI",
            perspective_type="Topocentric",
            topo=(12.5, 41.9, 100.0),
            ephe_path="/data/override",
        ) as session:
            self.assertIs(type(session), int)
            self.assertEqual(session, 258 | 32768 | 65536)
            config = backend.ephe.current_config
            self.assertEqual(config.zodiac_type, "Sidereal")
            self.assertEqual(config.sidereal_mode, "LAHIRI")
            self.assertEqual(config.perspective_type, "Topocentric")
            self.assertEqual(config.topo, (12.5, 41.9, 100.0))
            self.assertEqual(config.ephe_path, "/data/override")
        self.assertIsNone(backend.ephe.current_config)

        owner = backend.ephe
        identity = owner.data_identity()
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            self.assertIsNotNone(owner.current_config)
            self.assertIsNone(owner.reset_session())
            self.assertIsNone(owner.current_config)
        self.assertFalse(owner.is_closed)
        self.assertEqual(owner.data_identity(), identity)

    def test_session_rejects_unknown_configuration(self):
        with self.assertRaises(ValueError) as caught:
            with backend.ephemeris_session(zodiac_type="invalid"):
                pass
        self.assertIn("Unknown zodiac_type", str(caught.exception))
        with self.assertRaises(ValueError) as caught:
            with backend.ephemeris_session(perspective_type="invalid"):
                pass
        self.assertIn("Unknown perspective_type", str(caught.exception))
        with self.assertRaises(ValueError) as caught:
            with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="USER"):
                pass
        self.assertIn("custom_ayanamsa_t0", str(caught.exception))
        with self.assertRaises(ValueError) as caught:
            with backend.ephemeris_session(
                zodiac_type="Sidereal", sidereal_mode="USER",
                custom_ayanamsa_t0=float("inf"), custom_ayanamsa_ayan_t0=0.0,
            ):
                pass
        self.assertIn("finite", str(caught.exception))

    def test_session_rejects_invalid_topocentric_observer(self):
        with self.assertRaises(ValueError) as caught:
            with backend.ephemeris_session(perspective_type="Topocentric"):
                pass
        self.assertIn("topo=(lng, lat, alt)", str(caught.exception))
        for bad_topo in ((12.5, 41.9), (12.5, float("nan"), 0.0)):
            with self.assertRaises(ValueError) as caught:
                with backend.ephemeris_session(perspective_type="Topocentric", topo=bad_topo):
                    pass
            self.assertIn("three finite numbers", str(caught.exception))
        with self.assertRaises(ValueError) as caught:
            with backend.ephemeris_session(perspective_type="Topocentric", topo=(200.0, 41.9, 0.0)):
                pass
        self.assertIn("longitude", str(caught.exception))
        with self.assertRaises(ValueError) as caught:
            with backend.ephemeris_session(perspective_type="Topocentric", topo=(12.5, -91.0, 0.0)):
                pass
        self.assertIn("latitude", str(caught.exception))

    def test_session_rejects_nesting_including_factory_calls(self):
        with backend.ephemeris_session():
            with self.assertRaises(RuntimeError) as caught:
                with backend.ephemeris_session():
                    pass
            self.assertIn("Nested ephemeris_session", str(caught.exception))
            with self.assertRaises(RuntimeError):
                AstrologicalSubjectFactory.from_birth_data(**birth_input())
        # The outer block still exits cleanly and the factory works after it.
        self.assertIsNone(backend.ephe.current_config)
        AstrologicalSubjectFactory.from_birth_data(**birth_input())

    def test_missing_leb_selection_fails_without_changing_selection(self):
        previous = backend.ephe.selected_backend
        with self.assertRaises(_native.NativeCalculationError) as caught:
            backend.ephe.select_leb("/nonexistent/kerykeion/explicit-input.leb2")
        self.assertEqual(caught.exception.args[0], "io_error")
        self.assertEqual(backend.ephe.selected_backend, previous)
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        self.assertEqual(subject.julian_day, 2460111.0208333335)

    def test_explicit_leb_selection_drives_factory_and_survives_reset(self):
        backend.ephe.select_leb(LEB_FILE)
        self.assertEqual(backend.ephe.selected_backend, "leb")
        identity = backend.ephe.data_identity()
        self.assertEqual(identity["engine"], "libephemeris")
        self.assertEqual(identity["source"], "leb")
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        self.assertIsInstance(subject, AstrologicalSubjectModel)
        self.assertEqual(subject.iso_formatted_local_datetime, "2023-06-15T14:30:00+02:00")
        self.assertEqual(subject.julian_day, 2460111.0208333335)
        self.assertTrue(0 <= subject.sun.abs_pos < 360)
        with backend.ephemeris_session(zodiac_type="Tropical"):
            pass
        self.assertEqual(backend.ephe.selected_backend, "leb")

    def test_close_refuses_and_reopen_restores_preserved_selection(self):
        backend.ephe.select_leb(LEB_FILE)
        backend.ephe.close()
        self.assertTrue(backend.ephe.is_closed)
        with self.assertRaises(KerykeionException) as caught:
            AstrologicalSubjectFactory.from_birth_data(**birth_input())
        self.assertIn("closed", str(caught.exception))
        with self.assertRaisesRegex(backend.EpheSessionClosedError, "call ephe.reopen"):
            with backend.ephemeris_session():
                self.fail("a closed handle must refuse entry")
        self.assertTrue(backend.ephe.is_closed)
        self.assertIsNone(backend.ephe.current_config)
        self.assertIsNone(backend.reset_ephemeris_session())
        self.assertTrue(backend.ephe.is_closed)
        backend.ephe.reopen()
        self.assertFalse(backend.ephe.is_closed)
        self.assertEqual(backend.ephe.selected_backend, "leb")
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        self.assertEqual(subject.julian_day, 2460111.0208333335)

    def test_closed_analytical_reopens_to_the_default_selection(self):
        backend.ephe.close()
        with self.assertRaises(KerykeionException):
            AstrologicalSubjectFactory.from_birth_data(**birth_input())
        backend.ephe.reopen()
        identity = backend.ephe.data_identity()
        if self.engine == "libephemeris":
            self.assertEqual(identity["source"], "leb")
            self.assertEqual(identity["engine"], "libephemeris")
            self.assertEqual(backend.ephe.selected_backend, "leb")
            AstrologicalSubjectFactory.from_birth_data(**birth_input())
            return
        self.assertEqual(identity["source"], "other")
        self.assertEqual(identity["requested_source"], "analytical")
        AstrologicalSubjectFactory.from_birth_data(**birth_input())
        # Subject execution may use a scoped owner; only an observed read on
        # this handle attests its own last physical source.
        backend.ephe.calc_ut(2451545.0, 0, 260)
        self.assertEqual(backend.ephe.data_identity()["source"], "analytical")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
