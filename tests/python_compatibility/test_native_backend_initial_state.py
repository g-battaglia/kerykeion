"""Verify public backend selection and initial state in clean installed processes."""

import inspect
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from failures import qualified_exception_class


WORKER = r"""
import hashlib
import json
import os
from pathlib import Path
import sys

""" + inspect.getsource(qualified_exception_class) + """

try:
    import kerykeion
    from kerykeion import _native
    from kerykeion.ephemeris_backend import backend
except (ValueError, RuntimeError) as error:
    print(json.dumps({'error': qualified_exception_class(type(error))}))
else:
    expected = sys.argv[1]
    if expected:
        native = Path(_native.__file__).resolve(strict=True)
        package = Path(kerykeion.__file__).resolve(strict=True)
        assert native.is_relative_to(Path(sys.prefix).resolve()) and native.parent == package.parent
        assert hashlib.sha256(native.read_bytes()).hexdigest() == expected
    with backend.EPHEMERIS_LOCK, backend.EPHEMERIS_LOCK:
        outcome = {
            'backend': backend.BACKEND_NAME,
            'path': backend.EPHE_DATA_PATH,
            'selection': backend.ephe.selected_backend,
            'current_config': backend.ephe.current_config,
            'modes': backend.VALID_LEB_MODES,
        }
        if sys.argv[2] == "missing-file":
            def error_of(call):
                try:
                    call()
                except _native.NativeCalculationError as error:
                    return qualified_exception_class(type(error))
                raise AssertionError("the missing image unexpectedly opened")

            ephe = backend.ephe
            outcome["initially_closed"] = ephe.is_closed
            outcome["read_errors"] = [
                error_of(lambda: ephe.calc_ut(2451545.0, 0)) for _ in range(2)
            ]
            outcome["explicit_error"] = error_of(
                lambda: ephe.select_leb(os.environ["KERYKEION_LEB_FILE"])
            )
            outcome["after_failure"] = [ephe.selected_backend, ephe.current_config, ephe.is_closed]
        print(json.dumps(outcome))
"""


class BackendInitialNamespace(unittest.TestCase):
    def observe(self, request=None, mode="invalid-mode", path="", *, missing_file=False):
        environment = {
            key: value for key, value in os.environ.items()
            if not key.startswith(("KERYKEION_", "LIBEPHEMERIS_")) and key != "PYTHONPATH"
        }
        expected_native = os.environ.get("KERYKEION_TEST_NATIVE_SHA256", "")
        with tempfile.TemporaryDirectory(prefix="kerykeion-initial-state-") as directory:
            environment.update(HOME=directory, KERYKEION_LEB_MODE=mode,
                               KERYKEION_EPHE_PATH=path, LIBEPHEMERIS_NETWORK_POLICY="sealed")
            if request is not None:
                environment["KERYKEION_BACKEND"] = request
            action = "ordinary"
            if missing_file:
                action = "missing-file"
                environment["KERYKEION_LEB_FILE"] = str(Path(directory) / "missing.leb2")
            run = subprocess.run([sys.executable, "-I", "-B", "-c", WORKER, expected_native, action],
                                 cwd=Path(directory), env=environment, capture_output=True,
                                 text=True, timeout=30, check=True)
        return json.loads(run.stdout)

    def test_blank_and_explicit_lib_start_with_unconfigured_owner(self):
        expected = {"backend": "libephemeris", "path": "", "selection": "leb",
                    "current_config": None, "modes": ["leb", "auto", "skyfield", "horizons"]}
        for request in (None, "", " \t\u00a0", " LiBePhEmErIs "):
            with self.subTest(request=request):
                self.assertEqual(self.observe(request, " LEB "), expected)

    def test_unrecognized_engine_names_raise_value_error(self):
        for request in (" NATIVE ", " LEB ", "temporary", "not-a-backend", "caller-only-engine"):
            with self.subTest(request=request):
                self.assertEqual(self.observe(request, "leb"), {"error": "builtins.ValueError"})

    def test_lib_rejects_an_invalid_mode(self):
        self.assertEqual(self.observe("libephemeris", " INVALID-MODE "), {"error": "builtins.ValueError"})

    @unittest.skipUnless(os.name == "posix", "requires POSIX environment bytes")
    def test_non_utf8_backend_request_raises_value_error(self):
        request = os.fsdecode(b"\t LIB\xffEPHEMERIS \xc2\xa0")
        self.assertEqual(self.observe(request, "leb"), {"error": "builtins.ValueError"})

    def test_explicit_path_preserves_spelling_after_stripping(self):
        value = self.observe("libephemeris", "leb", "  ./manual/../ephemeris/  ")
        self.assertEqual(value["path"], "./manual/../ephemeris/")
        self.assertEqual(value["selection"], "leb")
        self.assertIsNone(value["current_config"])

    @unittest.skipUnless(os.name == "posix", "requires POSIX environment bytes")
    def test_non_utf8_mode_is_invalid_for_lib_and_ignored_by_swiss(self):
        from kerykeion import _native

        mode = os.fsdecode(b"  L\xffEB \xc2\xa0")
        self.assertEqual(self.observe("libephemeris", mode), {"error": "builtins.ValueError"})
        if hasattr(_native, "native_swiss_version"):
            self.assertEqual(self.observe("swisseph", mode)["selection"], "swiss")

    @unittest.skipUnless(os.name == "posix", "requires POSIX environment bytes")
    def test_explicit_path_preserves_undecodable_filesystem_bytes(self):
        from kerykeion import _native

        path = os.fsdecode(b" \t./data-\xff/ \xc2\xa0")
        engines = ["libephemeris"]
        if hasattr(_native, "native_swiss_version"):
            engines.append("swisseph")
        for engine in engines:
            with self.subTest(engine=engine):
                value = self.observe(engine, "leb", path)
                self.assertEqual(os.fsencode(value["path"]), b"./data-\xff/")
                self.assertEqual(value["backend"], engine)
                self.assertIsNone(value["current_config"])

    def test_explicit_swiss_selection_ignores_lib_mode_or_reports_unavailable(self):
        from kerykeion import _native

        for request in ("swisseph", " SwIsSePh "):
            with self.subTest(request=request):
                value = self.observe(request, "unused-invalid-mode")
                if hasattr(_native, "native_swiss_version"):
                    self.assertEqual(value, {
                        "backend": "swisseph", "selection": "swiss", "path": "",
                        "current_config": None, "modes": ["leb", "auto", "skyfield", "horizons"],
                    })
                else:
                    self.assertEqual(value, {"error": "builtins.RuntimeError"})

    def test_missing_explicit_leb_file_fails_at_first_read_and_preserves_owner_selection(self):
        for request in ("libephemeris", " LiBePhEmErIs "):
            with self.subTest(request=request):
                value = self.observe(request, "leb", missing_file=True)
                self.assertEqual((value["backend"], value["selection"], value["current_config"]),
                                 ("libephemeris", "leb", None))
                self.assertFalse(value["initially_closed"])
                error = "_native.NativeCalculationError"
                self.assertEqual(value["explicit_error"], error)
                self.assertEqual(value["read_errors"], [error, error])
                self.assertEqual(value["after_failure"], ["leb", None, False])


if __name__ == "__main__":
    unittest.main()
