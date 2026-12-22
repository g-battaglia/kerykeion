"""Admit the installed UTC reference without importing an engine in the candidate."""

import importlib.abc
import inspect
import json
import os
import subprocess
import sys
from pathlib import Path

from compatibility_paths import LEB_FILE, LIB_SDK_BY_FACADE, SOURCE_ROOT
from failures import qualified_exception_class


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(fullname)


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402 - install the import guard first.

SOURCE = os.environ.get("KERYKEION_ORACLE_SOURCE") or str(SOURCE_ROOT)
SOURCE_PYTHON = os.environ.get("KERYKEION_SOURCE_PYTHON", "")
LIB_PYTHON = os.environ.get("KERYKEION_LIB_ORACLE_PYTHON") or SOURCE_PYTHON
SWISS_PYTHON = os.environ.get("KERYKEION_SWISS_ORACLE_PYTHON") or SOURCE_PYTHON
DATA = LEB_FILE
ENGINE = os.environ.get("KERYKEION_TEST_BACKEND", backend.BACKEND_NAME)


def sdk_digest(engine):
    """Provide the native identity for the requested reference engine."""
    digest = os.environ.get("KERYKEION_TEST_SDK_NATIVE_SHA256", "")
    if engine == "libephemeris":
        return os.environ.get("KERYKEION_TEST_LIB_SDK_NATIVE_SHA256") or digest
    return digest


SDK_DIGEST = sdk_digest(ENGINE)


def admitted_sdk_digest(engine):
    """Resolve the selected digest from the environment or an installed receipt."""
    digest = sdk_digest(engine)
    if receipt := os.environ.get("KERYKEION_TEST_SDK_ADMISSION"):
        identity = json.loads(Path(receipt).read_text())["source_backend"]
        if identity["backend"] != engine:
            raise ValueError("SDK admission backend differs")
        if digest and digest != identity["native_sha256"]:
            raise ValueError("SDK admission digest differs")
        digest = identity["native_sha256"]
    if not digest:
        raise ValueError(f"requires an admitted native SDK digest for {engine}")
    return digest


DRIVER = f"LIB_SDK_BY_FACADE = {LIB_SDK_BY_FACADE!r}\n" + '''
import hashlib,json,sys,warnings
from pathlib import Path
source = Path(sys.argv[1])
facade = hashlib.sha256((source/'kerykeion/ephemeris_backend/backend.py').read_bytes()).hexdigest()
if facade not in LIB_SDK_BY_FACADE:
 raise ValueError('SDK probe requires a pinned backend facade')
if sys.argv[3]=='libephemeris':
 import libephemeris as ephe
 from libephemeris import _core
 assert ephe.__version__ == LIB_SDK_BY_FACADE[facade], 'reference SDK version differs'
 assert hashlib.sha256(Path(_core.__file__).read_bytes()).hexdigest()==sys.argv[4]
else:
 sys.path.insert(0,str(source))
 from kerykeion.ephemeris_backend.backend import ephe,BACKEND_NAME
 assert BACKEND_NAME==sys.argv[3]
 import swisseph
 assert swisseph.version=='2.10.03'
 assert hashlib.sha256(Path(swisseph.__file__).read_bytes()).hexdigest()==sys.argv[4]
''' + '\n' + inspect.getsource(qualified_exception_class)


def run_lib_oracle(python, worker, argument, *, timeout):
    """Run a JSON probe with the pinned Lib SDK, independent of the wheel's import engine.

    The worker receives its input in sys.argv[2]. DRIVER verifies the selected
    facade, SDK version and extension digest before any probe reads. Require
    the extension to come from the requested interpreter's prefix as well.
    """
    digest = admitted_sdk_digest("libephemeris")
    driver = DRIVER + """
assert Path(_core.__file__).resolve(strict=True).is_relative_to(Path(sys.prefix).resolve())
"""
    env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
    env["KERYKEION_BACKEND"] = "libephemeris"
    result = subprocess.run(
        [python, "-I", "-B", "-c", driver + worker, SOURCE, argument, "libephemeris", digest],
        env=env, capture_output=True, text=True, timeout=timeout, check=True,
    )
    return json.loads(result.stdout)
