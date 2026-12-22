"""Capture public behavior using a release extension and an optional release CLI.

Usage: python tools/snapshot/run.py --out DIR --cli target/release/kerykeion
"""

import argparse
import contextlib
import fnmatch
import hashlib
from importlib.metadata import version
import io
import json
import os
import platform
import re
import subprocess
import sys
import tempfile
import time
import warnings
from pathlib import Path


class OfflineAccess(RuntimeError):
    """Indicate a snapshot case that attempted to use the network."""


def reject_network(event, _args):
    """Deny Python socket connections and name lookups in the worker."""
    if event in {"socket.connect", "socket.getaddrinfo", "socket.gethostbyname", "socket.sendto"}:
        raise OfflineAccess(f"Snapshot cases must run offline ({event})")


def encoded(value) -> bytes:
    """Store JSON in the order emitted by the public API."""
    return (json.dumps(value, ensure_ascii=True, indent=2, allow_nan=False) + "\n").encode()


def qualified(cls: type) -> str:
    """Use the import-qualified name for warnings and exceptions."""
    return f"{cls.__module__}.{cls.__qualname__}"


def environment(home: Path, backend: str, leb_file: Path | None,
                tzpath: Path | None = None):
    """Pin data and locale instead of inheriting the caller's backend settings."""
    forbidden = ("KERYKEION_", "LIBEPHEMERIS_", "PYTHON", "XDG_")
    env = {k: v for k, v in os.environ.items() if not k.startswith(forbidden)}
    env.pop("SWISSEPH_EPHE_DIR", None)
    env.pop("SE_EPHE_PATH", None)
    env.update(
        HOME=str(home), USERPROFILE=str(home), APPDATA=str(home / "appdata"),
        LOCALAPPDATA=str(home / "localappdata"), XDG_CONFIG_HOME=str(home / "config"),
        XDG_DATA_HOME=str(home / "data"), XDG_CACHE_HOME=str(home / "cache"),
        TZ="UTC", LANG="C.UTF-8", LC_ALL="C.UTF-8", PYTHONHASHSEED="0", PYTHONUTF8="1",
        PYTHONDONTWRITEBYTECODE="1", KERYKEION_BACKEND=backend, KERYKEION_LEB_MODE="leb",
        LIBEPHEMERIS_PRECISION="base", LIBEPHEMERIS_DATA_DIR=str(home / "libephemeris"),
        LIBEPHEMERIS_NETWORK_POLICY="sealed",
    )
    if leb_file is not None:
        env["KERYKEION_LEB_FILE"] = str(leb_file)
    if tzpath is not None:
        env["PYTHONTZPATH"] = str(tzpath)
    return env


def capture_python(case):
    """Collect a case's exact outputs and report unexpected errors, not baselines."""
    stdout, stderr = io.StringIO(), io.StringIO()
    error = None
    outputs = {}
    with warnings.catch_warnings(record=True) as caught, contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
        warnings.simplefilter("always")
        try:
            outputs = case.call()
        except Exception as exc:
            if isinstance(exc, OfflineAccess) or not case.invalid or (
                case.error_type is not None and qualified(type(exc)) != case.error_type
            ):
                raise
            error = exc
        else:
            if case.invalid:
                raise ValueError(f"Invalid case {case.id} unexpectedly succeeded")
    if stdout.getvalue():
        outputs["stdout.txt"] = stdout.getvalue().encode()
    if stderr.getvalue():
        outputs["stderr.txt"] = stderr.getvalue().encode()
    outputs["warnings.json"] = encoded([{"category": qualified(w.category), "message": str(w.message)} for w in caught])
    return outputs, error


def capture_cli(case, binary: Path, directory: Path):
    """Run exact argv, with per-case filesystem state and optional setup commands."""
    env = dict(os.environ)
    # CLI profiles must not inherit state from a previous snapshot case.
    work_env = environment(directory, env["KERYKEION_BACKEND"],
                           Path(env["KERYKEION_LEB_FILE"]) if "KERYKEION_LEB_FILE" in env else None,
                           Path(env["PYTHONTZPATH"]) if "PYTHONTZPATH" in env else None)
    argv = [str(binary)]
    for setup in case.setup:
        subprocess.run([*argv, *setup], env=work_env, cwd=directory, capture_output=True, timeout=120, check=True)
    result = subprocess.run([*argv, *case.argv], env=work_env, cwd=directory, capture_output=True, timeout=120)
    if result.returncode != case.exit_code:
        raise ValueError(f"{case.id}: exit {result.returncode} (expected {case.exit_code}); stderr={result.stderr!r}")
    stdout, stderr = result.stdout, result.stderr
    if case.clock_field:
        # Preserve UTC notation and all surrounding bytes, ignoring only the
        # wall-clock value that a standalone binary has no way to inject.
        prefix = f'"{case.clock_field}": "'.encode()
        pattern = re.escape(prefix) + rb'\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\+00:00"'
        stdout, count = re.subn(pattern, prefix + b'2000-01-01T00:00:00+00:00"', stdout)
        if count != 1:
            raise ValueError(f"Expected one UTC timestamp for {case.clock_field}, got {count}")
    def normalize_path(path, placeholder, stdout, stderr):
        # Diagnostic text and JSON quote the same path differently on Windows.
        spellings = (json.dumps(str(path), ensure_ascii=False)[1:-1].encode(), str(path).encode())
        if not any(actual in stdout or actual in stderr for actual in spellings):
            raise ValueError(f"{case.id}: {placeholder.decode()} missing from the CLI output")
        for actual in spellings:
            stdout = stdout.replace(actual, placeholder)
            stderr = stderr.replace(actual, placeholder)
        return stdout, stderr

    if case.capture_home_path:
        stdout, stderr = normalize_path(directory, b"<snapshot-home>", stdout, stderr)
    if case.capture_executable_path:
        stdout, stderr = normalize_path(binary, b"<snapshot-executable>", stdout, stderr)
    artifacts = {"stdout.txt": stdout, "stderr.txt": stderr, "exit.json": encoded(result.returncode)}
    artifacts.update({name: (directory / name).read_bytes() for name in case.files})
    return artifacts, None


def artifact_metadata(cli: Path | None):
    """Record the tested environment and reject a debug native extension."""
    import kerykeion

    def sha256(path):
        with Path(path).open("rb") as file:
            return hashlib.file_digest(file, "sha256").hexdigest()

    requested = os.environ["KERYKEION_BACKEND"]
    selected = kerykeion.BACKEND_NAME
    if requested != selected:
        raise ValueError(f"Snapshot requested {requested}, but Python selected {selected}")
    native = getattr(kerykeion, "_native", None)
    if native is not None and native._build_debug_assertions is not False:
        raise ValueError("Snapshot requires a release native extension")
    return {
        "platform": {"system": platform.system(), "release": platform.release(), "machine": platform.machine()},
        "python": platform.python_version(),
        "pydantic": version("pydantic"),
        "kerykeion": version("kerykeion"),
        "backend": selected,
        "ephe_path": os.environ.get("KERYKEION_EPHE_PATH"),
        "leb_file": os.environ.get("KERYKEION_LEB_FILE"),
        "tzpath": os.environ.get("PYTHONTZPATH"),
        "native_sha256": sha256(native.__file__) if native is not None else None,
        "cli_sha256": sha256(cli) if cli is not None else None,
    }


def execute(args):
    """Write files one case at a time; publish the index only after a full run."""
    from cases import CliCase, all_cases

    from importlib import import_module
    from surface import modules

    # dir() includes submodules as they are imported. Keep the import state
    # identical whether profiling is enabled or not.
    for module in modules():
        import_module(module)
    metadata = artifact_metadata(args.cli)
    cases = [case for case in all_cases() if fnmatch.fnmatchcase(case.id, args.select)
             and not any(fnmatch.fnmatchcase(case.id, pattern) for pattern in args.exclude)]
    if len({case.id for case in cases}) != len(cases):
        raise ValueError("Duplicate case IDs")
    if args.cli is None:
        excluded = sum(isinstance(case, CliCase) for case in cases)
        cases = [case for case in cases if not isinstance(case, CliCase)]
        if excluded:
            print(f"Omitted {excluded} CLI cases; supply --cli to include them", file=sys.stderr)
    if not cases:
        raise ValueError(f"No cases match {args.select!r} with exclusions {args.exclude!r}")

    index, messages, timings = {}, {}, {}
    codes, reached, inherited_constructors = {}, set(), []
    if args.coverage:
        from surface import callable_targets

        for name, code, inherited in callable_targets():
            if inherited:
                inherited_constructors.append(name)
            else:
                codes.setdefault(code, []).append(name)

    def trace(frame, event, function):
        if event == "call":
            reached.update(codes.get(frame.f_code, ()))
        elif event == "c_call":
            reached.update(codes.get(function, ()))

    args.out.mkdir(parents=True)
    for case in cases:
        started = time.monotonic()
        try:
            if isinstance(case, CliCase):
                with tempfile.TemporaryDirectory(dir=Path.cwd()) as temp:
                    outputs, error = capture_cli(case, args.cli, Path(temp))
            else:
                if args.coverage and not case.id.startswith("api/"):
                    sys.setprofile(trace)
                try:
                    outputs, error = capture_python(case)
                finally:
                    sys.setprofile(None)
        except Exception as exc:
            exc.add_note(f"Snapshot case: {case.id}")
            raise
        timings[case.id] = time.monotonic() - started
        directory = args.out / case.id
        directory.mkdir(parents=True)
        for kind, data in outputs.items():
            (directory / kind).write_bytes(data)
        index[case.id] = {"outputs": {name: hashlib.sha256(data).hexdigest() for name, data in outputs.items()},
                          "exception": qualified(type(error)) if error is not None else None}
        if error is not None:
            messages[case.id] = str(error)
    (args.out / "metadata.json").write_bytes(encoded(metadata))
    (args.out / "messages.json").write_bytes(encoded(messages))
    (args.out / "timings.json").write_bytes(encoded(timings))
    if args.coverage:
        (args.out / "coverage.json").write_bytes(encoded({
            "called": sorted(reached),
            "uncalled": sorted({name for code, names in codes.items() if code is not None for name in names} - reached),
            "untraceable": sorted(codes.get(None, ())),
            "inherited_constructors": sorted(inherited_constructors),
        }))
    (args.out / "index.json").write_bytes(encoded(index))
    print(f"Captured {len(index)} cases in {args.out}")


def main() -> int:
    """Launch from a blank home with a fresh interpreter, including for local runs."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--backend", choices=("libephemeris",), default="libephemeris")
    parser.add_argument("--python", type=Path, default=Path(sys.executable))
    parser.add_argument("--cli", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--select", default="*")
    parser.add_argument("--exclude", action="append", default=[], help="Exclude a case glob from this capture (repeatable)")
    parser.add_argument("--leb-file", type=Path)
    parser.add_argument("--tzpath", type=Path, help="Use an explicit system TZif fixture directory")
    parser.add_argument("--coverage", action="store_true", help="Trace public Python calls for coverage_report.py")
    parser.add_argument("--worker", action="store_true", help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.worker:
        sys.addaudithook(reject_network)
        execute(args)
        return 0
    if args.out.exists():
        parser.error("--out must be a new directory")
    leb_file = args.leb_file.resolve(strict=True) if args.leb_file else None
    tzpath = args.tzpath.resolve() if args.tzpath is not None else None
    if tzpath is not None and not tzpath.is_dir():
        parser.error(f"--tzpath is not a directory: {tzpath}")
    argv = [str(args.python.absolute()), str(Path(__file__).resolve()), "--worker",
            "--out", str(args.out.resolve()), "--select", args.select]
    for pattern in args.exclude:
        argv.extend(("--exclude", pattern))
    if args.cli is not None:
        argv.extend(("--cli", str(args.cli.resolve(strict=True))))
    if args.coverage:
        argv.append("--coverage")
    with tempfile.TemporaryDirectory(prefix="kerykeion-snapshot-") as temp:
        home = Path(temp)
        env = environment(home, args.backend, leb_file, tzpath)
        return subprocess.run(argv, cwd=home, env=env).returncode


if __name__ == "__main__":
    raise SystemExit(main())
