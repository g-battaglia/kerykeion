"""Application-only subprocess comparison over bounded declarative manifests.

Search cases must install the same synthetic ephe provider on both sides.
Astronomical values from LibEphemeris and Swiss are never compared here. Public
models/errors/effects/call order stay in memory; saved proofs contain case IDs,
pass/fail and mismatch field names only. Numerical gates use direct Swiss.
"""

import argparse
import hashlib
import importlib
import io
import json
import logging
import os
import subprocess
import sys
import tempfile
import time
import warnings
from concurrent.futures import ThreadPoolExecutor, as_completed
from contextlib import ExitStack
from datetime import datetime, timedelta
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
PIN = "6ed3438f9ac9bb5b3bef1d3e1386923b3caef292"
ORACLE = ROOT / "target/oracle/6.1.1"


def resolve(name):
    """Resolve a declared public path without evaluating arbitrary source text."""
    parts = name.split(".")
    for split in range(len(parts), 0, -1):
        try:
            value = importlib.import_module(".".join(parts[:split]))
        except ModuleNotFoundError as error:
            if not (
                ".".join(parts[:split]) == error.name
                or ".".join(parts[:split]).startswith(error.name + ".")
            ):
                raise
            continue
        for part in parts[split:]:
            value = getattr(value, part)
        return value
    raise ImportError(name)


def materialize(value):
    """Construct manual canonical models and ordinary arguments from a manifest.

    Model construction deliberately bypasses astronomy. Field mutation remains
    visible to public factories; no generated subject or scientific vector is
    needed to exercise civil timelines.
    """
    if isinstance(value, dict):
        if "$datetime" in value:
            return datetime.fromisoformat(value["$datetime"])
        if "$model" in value:
            return resolve(value["$model"]).model_construct(
                **materialize(value["fields"])
            )
        return {k: materialize(v) for k, v in value.items()}
    if isinstance(value, list):
        return [materialize(v) for v in value]
    return value


def canonical(value):
    """Preserve nested canonical model classes, field order and null values."""
    if hasattr(type(value), "model_fields"):
        return {
            "type": type(value).__module__ + "." + type(value).__qualname__,
            "fields": {
                key: canonical(getattr(value, key)) for key in type(value).model_fields
            },
        }
    if isinstance(value, dict):
        return {k: canonical(v) for k, v in value.items()}
    if isinstance(value, (tuple, list)):
        return [canonical(v) for v in value]
    return value


def exception(error, seen=()):
    """Preserve error classes/messages, cause/context graph, notes and suppression.

    Caller exception graphs can cycle; stable traversal positions express those
    cycles without persisting process-specific object addresses.
    """
    if id(error) in seen:
        return {"cycle": seen.index(id(error))}
    seen = (*seen, id(error))
    return {
        "type": type(error).__module__ + "." + type(error).__qualname__,
        "message": str(error),
        "notes": getattr(error, "__notes__", []),
        "cause": exception(error.__cause__, seen)
        if error.__cause__ is not None
        else None,
        "context": exception(error.__context__, seen)
        if error.__context__ is not None
        else None,
        "suppress_context": error.__suppress_context__,
    }


class SyntheticEphe:
    """Deterministic, nonastronomical longitude/clock and observable patch script.

    Longitude is a triangular seam excursion: forward, retrograde, forward in
    six days at one degree/day. Both sides own fresh call counters. The provider
    implements tuple calc_ut and synthetic calendar operations; no real
    ephemeris is evaluated.
    """

    def __init__(self, namespace, recipe):
        self.namespace, self.recipe = namespace, recipe
        self.calls, self.count = [], 0
        self.base = recipe.get("base_jd", 2451544.5)

    def longitude(self, jd):
        """Synthetic decimal degrees at JD: crossings at offsets1,3,5 days."""
        x = jd - self.base
        raw = 359 + (x if x <= 2 else 4 - x if x <= 4 else x - 4)
        return raw % 360.0

    def calc_ut(self, *args, **kwargs):
        """Return a source-compatible tuple or execute a declared failure/patch."""
        self.count += 1
        self.calls.append(["calc_ut", list(args), kwargs])
        if self.recipe.get("replace_after") == self.count:
            self.namespace.calc_ut = self.replacement
        return self.result(args)

    def replacement(self, *args, **kwargs):
        """Distinct replacement callable observed after the declared sample."""
        self.calls.append(["replacement_calc_ut", list(args), kwargs])
        return self.result(args)

    def result(self, args):
        """Produce tuple words/flags; malformed/errors test application admission."""
        failure = self.recipe.get("failure")
        if failure == "value_error":
            raise ValueError("synthetic position failure")
        if failure == "malformed":
            return ((), 2)
        if failure == "bad_longitude":
            return (("synthetic-bad-longitude", 0, 1, 0, 0, 0), 2)
        return (
            (self.longitude(args[0]), 0.0, 1.0, 1.0, 0.0, 0.0),
            args[2] if len(args) > 2 else 2,
        )

    def julday(self, *args, **kwargs):
        """Uniform synthetic civil calendar; observes application call order."""
        self.calls.append(["julday", list(args), kwargs])
        year, month, day, hour, _calendar = args
        return year * 360.0 + (month - 1) * 30.0 + day - 1 + hour / 24.0

    def revjul(self, *args, **kwargs):
        """Synthetic Gregorian clock; no astronomy library or backend is called."""
        self.calls.append(["revjul", list(args), kwargs])
        if self.recipe.get("calendar") == "uniform360":
            days, fraction = divmod(args[0], 1.0)
            year, day_of_year = divmod(int(days), 360)
            month, day = divmod(day_of_year, 30)
            return year, month + 1, day + 1, fraction * 24.0
        date = datetime(2000, 1, 1) + timedelta(days=args[0] - 2451544.5)
        hour = (
            date.hour
            + date.minute / 60
            + date.second / 3600
            + date.microsecond / 3_600_000_000
        )
        return date.year, date.month, date.day, hour


def execute(case, search):
    """Execute one case with fresh provider/effect capture and restore all patches.

    An unprovided search fails setup before the public call; it can never fall
    through to source astronomy. Public errors form comparable result envelopes.
    """
    if search and "synthetic_ephe" not in case:
        raise ValueError(
            "search comparisons require a deterministic synthetic_ephe provider"
        )
    logs = []

    class Capture(logging.Handler):
        def emit(self, record):
            logs.append([record.name, record.levelname, record.getMessage()])

    handler = Capture()
    logger = logging.getLogger()
    logger.addHandler(handler)
    try:
        with ExitStack() as stack, warnings.catch_warnings(record=True) as records:
            warnings.simplefilter("always")
            provider = None
            if search or "synthetic_calendar" in case:
                namespace = resolve("kerykeion.ephemeris_backend.backend.ephe")
                recipe = (
                    case["synthetic_ephe"] if search else case["synthetic_calendar"]
                )
                provider = SyntheticEphe(namespace, recipe)
                if search:
                    stack.enter_context(
                        patch.object(namespace, "calc_ut", provider.calc_ut)
                    )
                else:
                    stack.enter_context(
                        patch.object(namespace, "julday", provider.julday)
                    )
                stack.enter_context(patch.object(namespace, "revjul", provider.revjul))
                # Shared helper module observes the same namespace object.
            for declared in case.get("patches", []):
                stack.enter_context(
                    patch(
                        declared["target"],
                        return_value=materialize(declared["return_value"]),
                    )
                )
            args = materialize(case.get("args", []))
            kwargs = materialize(case.get("kwargs", {}))
            try:
                output = resolve(case["call"])(*args, **kwargs)
                outcome = {"result": canonical(output), "exception": None}
            except Exception as error:  # noqa: BLE001 - public exception envelope is the comparison contract
                outcome = {"result": None, "exception": exception(error)}
            outcome.update(
                warnings=[
                    [
                        type(w.message).__module__ + "." + type(w.message).__qualname__,
                        str(w.message),
                    ]
                    for w in records
                ],
                logs=logs,
                calls=provider.calls if provider else [],
            )
            return outcome
    finally:
        logger.removeHandler(handler)


def standalone_cli_binary(repository_root):
    """Admit an explicit standalone CLI file before test environment changes.

    With neither override, return the unchanged developer debug path without
    admission. If either override is present, require both an absolute regular
    non-symlink file and its full SHA-256, then read and verify its bytes. This
    performs no execution, PATH lookup or fallback after an override error.
    Callers retain the admitted path before fixture callbacks can clear or
    replace environment entries. Missing inputs, malformed digests, unreadable
    files and identity mismatches raise ValueError; no SDK or data is loaded.
    """
    selected = os.environ.get("KERYKEION_TEST_CLI_BINARY")
    expected = os.environ.get("KERYKEION_TEST_CLI_SHA256")
    if selected is None and expected is None:
        return Path(repository_root) / "target/debug/kerykeion"
    if not selected or not expected:
        raise ValueError("standalone CLI path and SHA-256 overrides are both required")
    binary = Path(selected)
    if not binary.is_absolute():
        raise ValueError("standalone CLI override must be an absolute path")
    if len(expected) != 64 or any(character not in "0123456789abcdef" for character in expected):
        raise ValueError("standalone CLI override requires a full lowercase SHA-256")
    try:
        if binary.is_symlink() or not binary.is_file():
            raise ValueError("standalone CLI override must be a regular non-symlink file")
        actual = hashlib.sha256(binary.read_bytes()).hexdigest()
    except OSError as error:
        raise ValueError("standalone CLI override is unreadable") from error
    if actual != expected:
        raise ValueError("standalone CLI override SHA-256 mismatch")
    return binary


def verify_source(snapshot, repository, *, include_cli=False, revision=None):
    """Verify every oracle Python file against the immutable pin before import.

    The current pin applies unless a historical probe names its own revision.
    The library is always checked; CLI probes additionally check every CLI
    Python file in the same two Git operations before importing either package.
    This integrity gate concerns oracle code, not mutable implementation bytes
    or ephemeris data hashes. Never writes into the source checkout.
    """
    tree = subprocess.check_output(
        [
            "git",
            "-C",
            str(repository),
            "ls-tree",
            "-rz",
            PIN if revision is None else revision,
            "--",
            "kerykeion",
            *(["cli/kerykeion_cli"] if include_cli else []),
        ]
    )
    files = []
    for entry in tree.split(b"\0"):
        if not entry:
            continue
        metadata, name = entry.split(b"\t", 1)
        if name.endswith(b".py"):
            _mode, kind, oid = metadata.split()
            if kind != b"blob":
                raise ValueError("invalid oracle Git entry: " + os.fsdecode(name))
            files.append((oid, os.fsdecode(name)))
    if not files:
        return
    # Object IDs avoid quoting/path ambiguity; framing uses byte sizes rather
    # than line splitting because Python source can contain arbitrary newlines.
    objects = subprocess.run(
        ["git", "-C", str(repository), "cat-file", "--batch"],
        input=b"".join(oid + b"\n" for oid, _name in files),
        capture_output=True,
        check=True,
    ).stdout
    stream = io.BytesIO(objects)
    for oid, name in files:
        header = stream.readline().split()
        if len(header) != 3 or header[:2] != [oid, b"blob"]:
            raise ValueError("invalid oracle Git object stream: " + name)
        size = int(header[2])
        if size < 0:
            raise ValueError("invalid oracle Git object size: " + name)
        expected = stream.read(size)
        if len(expected) != size or stream.read(1) != b"\n":
            raise ValueError("truncated oracle Git object stream: " + name)
        if (snapshot / name).read_bytes() != expected:
            raise ValueError("oracle code drift: " + name)
    if stream.read(1):
        raise ValueError("unexpected trailing oracle Git object data")


def compare(left, right):
    """Compare envelope components exactly; report names without result payloads."""
    return [
        name
        for name in ("result", "exception", "warnings", "logs", "calls")
        if left[name] != right[name]
    ]


def run_children(commands, env, parallel):
    """Capture isolated children, with concurrent pipes and complete failure cleanup.

    Parallel children must have reviewed independent resources. Both pipes are
    drained concurrently; errors retain their original exit/stdout/stderr in
    memory. Any failure or interruption kills and drains unfinished siblings.
    Each child receives an empty working directory and bytecode namespace with
    hash seed zero. These stay live until communication and failure cleanup
    finish; the caller's working directory and environment are not modified.
    No child envelope is written to disk by this helper.
    """
    with ExitStack() as children:
        def child_options():
            work = Path(children.enter_context(
                tempfile.TemporaryDirectory(prefix="kerykeion-differential-")
            )).resolve()
            cwd = work / "cwd"
            cwd.mkdir()
            return {
                "cwd": cwd,
                "env": dict(env, PYTHONDONTWRITEBYTECODE="1", PYTHONHASHSEED="0",
                            PYTHONPYCACHEPREFIX=str(work / "cache")),
            }

        if not parallel:
            return {
                name: subprocess.run(
                    command,
                    text=True,
                    capture_output=True,
                    check=True,
                    **child_options(),
                ).stdout
                for name, command in commands.items()
            }
        processes = {}
        pending = {}
        with ThreadPoolExecutor(max_workers=2) as pool:
            try:
                for name, command in commands.items():
                    processes[name] = subprocess.Popen(
                        command,
                        text=True,
                        stdout=subprocess.PIPE,
                        stderr=subprocess.PIPE,
                        **child_options(),
                    )
                for name, child in processes.items():
                    pending[pool.submit(child.communicate)] = name
                outputs = {}
                for future in as_completed(pending):
                    name = pending[future]
                    stdout, stderr = future.result()
                    child = processes[name]
                    if child.returncode:
                        raise subprocess.CalledProcessError(
                            child.returncode, commands[name], output=stdout, stderr=stderr
                        )
                    outputs[name] = stdout
                return outputs
            except BaseException:
                for child in processes.values():
                    if child.poll() is None:
                        try:
                            child.kill()
                        except ProcessLookupError:
                            pass  # The child completed between poll and kill.
                # Drain processes even if spawning the second child failed before
                # communication futures existed. Executor shutdown joins readers.
                for name, child in processes.items():
                    if name not in pending.values():
                        child.communicate()
                raise


def execution_mode(spec, parallel=None):
    """Require explicit resource independence before overlapping isolated children.

    Unmarked manifests stay sequential. A false override supports equivalent
    sequential proof without weakening the reviewed boolean admission rule.
    """
    independent = spec.get("independent_processes", False)
    if type(independent) is not bool:
        raise ValueError("independent_processes must be a boolean")
    if parallel is not None and type(parallel) is not bool:
        raise ValueError("parallel override must be a boolean or None")
    if parallel and not independent:
        raise ValueError("parallel execution requires independent_processes")
    return False if parallel is None else parallel


def manifest_observations(
    manifest,
    source_python,
    source_root,
    candidate_python,
    repository,
    *,
    parallel=None,
    timings=None,
):
    """Return matched source and candidate envelopes in memory for contract tests.

    Unmarked manifests remain sequential. A false parallel override forces
    sequential execution for equivalence checks. Optional timing metadata stores
    only mode and elapsed wall seconds, never source/candidate result values.
    """
    spec = json.loads(manifest.read_text())
    parallel = execution_mode(spec, parallel)
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
    env.pop("PYTHONPATH", None)
    script = str(Path(__file__).resolve())
    commands = {
        "source": [
            str(source_python),
            "-B",
            script,
            "--child",
            str(manifest),
            "--source-root",
            str(source_root),
            "--reference-repo",
            str(repository),
        ],
        "candidate": [str(candidate_python), "-B", script, "--child", str(manifest)],
    }
    started = time.monotonic()
    try:
        output = run_children(commands, env, parallel)
    finally:
        if timings is not None:
            timings.update(
                mode="parallel" if parallel else "sequential",
                elapsed_seconds=time.monotonic() - started,
            )
    left, right = json.loads(output["source"]), json.loads(output["candidate"])
    if set(left) != set(right):
        raise ValueError("source/candidate case identity mismatch")
    return left, right


def run_manifest(
    manifest,
    source_python,
    source_root,
    candidate_python,
    repository,
    *,
    parallel=None,
    timings=None,
):
    """Compare every envelope strictly and retain only case IDs and mismatch names."""
    left, right = manifest_observations(
        manifest, source_python, source_root, candidate_python, repository,
        parallel=parallel, timings=timings,
    )
    return [
        {
            "id": name,
            "passed": not (diff := compare(left[name], right[name])),
            "mismatches": diff,
        }
        for name in left
    ]


def main():
    """Run a child in memory or save only bounded case outcomes in the parent.

    Child setup selects and verifies Source when requested, loads the manifest,
    then imports the full selected package before per-operation effect capture.
    Startup diagnostics belong to the separate import-contract checks; original
    operation envelopes, synthetic providers and exact comparison stay intact.
    """
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--child", type=Path)
    p.add_argument("--manifest", type=Path)
    p.add_argument("--source-root", type=Path)
    p.add_argument(
        "--reference-repo", type=Path,
        default=Path(os.environ.get("KERYKEION_SOURCE_REPOSITORY", ROOT.parent / "kerykeion")),
    )
    p.add_argument("--source-python", type=Path)
    p.add_argument("--candidate-python", type=Path)
    p.add_argument("--output", type=Path)
    p.add_argument(
        "--sequential",
        action="store_true",
        help="force sequential execution of an independent manifest",
    )
    args = p.parse_args()
    if args.child:
        if args.source_root:
            verify_source(args.source_root, args.reference_repo)
            sys.path.insert(0, str(args.source_root))
        spec = json.loads(args.child.read_text())
        # Bootstrap the selected full package before per-operation capture.
        # Startup diagnostics have their own import-contract coverage.
        resolve("kerykeion")
        print(
            json.dumps(
                {case["id"]: execute(case, spec["search"]) for case in spec["cases"]}
            )
        )
        return 0
    if args.source_root is None:
        args.source_root = Path(os.environ.get("KERYKEION_SOURCE_ROOT", ORACLE / "source"))
    if args.source_python is None:
        interpreter = "Scripts/python.exe" if sys.platform == "win32" else "bin/python"
        args.source_python = Path(os.environ.get("KERYKEION_SOURCE_PYTHON", ORACLE / "venv" / interpreter))
    for required in ("manifest", "candidate_python"):
        if getattr(args, required) is None:
            p.error("--" + required.replace("_", "-") + " is required")
    execution = {}
    result = run_manifest(
        args.manifest.resolve(),
        args.source_python.absolute(),
        args.source_root.resolve(),
        args.candidate_python.absolute(),
        args.reference_repo,
        parallel=False if args.sequential else None,
        timings=execution,
    )
    proof = {
        "manifest": str(args.manifest),
        "source_pin": PIN,
        "application_only": True,
        "execution": execution,
        "rows": result,
        "passed": sum(r["passed"] for r in result),
        "failed": sum(not r["passed"] for r in result),
    }
    if args.output:
        args.output.write_text(json.dumps(proof, indent=2) + "\n")
    print(json.dumps(proof))
    return int(bool(proof["failed"]))


if __name__ == "__main__":
    raise SystemExit(main())
