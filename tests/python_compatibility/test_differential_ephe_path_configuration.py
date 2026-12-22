"""Public import configuration values in independent Swiss Source processes.

Import logging and environment-library internals are deliberately unobserved.
Manual empty file names exercise discovery only; no astronomy is requested.
"""

import contextlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from installed_charts_support import differential
from compatibility_paths import real_backend


def initial_values():
    from kerykeion.ephemeris_backend import backend
    from kerykeion.settings.config_constants import DEFAULT_SWEPH_DOWNLOAD_DIR

    home = os.environ["HOME"]
    path = backend.EPHE_DATA_PATH
    default = backend.DEFAULT_SWEPH_DOWNLOAD_DIR
    assert type(path) is str and type(default) is str
    assert type(backend.BACKEND_NAME) is str
    assert backend.BACKEND_NAME == "swisseph"
    assert backend.DEFAULT_SWEPH_DOWNLOAD_DIR == DEFAULT_SWEPH_DOWNLOAD_DIR
    assert default == str(Path(home) / ".kerykeion" / "sweph")
    if path == default:
        path = "<public-default>"
    return {
        "backend": backend.BACKEND_NAME,
        "path": path,
        "default_alias": True,
        "mode_vocabulary": list(backend.VALID_LEB_MODES),
    }


def snapshot():
    root = sys.argv[-1]
    result = {}
    with tempfile.TemporaryDirectory(prefix="kerykeion-path-config-") as scratch:
        home = Path(scratch)
        default = home / ".kerykeion" / "sweph"
        default.mkdir(parents=True)
        for label, request, has_data in (
            ("blank", "", False), ("space", "  ", False),
            ("explicit", "  /manual/ephemeris/../path/  ", False),
            ("auto", "", True), ("explicit-with-default", " ./manual/../path/ ", True),
        ):
            data = default / "manual.SE1"
            if has_data:
                data.write_bytes(b"")
            elif data.exists():
                data.unlink()
            env = os.environ.copy()
            env.update(HOME=str(home), KERYKEION_BACKEND=" SWISSEPH ",
                       KERYKEION_EPHE_PATH=request,
                       KERYKEION_LEB_MODE="unused-invalid-mode")
            completed = subprocess.run(
                [sys.executable, "-I", "-B", __file__, "--initial", root],
                env=env, capture_output=True, text=True, timeout=30,
            )
            if completed.returncode:
                raise AssertionError("configuration child failed: " + label + "\n" + completed.stderr)
            value = json.loads(completed.stdout)
            expected = request.strip() if request.strip() else (
                "<public-default>" if has_data else "")
            assert value["path"] == expected
            result[label] = value
    return result


class EphePathConfigurationDifferential(unittest.TestCase):
    def test_public_swiss_import_configuration_values(self):
        differential(self, Path(__file__))


def lib_initial_values():
    """Observe the public Lib import policy without acquiring ephemeris data."""
    from kerykeion.ephemeris_backend import backend
    from kerykeion.settings.config_constants import DEFAULT_SWEPH_DOWNLOAD_DIR

    assert backend.BACKEND_NAME == "libephemeris"
    assert type(backend.EPHE_DATA_PATH) is str
    assert backend.DEFAULT_SWEPH_DOWNLOAD_DIR == DEFAULT_SWEPH_DOWNLOAD_DIR
    assert DEFAULT_SWEPH_DOWNLOAD_DIR == str(Path(os.environ["HOME"]) / ".kerykeion" / "sweph")
    return {"backend": backend.BACKEND_NAME, "path": backend.EPHE_DATA_PATH,
            "default_alias": True, "mode_vocabulary": list(backend.VALID_LEB_MODES)}


def lib_snapshot():
    """Retain all five path requests, including unrelated local Swiss files."""
    root = sys.argv[-1]
    result = {}
    with tempfile.TemporaryDirectory(prefix="kerykeion-lib-path-config-") as scratch:
        home = Path(scratch)
        default = home / ".kerykeion" / "sweph"
        default.mkdir(parents=True)
        for label, request, has_data in (
            ("blank", "", False), ("space", "  ", False),
            ("explicit", "  /manual/ephemeris/../path/  ", False),
            ("auto", "", True), ("explicit-with-default", " ./manual/../path/ ", True),
        ):
            data = default / "manual.SE1"
            if has_data:
                data.write_bytes(b"")
            elif data.exists():
                data.unlink()
            environment = dict(os.environ, HOME=str(home), KERYKEION_BACKEND=" LIBEPHEMERIS ",
                               KERYKEION_EPHE_PATH=request, KERYKEION_LEB_MODE=" LEB ")
            completed = subprocess.run(
                [sys.executable, "-I", "-B", __file__, "--initial-lib", root],
                env=environment, capture_output=True, text=True, timeout=30)
            if completed.returncode:
                raise AssertionError("Lib import configuration child failed: " + label)
            value = json.loads(completed.stdout)
            assert value["path"] == request.strip()
            result[label] = value
    return result


class LibEphePathConfigurationDifferential(unittest.TestCase):
    def test_public_lib_import_configuration_values(self):
        differential(self, Path(__file__), snapshot="--snapshot-lib")


if __name__ == "__main__":
    if "--initial-lib" in sys.argv or "--snapshot-lib" in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            value = lib_initial_values() if "--initial-lib" in sys.argv else lib_snapshot()
        print(json.dumps(value, ensure_ascii=True))
    elif "--initial" in sys.argv or "--snapshot" in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            value = initial_values() if "--initial" in sys.argv else snapshot()
        print(json.dumps(value, ensure_ascii=True))
    else:
        selected = ("LibEphePathConfigurationDifferential" if real_backend() == "libephemeris"
                    else "EphePathConfigurationDifferential")
        unittest.main(defaultTest=selected)
