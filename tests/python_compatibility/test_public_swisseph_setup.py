"""Installed Swiss-setup ingress checks (CLI/remaining families tail).

Proves the previously missing ``kerykeion.swisseph_setup`` package ships in
the installed wheel with Source declarations and native download delegates: import surface, download-dir
constant identity, offline ``download_swisseph_data`` classification against
pre-populated targets, ``--help``/license-refusal paths and the
``python -m`` wiring. Inputs require no download and no Python astronomy engine
is imported. Live downloading stays an
explicit online operation and is not exercised here.
"""

import ast
import hashlib
import importlib.abc
import io
import runpy
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

from documentation_additions_support import expected_product_wording
from compatibility_paths import SOURCE_REPOSITORY
import kerykeion.swisseph_setup as setup_pkg  # noqa: E402
from kerykeion.swisseph_setup import download as download_mod  # noqa: E402


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())

MAIN_FILES = ["seas_18.se1", "semo_18.se1", "sepl_18.se1", "sefstars.txt"]
ASTEROID_FILES = [
    ("ast136", "s136108s.se1"),
    ("ast136", "s136199s.se1"),
    ("ast136", "s136472s.se1"),
    ("ast28", "se28978s.se1"),
    ("ast50", "se50000s.se1"),
    ("ast90", "se90377s.se1"),
    ("ast90", "se90482s.se1"),
]


def _populate(target: Path, *, with_asteroids: bool) -> None:
    for name in MAIN_FILES:
        (target / name).write_bytes(b"x" * 64)
    if with_asteroids:
        for subdir, name in ASTEROID_FILES:
            dest_dir = target / subdir
            dest_dir.mkdir(parents=True, exist_ok=True)
            (dest_dir / name).write_bytes(b"x" * 64)


def _no_network(test_case):
    return mock.patch(
        "urllib.request.urlopen",
        side_effect=AssertionError("live download is not permitted in offline tests"),
    )


class PublicSwissephSetupTests(unittest.TestCase):
    """Swiss data-downloader surface as installed wheel data plus code."""

    def test_package_surface_exact(self):
        self.assertEqual(
            setup_pkg.__all__,
            ["download_swisseph_data", "main", "DEFAULT_SWEPH_DOWNLOAD_DIR"],
        )
        self.assertIs(setup_pkg.download_swisseph_data, download_mod.download_swisseph_data)
        self.assertIs(setup_pkg.main, download_mod.main)

    def test_download_dir_constant_identity(self):
        from kerykeion.ephemeris_backend import DEFAULT_SWEPH_DOWNLOAD_DIR as backend_dir
        from kerykeion.settings.config_constants import (
            DEFAULT_SWEPH_DOWNLOAD_DIR as config_dir,
        )

        self.assertEqual(setup_pkg.DEFAULT_SWEPH_DOWNLOAD_DIR, config_dir)
        self.assertEqual(backend_dir, config_dir)
        self.assertTrue(str(config_dir).endswith(str(Path(".kerykeion") / "sweph")))

    def test_download_module_bytes_match_pin(self):
        source = subprocess.check_output([
            "git", "-C", SOURCE_REPOSITORY, "show",
            "f7608a1dee404afc16a440e4bf565eeeec46bcbd:kerykeion/swisseph_setup/download.py",
        ])
        self.assertEqual(hashlib.sha256(source).hexdigest(),
                         "58ea33ea418c61a72c371f484d50242d8c79db93d78b2ac645228400bf8c5cc4")
        original, current = ast.parse(source), ast.parse(Path(download_mod.__file__).read_text())
        def definitions(tree):
            return {node.name: node for node in tree.body if isinstance(node, ast.FunctionDef)}
        old, new = definitions(original), definitions(current)
        public = {name for name in old if not name.startswith('_')}
        self.assertEqual(public, set(new))
        routes = {
            "download_swisseph_data": "return _native.data_setup_download(target=target, skip_asteroids=skip_asteroids, output=sys.stdout)",
            "main": "return _native.data_setup_main(argv=sys.argv, default_target=DEFAULT_SWEPH_DOWNLOAD_DIR, input=sys.stdin, output=sys.stdout)",
        }
        for name in public:
            self.assertEqual(ast.dump(old[name].args), ast.dump(new[name].args), name)
            self.assertEqual(ast.dump(old[name].returns), ast.dump(new[name].returns), name)
            original = ast.get_docstring(old[name], clean=False)
            expected = expected_product_wording(f"swisseph_setup/download.py:{name}", original)
            self.assertEqual(expected, ast.get_docstring(new[name], clean=False), name)
            self.assertEqual([ast.dump(node) for node in new[name].body[1:]],
                             [ast.dump(node) for node in ast.parse(routes[name]).body], name)
        # The license/manifest private copies are retired; public default data
        # remains supplied by its canonical settings module.
        self.assertEqual(download_mod.logger.name, "kerykeion.swisseph_setup.download")

    def test_prepopulated_target_reports_existing_without_network(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp)
            _populate(target, with_asteroids=True)
            with _no_network(self):
                buf = io.StringIO()
                with redirect_stdout(buf):
                    result = download_mod.download_swisseph_data(target)
            self.assertEqual(result["main"], [])
            self.assertEqual(result["asteroids"], [])
            self.assertEqual(result["failed"], [])
            self.assertEqual(len(result["existing"]), len(MAIN_FILES) + len(ASTEROID_FILES))

    def test_skip_asteroids_reports_main_existing_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp)
            _populate(target, with_asteroids=False)
            with _no_network(self):
                buf = io.StringIO()
                with redirect_stdout(buf):
                    result = download_mod.download_swisseph_data(
                        target, skip_asteroids=True
                    )
            self.assertEqual(result["main"], [])
            self.assertEqual(result["asteroids"], [])
            self.assertEqual(result["failed"], [])
            self.assertEqual(len(result["existing"]), len(MAIN_FILES))
            self.assertIn("skipped (--skip-asteroids)", buf.getvalue())

    def test_main_help_exits_zero_without_prompt_or_network(self):
        with _no_network(self):
            with mock.patch.object(sys, "argv", ["swisseph_setup", "--help"]):
                buf = io.StringIO()
                with redirect_stdout(buf):
                    with self.assertRaises(SystemExit) as ctx:
                        download_mod.main()
        self.assertEqual(ctx.exception.code, 0)
        self.assertIn("swisseph", buf.getvalue().lower())

    def test_main_license_refusal_aborts_before_any_download(self):
        with tempfile.TemporaryDirectory() as tmp:
            argv = ["swisseph_setup", "--target", tmp]
            with _no_network(self):
                with mock.patch.object(sys, "argv", argv):
                    with mock.patch.object(sys, "stdin", io.StringIO("n\n")):
                        buf = io.StringIO()
                        with redirect_stdout(buf):
                            with self.assertRaises(SystemExit) as ctx:
                                download_mod.main()
        self.assertEqual(ctx.exception.code, 0)
        out = buf.getvalue()
        self.assertIn("Swiss Ephemeris", out)
        self.assertIn("Download cancelled.", out)

    def test_dunder_main_wiring_serves_help(self):
        with _no_network(self):
            with mock.patch.object(
                sys, "argv", ["kerykeion.swisseph_setup", "--help"]
            ):
                buf = io.StringIO()
                with redirect_stdout(buf):
                    with self.assertRaises(SystemExit) as ctx:
                        runpy.run_module(
                            "kerykeion.swisseph_setup", run_name="__main__"
                        )
        self.assertEqual(ctx.exception.code, 0)


if __name__ == "__main__":
    unittest.main()
