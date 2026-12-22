"""Fresh-process selection and public failure classes on the installed backend."""

import inspect
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from failures import qualified_exception_class


WORKER = """
import importlib.abc
import json
import sys


class RejectPythonEngines(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"Python engine fallback: {fullname}")


sys.meta_path.insert(0, RejectPythonEngines())
""" + inspect.getsource(qualified_exception_class) + """
try:
    import kerykeion
    from kerykeion.ephemeris_backend import backend
    ephe = backend.ephe
except Exception as error:
    print(json.dumps({"import_failure": qualified_exception_class(type(error))}))
else:
    assert kerykeion.BACKEND_NAME == backend.BACKEND_NAME
    result = {
        "backend": backend.BACKEND_NAME,
        "name": ephe.__name__,
        "selection": ephe.selected_backend,
        "julian_day": ephe.julday(2000, 1, 1, 12.0),
    }
    if sys.argv[1] == "position":
        try:
            ephe.calc_ut(2451545.0, ephe.SUN)
        except Exception as error:
            result["position_failure"] = qualified_exception_class(type(error))
        result["selection_after_position"] = ephe.selected_backend
    print(json.dumps(result))
"""

LIB = {"backend": "libephemeris", "name": "libephemeris", "selection": "leb", "julian_day": 2451545.0}
SWISS = {"backend": "swisseph", "name": "swisseph", "selection": "swiss", "julian_day": 2451545.0}


class BackendEnvironmentSelection(unittest.TestCase):
    def run_import(self, request, *, leb_mode=None, position=False):
        with tempfile.TemporaryDirectory(prefix="backend-selection-") as folder:
            environment = dict(os.environ)
            environment.pop("KERYKEION_BACKEND", None)
            environment.pop("KERYKEION_LEB_MODE", None)
            environment.update(
                KERYKEION_LEB_FILE=str(Path(folder) / "missing.leb2"),
                LIBEPHEMERIS_NETWORK_POLICY="sealed",
            )
            if request is not None:
                environment["KERYKEION_BACKEND"] = request
            if leb_mode is not None:
                environment["KERYKEION_LEB_MODE"] = leb_mode
            run = subprocess.run(
                [sys.executable, "-I", "-B", "-c", WORKER, "position" if position else "metadata"],
                env=environment, cwd=folder, capture_output=True, text=True, timeout=30, check=True,
            )
            return json.loads(run.stdout)

    def test_invalid_request_raises_value_error(self):
        for request in ("not-a-backend", " native ", "LEB", "temporary"):
            with self.subTest(request=request):
                self.assertEqual(self.run_import(request), {"import_failure": "builtins.ValueError"})

    def test_absent_blank_and_explicit_lib_select_the_default_engine(self):
        for request in (None, "", " \t\u00a0", " LiBePhEmErIs "):
            with self.subTest(request=request):
                self.assertEqual(self.run_import(request), LIB)

    def test_explicit_swiss_ignores_leb_mode_or_refuses_when_unavailable(self):
        from kerykeion import _native

        expected = SWISS if hasattr(_native, "native_swiss_version") else {"import_failure": "builtins.RuntimeError"}
        for request in ("swisseph", " SwIsSePh "):
            with self.subTest(request=request):
                self.assertEqual(self.run_import(request, leb_mode="not-a-mode"), expected)

    def test_missing_explicit_lib_file_preserves_selection_on_position_failure(self):
        self.assertEqual(self.run_import("libephemeris", leb_mode="leb", position=True), LIB | {
            "position_failure": "_native.NativeCalculationError",
            "selection_after_position": "leb",
        })


if __name__ == "__main__":
    unittest.main()
