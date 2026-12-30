"""Run tests and capture a snapshot from installed Python and CLI wheels.

Usage: path/to/venv/python -I tools/checks/verify_wheel_install.py --out target/wheel-smoke
Install both wheels into the same fresh environment before invoking this tool.
"""

import argparse
import importlib.metadata
import json
import os
import subprocess
import sys
import sysconfig
import tempfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]


def installed_products() -> Path:
    """Require both libraries and the binary to come from the selected environment."""
    import kerykeion
    from kerykeion import _native

    prefix = Path(sys.prefix).resolve()
    for module in (kerykeion, _native):
        if not Path(module.__file__).resolve().is_relative_to(prefix):
            raise ValueError(f"{module.__name__} was not loaded from the wheel environment")
    versions = {name: importlib.metadata.version(name) for name in ("kerykeion", "kerykeion-cli")}
    if len(set(versions.values())) != 1:
        raise ValueError(f"Installed product versions differ: {versions}")
    if kerykeion.__version__ != versions["kerykeion"]:
        raise ValueError("Python must report its distribution version, not the Rust Core version")
    if _native._build_debug_assertions is not False:
        raise ValueError("The Python wheel contains a debug extension")
    scripts = Path(sysconfig.get_path("scripts"))
    executable = scripts / ("kerykeion.exe" if sys.platform == "win32" else "kerykeion")
    binary = executable.resolve(strict=True)
    if not binary.is_file() or not binary.is_relative_to(prefix):
        raise ValueError(f"CLI is not installed inside the wheel environment: {binary}")
    print(f"Installed {versions} in {prefix}", flush=True)
    return binary


def environment(home: Path):
    """Use bundled Base data and avoid reading any pre-existing user configuration."""
    prefixes = ("KERYKEION_", "LIBEPHEMERIS_", "PYTHON", "XDG_")
    env = {name: value for name, value in os.environ.items() if not name.startswith(prefixes)}
    env.pop("SE_EPHE_PATH", None)
    env.pop("SWISSEPH_EPHE_DIR", None)
    env.update(HOME=str(home), USERPROFILE=str(home), APPDATA=str(home / "appdata"),
               LOCALAPPDATA=str(home / "localappdata"), XDG_CONFIG_HOME=str(home / "config"),
               TZ="UTC", PYTHONUTF8="1", PYTHONDONTWRITEBYTECODE="1",
               KERYKEION_BACKEND="libephemeris", KERYKEION_TEST_BACKEND="libephemeris",
               KERYKEION_LEB_MODE="leb", LIBEPHEMERIS_PRECISION="base",
               LIBEPHEMERIS_NETWORK_POLICY="sealed",
               LIBEPHEMERIS_DATA_DIR=str(home / "libephemeris"))
    return env


def smoke_cli(binary: Path, home: Path, env):
    """Exercise the installed binary at a fixed moment without a location lookup."""
    def run(*argv):
        return subprocess.check_output((str(binary), *argv, "-f", "json"), cwd=home, env=env, timeout=60)

    report = json.loads(run("status", "--check"))
    if report.get("backend") != "libephemeris" or report.get("ok") is not True:
        raise ValueError(f"The installed default backend is not ready: {report}")
    subject = json.loads(run("natal", "--name", "Wheel smoke", "--offline", "--date", "2000-01-01",
                             "--time", "12:00", "--lat", "51.5", "--lng", "0", "--tz", "Etc/UTC"))
    if subject.get("name") != "Wheel smoke" or subject.get("sun") is None:
        raise ValueError("The installed CLI did not produce the expected subject chart")
    print("Installed CLI smoke passed", flush=True)


def wheel_contracts(env: dict[str, str]) -> int:
    """Check shipped interfaces without a reference checkout or external kernels.

    Source discovery also exercises historical private renderer hooks and reads
    older Git objects. Keep that separate from the installed-product contract.
    Run each module in its own interpreter so import guards cannot leak.
    """
    suites = {
        "python": (
            "test_candidate_origin",
            "test_native_backend_defaults",
            "test_native_context_models",
        ),
        "python_compatibility": (
            "test_native_package_exports",
            "test_public_root_surface",
            "test_native_models",
            "test_public_relationship_score",
            "test_public_score_positions",
            "test_relationship_score_v2",
        ),
    }
    status = 0
    for directory, modules in suites.items():
        for module in modules:
            # Run from the repository root for tools.* imports, but never add
            # python/ to sys.path: the product must come from the installed wheel.
            if not (ROOT / "tests" / directory / f"{module}.py").is_file():
                raise FileNotFoundError(f"Missing installed-wheel contract: {module}")
            result = subprocess.run(
                (sys.executable, "-B", "-m", "unittest", "discover", "-v",
                 "-s", f"tests/{directory}", "-p", f"{module}.py"),
                cwd=ROOT, env=env, check=False,
            )
            status = status or result.returncode
    return status


def main() -> int:
    """Check the wheels, run Python tests, and write deterministic snapshot files."""
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--out", type=Path, help="Run the suite and write a snapshot here")
    mode.add_argument("--smoke-only", action="store_true", help="Check the installed release products only")
    parser.add_argument("--tzpath", type=Path, help="Use an explicit system TZif fixture directory")
    parser.add_argument("--wheel-contracts", action="store_true",
                        help="With --out, run installed product contracts instead of historical source discovery")
    args = parser.parse_args()
    if args.wheel_contracts and not args.out:
        parser.error("--wheel-contracts requires --out")
    snapshot_options = []
    tzpath = args.tzpath.resolve() if args.tzpath is not None else None
    if tzpath is not None:
        if not tzpath.is_dir():
            parser.error(f"--tzpath is not a directory: {tzpath}")
        snapshot_options = ["--tzpath", str(tzpath)]
    with tempfile.TemporaryDirectory(prefix="kerykeion-wheel-test-") as temp:
        home = Path(temp)
        env = environment(home)
        if tzpath is not None:
            env["PYTHONTZPATH"] = str(tzpath)
        os.environ.clear()
        os.environ.update(env)
        binary = installed_products()
        smoke_cli(binary, home, env)
        if args.smoke_only:
            return 0
        if args.wheel_contracts:
            status = wheel_contracts(env)
        else:
            # The test directory is not a package, so use it as the discovery root.
            status = subprocess.run((sys.executable, "-m", "unittest", "discover", "-v", "-s", "tests/python"),
                                    cwd=ROOT, env=env, check=False).returncode
        # Preserve digest evidence even if an independent unittest fails.
        subprocess.run((sys.executable, str(ROOT / "tools/snapshot/run.py"), "--out", str(args.out.resolve()),
                        "--cli", str(binary), *snapshot_options), cwd=ROOT, env=env, check=True)
        return status


if __name__ == "__main__":
    raise SystemExit(main())
