"""Installed ephemeris-path data-discovery checks, not full Python 1:1 acceptance.

Exercises the ``KERYKEION_EPHE_PATH`` / ``EPHE_DATA_PATH`` / ``set_ephe_path``
surface of the shared native boundary through the installed wheel: import-time
resolution (explicit env wins verbatim, else the default Swiss download
directory is auto-detected when it holds ``.se1`` files, else empty),
backward-compatible re-export of ``DEFAULT_SWEPH_DOWNLOAD_DIR``, the retained
override and the effective per-session path. Swiss applies the real native
search path; selected immutable LEB images remain fixed. Missing directories
are admitted by the setter, with missing-data errors belonging to reads.
"""

import argparse
import importlib.abc
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
import kerykeion.ephemeris_backend as package  # noqa: E402
from kerykeion.settings.config_constants import (  # noqa: E402
    DEFAULT_SWEPH_DOWNLOAD_DIR as SETTINGS_DOWNLOAD_DIR,
)

LEB_FILE = os.environ.get("KERYKEION_LEB_FILE", str(Path.home() / ".libephemeris/leb/base_core.leb2"))


def birth_input():
    """Finite ordinary offline case; scalar astronomical outputs stay ephemeral."""
    return dict(name="PathProbe", year=2023, month=6, day=15, hour=14, minute=30,
                lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False,
                active_points=["Sun", "Moon"])


class PublicEphePathTests(unittest.TestCase):
    """Data-path discovery preserves the pinned session/path contract."""

    def test_package_reexports_data_path_surface(self):
        self.assertIs(package.DEFAULT_SWEPH_DOWNLOAD_DIR, SETTINGS_DOWNLOAD_DIR)
        self.assertIs(backend.DEFAULT_SWEPH_DOWNLOAD_DIR, SETTINGS_DOWNLOAD_DIR)
        # The pinned module keeps its original six wildcard exports; the
        # package adds the legacy named-path reexports. Both attributes exist.
        self.assertNotIn("DEFAULT_SWEPH_DOWNLOAD_DIR", backend.__all__)
        self.assertIn("DEFAULT_SWEPH_DOWNLOAD_DIR", package.__all__)
        self.assertIs(package.EPHE_DATA_PATH, backend.EPHE_DATA_PATH)

    def import_path(self, value, *, home=None):
        env = dict(os.environ, KERYKEION_EPHE_PATH=value)
        if home is not None:
            env["HOME"] = str(home)
        completed = subprocess.run(
            [sys.executable, "-I", "-B", "-c",
             "from kerykeion.ephemeris_backend import backend; "
             "print(backend.EPHE_DATA_PATH, flush=True)"],
            env=env, capture_output=True, text=True, timeout=120,
        )
        self.assertEqual(completed.returncode, 0, msg=completed.stderr[-2000:])
        return completed.stdout.rstrip("\n")

    def test_resolver_prefers_stripped_env_value_verbatim(self):
        self.assertEqual(self.import_path("  /data/custom  "), "/data/custom")
        self.assertEqual(self.import_path("/nonexistent/kerykeion/ephe"),
                         "/nonexistent/kerykeion/ephe")

    def test_resolver_falls_back_to_download_dir_then_empty(self):
        if backend.BACKEND_NAME != "swisseph":
            self.assertEqual(self.import_path("   "), "")
            return
        with tempfile.TemporaryDirectory() as directory:
            home = Path(directory)
            expected = home / ".kerykeion" / "sweph"
            expected.mkdir(parents=True)
            self.assertEqual(self.import_path("   ", home=home), "")
            (expected / "test.se1").touch()
            self.assertEqual(self.import_path("", home=home), str(expected))

    def test_dir_probe_matches_se1_case_insensitively(self):
        with tempfile.TemporaryDirectory() as directory:
            home = Path(directory)
            expected = home / ".kerykeion" / "sweph"
            self.assertEqual(self.import_path("", home=home), "")
            expected.mkdir(parents=True)
            (expected / "notes.txt").touch()
            self.assertEqual(self.import_path("", home=home), "")
            (expected / "wider.SE1").touch()
            selected = str(expected) if backend.BACKEND_NAME == "swisseph" else ""
            self.assertEqual(self.import_path("", home=home), selected)

    def test_set_ephe_path_records_override_without_rebinding(self):
        self.assertIsNone(backend.ephe.set_ephe_path("/data/override"))
        self.assertEqual(backend.ephe.ephe_path, "/data/override")
        if backend.BACKEND_NAME == 'swisseph':
            with self.assertRaisesRegex(TypeError, 'must be str or None, not PosixPath'):
                backend.ephe.set_ephe_path(Path('/data/shaped'))
        backend.ephe.select_leb(LEB_FILE)
        # The path protocol admits an ordinary pathlib input.
        path = Path('/data') / 'shaped'
        self.assertIsNone(backend.ephe.set_ephe_path(path))
        self.assertEqual(backend.ephe.ephe_path, str(path))
        backend.ephe.set_ephe_path('/data/shaped')
        # A missing directory is admitted; selected LEB images remain owned.
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        self.assertEqual(subject.julian_day, 2460111.0208333335)

    def test_session_records_effective_path_by_default(self):
        backend.ephe.set_ephe_path(None)
        with backend.ephemeris_session() as session:
            self.assertIs(type(session), int)
            self.assertEqual(session, 258)
            self.assertEqual(
                backend.ephe.current_config.ephe_path, backend.EPHE_DATA_PATH
            )
        self.assertIsNone(backend.ephe.current_config)

    def test_session_explicit_path_wins_and_does_not_leak(self):
        backend.ephe.set_ephe_path("/data/persistent")
        with backend.ephemeris_session(ephe_path="/data/override"):
            self.assertEqual(
                backend.ephe.current_config.ephe_path, "/data/override"
            )
        self.assertEqual(backend.ephe.ephe_path, "/data/persistent")
        failure = RuntimeError("session body failed")
        with self.assertRaises(RuntimeError) as caught:
            with backend.ephemeris_session(ephe_path="/data/override"):
                self.assertEqual(backend.ephe.ephe_path, "/data/override")
                raise failure
        self.assertIs(caught.exception, failure)
        self.assertIsNone(backend.ephe.current_config)
        self.assertEqual(backend.ephe.ephe_path, "/data/persistent")
        with backend.ephemeris_session():
            self.assertEqual(
                backend.ephe.current_config.ephe_path, "/data/persistent"
            )

    def test_override_survives_reset_and_factory_execution(self):
        backend.ephe.set_ephe_path("/data/kept")
        backend.reset_ephemeris_session()
        self.assertEqual(backend.ephe.ephe_path, "/data/kept")
        AstrologicalSubjectFactory.from_birth_data(**birth_input())
        self.assertEqual(backend.ephe.ephe_path, "/data/kept")
        with backend.ephemeris_session():
            self.assertEqual(
                backend.ephe.current_config.ephe_path, "/data/kept"
            )
        self.assertEqual(backend.ephe.ephe_path, "/data/kept")

    def test_env_override_reaches_the_installed_import(self):
        self.assertEqual(self.import_path("/data/env-probe"), "/data/env-probe")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=Path(LEB_FILE))
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file)
    unittest.main(argv=[sys.argv[0], *rest])
