"""Locate the optional pinned Python oracle for native test comparisons."""

import os
import stat
import sys
from pathlib import Path
from unittest import SkipTest


ROOT = Path(__file__).resolve().parents[2]
ORACLE = ROOT / "target/oracle/6.0.3"
ORACLE_REVISION = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"


def required_path(variable: str, default: Path, label: str, *, member: str = "", directory: bool = False) -> Path:
    """Skip an absent default, not an invalid explicitly supplied input."""
    value = os.environ.get(variable)
    if value == "":
        raise ValueError(f"{variable} must not be empty")
    path = Path(value) if value is not None else default
    target = path / member if member else path
    try:
        mode = target.stat().st_mode
    except FileNotFoundError:
        if value is not None:
            raise
        raise SkipTest(f"{label} unavailable: {target}") from None
    if not (stat.S_ISDIR(mode) if directory else stat.S_ISREG(mode)):
        node_type = "directory" if directory else "regular file"
        raise ValueError(f"{label} must be a {node_type}: {target}")
    return path


def candidate_root() -> Path:
    """Use the parent's package in child probes, never an unrelated checkout build."""
    import kerykeion
    from kerykeion import _native

    package = Path(kerykeion.__file__).resolve().parent
    if Path(_native.__file__).resolve().parent != package:
        raise ValueError(f"Candidate package and extension have different origins: {package}, {_native.__file__}")
    return package.parent


def oracle_source() -> Path:
    """Return the exported source, or skip if the optional default is absent."""
    return required_path("KERYKEION_SOURCE_ROOT", ORACLE / "source", "Pinned Python oracle source",
                         member="kerykeion/__init__.py")


def oracle_python() -> str:
    """Return the oracle executable without resolving away its venv launcher."""
    executable = "Scripts/python.exe" if sys.platform == "win32" else "bin/python"
    path = required_path("KERYKEION_SOURCE_PYTHON", ORACLE / "venv" / executable,
                         "Pinned Python oracle interpreter")
    return str(path.absolute())


def oracle_repository() -> Path:
    """Return the read-only Git repository used to verify source bytes."""
    return required_path("KERYKEION_SOURCE_REPOSITORY", ROOT.parent / "kerykeion",
                         "Pinned upstream Git repository", directory=True)


def verify_oracle_source(source: Path) -> None:
    """Admit the historical oracle used by these frozen renderer probes."""
    from tools.rust_core.differential import verify_source

    verify_source(source, oracle_repository(), revision=ORACLE_REVISION)
