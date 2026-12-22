"""Explicit external inputs shared by public compatibility checks.

Installed qualification supplies every path through the environment. The local
fallbacks only describe the existing extracted-source/oracle fixture layout;
there is no fallback to the candidate interpreter or a moving Source checkout.
"""

import contextlib
import hashlib
import io
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ORACLE = ROOT / "target/oracle/6.1.1"
INTERPRETER = "Scripts/python.exe" if sys.platform == "win32" else "bin/python"
SOURCE_ROOT = Path(os.environ.get("KERYKEION_SOURCE_ROOT", ORACLE / "source"))
SOURCE_PYTHON = Path(os.environ.get("KERYKEION_SOURCE_PYTHON", ORACLE / "venv" / INTERPRETER))
SOURCE_REPOSITORY = Path(os.environ.get("KERYKEION_SOURCE_REPOSITORY", ROOT.parent / "kerykeion"))
# Historical Rust-port declarations live in a different Git repository from
# the Python reference. Never use this path to import the candidate package.
HISTORY_REPOSITORY = Path(os.environ.get("KERYKEION_TEST_HISTORY_REPOSITORY", ROOT))
SWISS_DIR = os.environ.get("SWISSEPH_EPHE_DIR", str(Path.home() / ".kerykeion/sweph"))
EPHE_DIR = os.environ.get("KERYKEION_EPHE_PATH", SWISS_DIR)
LEB_FILE = Path(os.environ.get("KERYKEION_LEB_FILE", Path.home() / ".libephemeris/leb/base_core.leb2"))

# Cumulative integration fixtures use <root>/leb alongside de440.bsp and spk/.
# A single arbitrary LEB_FILE is not authorization to scan its parent for kernels.
INTEGRATION_DATA_ROOT = Path(os.environ.get("KERYKEION_TEST_LEB_DIRECTORY", Path.home() / ".libephemeris/leb")).parent

# Raw SDK qualification is separate from replaying a release's Python lockfile.
# Retain the historical 4.0.0 SDK probe with the 6.0.3 facade; for 6.1.1
# require the SDK identified in validation/source/source-pin.json.
LIB_SDK_BY_FACADE = {
    "cf0526dccde5d382f764ac73dec0e12a3af4aca13c4b52d7fb14abd20e39f4e2": "4.0.0",
    "61c140e641d6b73fb025af726ffce3a5c00f91b05a021eaf022a558845d5a70d": "4.1.0",
}
# The SDK probes also import application factories. Bind their exact bytes to
# the same facade so a historical factory cannot silently run with a newer SDK.
SUBJECT_FACTORY_BY_FACADE = {
    "cf0526dccde5d382f764ac73dec0e12a3af4aca13c4b52d7fb14abd20e39f4e2":
        "3108007155894833621462fe181111584f2cd4e07eb6635df36a437119687ada",
    "61c140e641d6b73fb025af726ffce3a5c00f91b05a021eaf022a558845d5a70d":
        "21b3c4c62f3fccff1e1a00de6206e952297fef075de2b5e41933f0e89427d428",
}
HELIACAL_FACTORY_BY_FACADE = {
    "cf0526dccde5d382f764ac73dec0e12a3af4aca13c4b52d7fb14abd20e39f4e2":
        "ae196ed5ba0ae402ae302803b11d0f99406765528a4ac49659c8aafb68958d34",
    "61c140e641d6b73fb025af726ffce3a5c00f91b05a021eaf022a558845d5a70d":
        "63bff762c06a5039eaa6d7c4f42fac8f61a038b4415cf1034ab3dd6396d88f57",
}
# This is the native Rust package, not the Python oracle distribution.
NATIVE_LIB_VERSION = "2.0.0"


def sdk_backend_source_digest(source: str | Path) -> str:
    """Select the immutable facade digest that the child will verify before import."""
    backend_path = Path(source) / "kerykeion/ephemeris_backend/backend.py"
    digest = hashlib.sha256(backend_path.read_bytes()).hexdigest()
    if digest not in LIB_SDK_BY_FACADE:
        raise ValueError(f"SDK probe requires a pinned backend facade: {backend_path}")
    return digest


def prepare_differential_candidate():
    """Use the admitted wheel in candidate subprocesses, or the development checkout."""
    from tools.run_python_tests import installed_native

    with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
        admitted = installed_native()
    if admitted is None:
        sys.path.insert(0, str(ROOT / "python"))


def real_backend(value=None):
    """Select the declared real engine without changing synthetic providers.

    Existing standalone fixtures retain Swiss unless their caller explicitly
    supplies KERYKEION_TEST_BACKEND. Installed qualification always supplies it;
    a missing or invalid selected engine never falls back to another engine.
    """
    selected = os.environ.get("KERYKEION_TEST_BACKEND", "swisseph") if value is None else value
    if selected not in ("libephemeris", "swisseph"):
        raise ValueError("KERYKEION_TEST_BACKEND must be libephemeris or swisseph")
    return selected


def reset_selected_session(backend):
    """Clean up a fixture without switching engines or requiring optional Swiss support."""
    # Lifecycle changes take their own lock. A test may have closed its owner;
    # reopen that same selection before resetting its per-calculation settings.
    backend.ephe.reopen()
    with backend.EPHEMERIS_LOCK:
        backend.reset_ephemeris_session()


def select_real_backend(ephe, *, analytical=False):
    """Prepare a candidate-only native fixture in its selected engine.

    The historical Swiss fixture keeps its original Swiss/analytical choice.
    A Lib fixture retains the actual imported native Runtime and reopens that
    same owner when needed. It never replaces native discovery with a guessed
    single image or an eager setup context, and never calls a Python engine.
    """
    if real_backend() == "swisseph":
        return ephe.select_analytical() if analytical else ephe.select_swiss()
    if ephe.selected_backend != "leb":
        raise ValueError("the LibEphemeris fixture did not import its selected native owner")
    return ephe.reopen()
