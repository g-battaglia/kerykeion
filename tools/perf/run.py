#!/usr/bin/env python3
"""Run isolated release-only speed gates; never build or save application values.

Source is admitted against the immutable Git pin before and after execution.
Python workers require equal Python/Pydantic versions. Candidate native code
must expose a false compiled `_build_debug_assertions` flag. CLI/Core binaries
require a local build receipt: {profile: "release", lto: "thin", codegen_units: 1,
artifacts: {"/absolute/path": "sha256"}}. The receipt describes an actual reviewed
build, not an instruction to build. Timings require an otherwise idle machine.

Example: run.py --source-python SOURCE/bin/python --candidate-python DEV/bin/python
--source-root SNAPSHOT --family subject --surface python --idle-confirmed
"""

from __future__ import annotations

import argparse
from contextlib import redirect_stderr, redirect_stdout
import hashlib
import importlib.metadata
import io
import json
import math
import os
from pathlib import Path
import platform
import signal
import statistics
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(Path(__file__).resolve().parent))
PIN = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"
MANIFEST = Path(__file__).with_name("manifest.json")
SAMPLE_TARGET_NS = 100_000_000
BACKENDS = {"libephemeris"}
SOURCE_DRIVER = """import json,sys
sys.path[:0] = [sys.argv[1], sys.argv[1] + '/cli']
from kerykeion_cli import main
raise SystemExit(main(json.loads(sys.argv[2])) or 0)
"""


def digest(path):
    """Hash an admitted executable or module without importing it."""
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def load_manifest(path):
    """Reject incomplete/duplicate identities instead of omitting cases."""
    spec = json.loads(Path(path).read_text())
    if spec.get("schema_version") != 1 or spec.get("source_pin") != PIN:
        raise ValueError("unsupported manifest schema or Source pin")
    rows = spec["cases"]
    backend = spec.get("backend")
    if backend not in BACKENDS:
        raise ValueError("unknown manifest backend")
    method = spec["method"]
    if (method.get("min_repetitions", 0) < 30 or method.get("min_seconds", 0) < 2
            or method.get("max_spread_pct") != 10 or method.get("attempts") != 2
            or method.get("warmup", 0) < 1
            or not math.isfinite(method.get("min_warmup_seconds", 0))
            or method.get("min_warmup_seconds", 0) < 2
            or method.get("cli_wait") != "blocking; isolated worker owns timeout"):
        raise ValueError("manifest weakens the required measurement method")
    if method.get("sample_target_ns") != SAMPLE_TARGET_NS:
        raise ValueError("manifest does not declare the shared sampling window")
    if not rows or len({row["id"] for row in rows}) != len(rows):
        raise ValueError("empty or duplicate manifest cases")
    for row in rows:
        if not all(row.get(key) for key in ("id", "family", "operation", "surfaces", "source_backend")):
            raise ValueError("incomplete manifest case")
        if set(row["surfaces"]) - {"python", "core", "cli"}:
            raise ValueError("unknown measurement surface")
        if row["source_backend"] != backend:
            raise ValueError("all cases must use the manifest backend; substitution is forbidden")
        if not isinstance(row["inputs"], dict):
            raise ValueError("case inputs must be an object")
        targets = row.get("targets")
        if (not isinstance(targets, dict) or set(targets) - set(row["surfaces"])
                or any(isinstance(value, bool) or not isinstance(value, (int, float))
                       or not 1 <= value < float("inf") for value in targets.values())):
            raise ValueError("case targets must declare valid ratios for its surfaces")
    return spec


def select_cases(spec, families=(), cases=(), surfaces=()):
    """Filter exact IDs/families, refusing typos and empty selections."""
    rows = spec["cases"]
    if set(families) - {row["family"] for row in rows} or set(cases) - {row["id"] for row in rows}:
        raise ValueError("unknown family or case filter")
    selected = [row for row in rows if (not families or row["family"] in families)
                and (not cases or row["id"] in cases)
                and (not surfaces or set(row["surfaces"]) & set(surfaces))]
    if not selected:
        raise ValueError("no selected cases")
    return selected


def summarize(samples):
    """Return median and interpolated p10–p90 spread, in nanoseconds/percent."""
    ordered = sorted(samples)
    if not ordered or ordered[0] <= 0:
        raise ValueError("missing or nonpositive timing sample")
    def percentile(fraction):
        """Interpolate a quantile of every positive sample; discard no observation."""
        index = (len(ordered) - 1) * fraction
        low = int(index)
        high = min(low + 1, len(ordered) - 1)
        return ordered[low] + (ordered[high] - ordered[low]) * (index - low)
    median = statistics.median(ordered)
    return {"median_ns": median, "spread_pct": 100 * (percentile(.9) - percentile(.1)) / median}


def warm_process(function, *, calls=3, seconds=2., clock=time.perf_counter_ns):
    """Execute real calls for both minima before calibration or profiling.

    A few nanosecond calls cannot establish a sustained warm process. Every
    surface uses the same minimum duration; no warm call enters the samples.
    """
    if calls < 1 or not math.isfinite(seconds) or seconds < 2:
        raise ValueError("warm-process minima cannot be reduced")
    start, count = clock(), 0
    while count < calls or clock() - start < seconds * 1e9:
        function()
        count += 1
    return {"warmup_calls": count, "warmup_elapsed_ns": clock() - start}


def measure(function, *, repetitions=30, seconds=2., warmup=3, warmup_seconds=2., clock=time.perf_counter_ns):
    """Warm a process, then meet both minimum sample and duration requirements.

    Values remain in the local iteration only; destruction is inside the timed
    call so accumulated results cannot distort memory use or native ownership.
    Calibrated batches avoid clock-quantized zero times and unbounded sample
    lists for very short calls. The statistic is the median per-call batch
    time; every side uses the same sampling method and unchanged spread gate.
    """
    if repetitions < 30 or seconds < 2 or warmup < 1:
        raise ValueError("measurement minima cannot be reduced")
    warmed = warm_process(function, calls=warmup, seconds=warmup_seconds, clock=clock)
    batch = sample_batch(function, clock)
    samples, total = [], 0
    while len(samples) < repetitions or total < seconds * 1e9:
        start = clock()
        for _ in range(batch):
            function()
        elapsed = clock() - start
        if elapsed <= 0:
            raise ValueError("clock did not advance")
        samples.append(elapsed / batch)
        total += elapsed
    return dict(summarize(samples), **warmed, repetitions=len(samples) * batch, elapsed_ns=total,
                sample_count=len(samples), sample_batch_size=batch,
                sample_target_ns=SAMPLE_TARGET_NS,
                sampling="median of normalized real-call batches")


def sample_batch(function, clock):
    """Calibrate 100 ms of real calls, without keeping returned values.

    The shared Python/Core window amortizes short scheduler interruptions and
    clock granularity. It changes neither the duration/sample minima nor the
    spread gate, and every operation in the window is actually executed.
    """
    batch = 1
    while True:
        start = clock()
        for _ in range(batch):
            function()
        elapsed = clock() - start
        if elapsed < 0:
            raise ValueError("clock moved backwards")
        if elapsed >= SAMPLE_TARGET_NS or batch >= 1_048_576:
            return batch
        batch *= 2


def count_native_calls(function, native, warmup=3, warmup_seconds=2., public_configuration_reads=(),
                       clock=time.perf_counter_ns):
    """Observe the same warm-process envelope as timing, without hiding work.

    Initialization runs before the profiler is attached. Every call made by the
    subsequent complete public operation is counted with the ordinary rules.
    """
    from python_calls import NativeCallCounter
    if warmup < 1:
        raise ValueError("native call coverage requires a warm process")
    warmed = warm_process(function, calls=warmup, seconds=warmup_seconds, clock=clock)
    with NativeCallCounter(native, public_configuration_reads=public_configuration_reads) as counter:
        counter.call(function)
    return dict(counter.result(), **warmed)


def admit_binary(binary, receipt):
    """Require the exact binary digest in a reviewed release build receipt."""
    binary = Path(binary).resolve(strict=True)
    if receipt is None:
        raise ValueError("missing release build receipt")
    record = json.loads(Path(receipt).read_text())
    if (record.get("profile") != "release" or record.get("lto") not in ("thin", "fat")
            or record.get("codegen_units") != 1):
        raise ValueError("binary receipt is not the shipping release profile")
    admitted = {str(Path(path).resolve()): value for path, value in record.get("artifacts", {}).items()}
    if admitted.get(str(binary)) != digest(binary):
        raise ValueError("binary is absent from the release receipt or changed")
    return binary


def source_admission(snapshot, repository, include_cli=True):
    """Reuse the existing batch Git-blob admission; never execute Source here."""
    if str(ROOT) not in sys.path:
        sys.path.insert(0, str(ROOT))
    from tools.rust_core.differential import verify_source
    if not (Path(snapshot) / "kerykeion/__init__.py").is_file():
        raise ValueError("missing Source snapshot")
    verify_source(Path(snapshot), Path(repository), include_cli=include_cli)


def identity(candidate):
    """Read runtime versions and actual imported candidate native identity."""
    import kerykeion
    result = {"python": platform.python_version(), "pydantic": importlib.metadata.version("pydantic"),
              "platform": sys.platform, "machine": platform.machine(),
              "package": str(Path(kerykeion.__file__).resolve())}
    from kerykeion.ephemeris_backend.backend import BACKEND_NAME, ephe
    selected = os.environ.get("KERYKEION_BACKEND", "libephemeris")
    if selected not in BACKENDS or BACKEND_NAME != selected:
        raise ValueError("imported backend differs from the requested engine")
    result["backend"] = BACKEND_NAME
    if selected == "libephemeris":
        if ephe.__version__ != "4.0.0":
            raise ValueError("LibEphemeris differs from the pinned SDK version")
        result["backend_version"] = ephe.__version__
        if not candidate:
            import libephemeris._core as backend_native
            result["backend_native"] = str(Path(backend_native.__file__).resolve())
            result["backend_native_sha256"] = digest(backend_native.__file__)
    if candidate:
        from kerykeion import _native
        if getattr(_native, "_build_debug_assertions", None) is not False:
            raise ValueError("candidate native module is not an admitted release build")
        result.update(native=str(Path(_native.__file__).resolve()), native_sha256=digest(_native.__file__),
                      build_debug_assertions=False)
    return result


def matching_runtime(source, candidate):
    """Require the same interpreter, Pydantic and platform before comparing."""
    keys = ("python", "pydantic", "platform", "machine", "backend",
            "backend_version", "leb_data_dir", "leb_tier")
    if any(source.get(key) != candidate.get(key) for key in keys):
        raise ValueError("Source/candidate runtime versions or platform differ")


def isolated_environment(backend="libephemeris",
                         leb_data_dir=Path.home() / ".libephemeris", leb_tier="extended"):
    """Select one real engine on both sides, with the same data and one thread.

    Extended LEB coverage admits the unchanged BCE workload.
    """
    if backend not in BACKENDS:
        raise ValueError("unknown real backend")
    if leb_tier not in {"base", "medium", "extended"}:
        raise ValueError("unknown LibEphemeris tier")
    env = {name: value for name, value in os.environ.items()
           if not name.startswith(("LIBEPHEMERIS_", "KERYKEION_LEB_"))}
    env.update(KERYKEION_BACKEND=backend, PYTHONDONTWRITEBYTECODE="1",
               OMP_NUM_THREADS="1", OPENBLAS_NUM_THREADS="1", MKL_NUM_THREADS="1",
               VECLIB_MAXIMUM_THREADS="1", NUMEXPR_NUM_THREADS="1")
    env.update(KERYKEION_EPHE_PATH=str(leb_data_dir), KERYKEION_LEB_MODE="leb",
               LIBEPHEMERIS_MODE="leb", LIBEPHEMERIS_DATA_DIR=str(leb_data_dir),
               LIBEPHEMERIS_PRECISION=leb_tier, LIBEPHEMERIS_NETWORK_POLICY="sealed")
    for name in ("PYTHONPATH", "PYTHONHOME", "PYTHONSTARTUP", "PYTHONINSPECT"):
        env.pop(name, None)
    return env


def worker_environment(args, backend):
    """Share the exact selected-engine configuration across every surface."""
    return isolated_environment(backend, args.leb_data_dir, args.leb_tier)


def worker(args):
    """Import one admitted side and time one public operation, returning scalars."""
    spec = load_manifest(args.manifest)
    case = select_cases(spec, cases=[args.worker_case])[0]
    if args.side == "source":
        source_admission(args.source_root, args.source_repository)
        sys.path[:0] = [str(args.source_root), str(args.source_root / "cli")]
    elif args.candidate_root:
        sys.path.insert(0, str(args.candidate_root))
    from workloads import build
    with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
        runtime = identity(args.side == "candidate")
        runtime["leb_data_dir"] = str(args.leb_data_dir.resolve(strict=True))
        runtime["leb_tier"] = args.leb_tier
        package = Path(runtime["package"])
        if args.side == "source" and not package.is_relative_to(args.source_root.resolve()):
            raise ValueError("Source imported outside its admitted snapshot")
        if args.side == "candidate" and package.is_relative_to(args.source_root.resolve()):
            raise ValueError("candidate imported Source")
        if case["operation"] == "cli":
            if args.side == "source":
                command = [sys.executable, "-I", "-B", "-c", SOURCE_DRIVER,
                           str(args.source_root), json.dumps(case["inputs"]["argv"])]
            else:
                command = [str(args.candidate_cli), *case["inputs"]["argv"]]
            def function():
                """Execute one startup-inclusive CLI call and reject a nonzero exit."""
                # A POSIX Popen timeout polls with exponential sleeps, rounding
                # short command timings into artificial latency bands. Block
                # on the real process exit; parse_child bounds the whole worker
                # and kills its process group, including a hung CLI descendant.
                child = subprocess.run(command, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                       stderr=subprocess.DEVNULL, check=False)
                if child.returncode:
                    raise RuntimeError("CLI workload returned a nonzero status")
        else:
            function = build(case, spec["defaults"], candidate=args.side == "candidate")
        if args.smoke:
            function()
            result = {"smoke": True}
        elif args.count_calls:
            from kerykeion import _native
            # These operations resolve a declared timezone. Pure rendering,
            # arithmetic and explicit-date techniques receive no exception.
            paths = ("zoneinfo.TZPATH",) if case["operation"] in {
                "subject", "composite", "relocated", "returns", "progressions", "directions",
                "moon_phase", "sun_times", "planetary_hours", "ephemeris"
            } else ()
            result = count_native_calls(function, _native, warmup=spec["method"]["warmup"],
                                        warmup_seconds=spec["method"]["min_warmup_seconds"],
                                        public_configuration_reads=paths)
        else:
            result = measure(function, repetitions=args.min_repetitions, seconds=args.min_seconds,
                             warmup=spec["method"]["warmup"],
                             warmup_seconds=spec["method"]["min_warmup_seconds"])
    if args.side == "source":
        source_admission(args.source_root, args.source_repository)
    return dict(result, case=case["id"], status="ok", identity=runtime)


def worker_response(command, environment, timeout):
    """Read a bounded worker response in memory, without logging its payload.

    Callers choose the fields they retain. Timing receipts must pass through
    ``parse_child``; exact-output comparisons keep application values transient.
    """
    child = subprocess.Popen(command, env=environment, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                             stdin=subprocess.DEVNULL, start_new_session=True)
    try:
        stdout, stderr = child.communicate(timeout=timeout)
    except BaseException:
        # CLI workers may have an application child. Kill the whole owned
        # process group, then reap/drain before another timing can start.
        try:
            os.killpg(child.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        child.communicate()
        raise
    try:
        result = json.loads(stdout)
    except (ValueError, UnicodeDecodeError) as error:
        raise ValueError(f"invalid child scalar response (exit={child.returncode}, stdout_bytes={len(stdout)}, stderr_bytes={len(stderr)})") from error
    if not isinstance(result, dict) or child.returncode or result.get("status") != "ok":
        if not isinstance(result, dict):
            raise ValueError("child response is not an object")
        raise ValueError("child failed: " + str(result.get("error_class", result.get("status"))))
    return result


def parse_child(command, environment, timeout):
    """Retain only admitted scalar measurement fields from a worker response."""
    result = worker_response(command, environment, timeout)
    allowed = {"case", "status", "identity", "repetitions", "elapsed_ns", "median_ns", "spread_pct",
               "build_debug_assertions", "smoke", "sample_count", "sample_batch_size", "sample_target_ns", "sampling",
               "native_entries", "python_calls", "allowed_python_calls",
               "violation_count", "coverage_passed", "coverage", "unobservable", "violations",
               "public_configuration_reads", "public_model_metadata_reads",
               "warmup_calls", "warmup_elapsed_ns"}
    return {key: value for key, value in result.items() if key in allowed}


def child_command(args, case, side, count=False, *, script=None, case_flag="--worker-case"):
    """Pass identical admitted manifest and minima to isolated interpreter workers."""
    interpreter = args.source_python if side == "source" else args.candidate_python
    command = [str(interpreter), "-I", "-B", str(script or Path(__file__).resolve()), case_flag, case["id"],
        "--side", side, "--manifest", str(args.manifest), "--source-root", str(args.source_root),
        "--source-repository", str(args.source_repository), "--min-repetitions", str(args.min_repetitions),
        "--min-seconds", str(args.min_seconds), "--timeout", str(args.timeout)]
    command += ["--leb-data-dir", str(args.leb_data_dir), "--leb-tier", args.leb_tier]
    if args.candidate_root:
        command += ["--candidate-root", str(args.candidate_root)]
    if args.candidate_cli:
        command += ["--candidate-cli", str(args.candidate_cli)]
    if count:
        command.append("--count-calls")
    if args.smoke:
        command.append("--smoke")
    return command


class UnstableTimingError(ValueError):
    """Rejected finite attempts, retained as scalars without accepting a median."""

    def __init__(self, samples):
        """Retain all rejected attempt summaries without accepting one as a timing."""
        super().__init__("unstable timing after all permitted attempts")
        self.samples = samples


def stable_result(function, attempts, max_spread):
    """Repeat an unstable measurement; never retain its fast unstable median."""
    samples = []
    for attempt in range(1, attempts + 1):
        result = function()
        if not all(isinstance(result.get(key), (int, float))
                   and not isinstance(result.get(key), bool)
                   and math.isfinite(result[key]) for key in ("median_ns", "spread_pct")):
            raise ValueError("nonfinite or missing child timing")
        if result["median_ns"] <= 0 or result["spread_pct"] < 0:
            raise ValueError("invalid child timing")
        samples.append({key: result.get(key) for key in (
            "median_ns", "spread_pct", "repetitions", "elapsed_ns",
            "sample_count", "sample_batch_size", "sample_target_ns", "sampling", "warmup_calls", "warmup_elapsed_ns")})
        if result["spread_pct"] <= max_spread:
            return dict(result, attempts=attempt, attempt_samples=samples)
    raise UnstableTimingError(samples)


def compare_case(source, candidate):
    """Return speed ratio; equal timing fails the strict faster-than gate."""
    return {"ratio": source["median_ns"] / candidate["median_ns"],
            "passed": candidate["median_ns"] < source["median_ns"]}


def passing_parity_row(receipt, manifest, case, surface):
    """Find the one passing row for this manifest, operation and surface."""
    label = "Core" if surface == "core" else "Python"
    if receipt.get("manifest_sha256") != digest(manifest):
        raise ValueError(f"{label} parity receipt belongs to another manifest")
    rows = [row for row in receipt.get("rows", [])
            if row.get("case") == case and row.get("surface") == surface]
    if len(rows) != 1 or rows[0].get("passed") is not True:
        raise ValueError(f"case lacks exactly one passing {label} parity row")
    return rows[0]


def require_core_parity(receipt, manifest, case, binary, source):
    """Bind a Core timing row to an exact untimed comparison of the same inputs."""
    row = passing_parity_row(receipt, manifest, case, "core")
    identity = row["candidate_identity"]
    if identity.get("binary") != str(binary) or identity.get("sha256") != digest(binary):
        raise ValueError("Core parity receipt belongs to another binary")
    if row["source_identity"] != source["identity"]:
        raise ValueError("Core parity receipt belongs to another reference runtime")


def require_python_parity(receipt, manifest, case, source):
    """Return the expected installed identity for an admitted Python timing."""
    row = passing_parity_row(receipt, manifest, case, "python")
    if row["source_identity"] != source["identity"]:
        raise ValueError("Python parity receipt belongs to another reference runtime")
    identity = row["candidate_identity"]
    if not identity.get("native") or digest(identity["native"]) != identity.get("native_sha256"):
        raise ValueError("Python parity receipt belongs to another native artifact")
    return identity


def parser():
    """Declare controller/worker options without importing or measuring Kerykeion.

    Repetition counts are per case; measured/warmup durations and timeouts use
    seconds. Artifact, source, backend and data admission belong to execution,
    not argument declaration; parsing alone never establishes qualification.
    """
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--manifest", type=Path, default=MANIFEST)
    p.add_argument("--family", action="append", default=[])
    p.add_argument("--case", action="append", default=[])
    p.add_argument("--surface", action="append", choices=("python", "core", "cli"), default=[])
    p.add_argument("--source-python", type=Path)
    p.add_argument("--candidate-python", type=Path)
    p.add_argument("--source-root", type=Path, required=True)
    p.add_argument("--source-repository", type=Path, default=Path(__file__).resolve().parents[2])
    p.add_argument("--candidate-root", type=Path, help="dev Python source root; omit for an installed wheel")
    p.add_argument("--candidate-cli", type=Path)
    p.add_argument("--core-binary", type=Path)
    p.add_argument("--core-parity", type=Path,
                   help="require passing exact-output rows from this Core parity receipt")
    p.add_argument("--python-parity", type=Path,
                   help="require passing exact-output rows from this installed Python parity receipt")
    p.add_argument("--core-target", type=float,
                   help="require this speed ratio on every selected Core row")
    p.add_argument("--release-receipt", type=Path)
    p.add_argument("--binding-report", type=Path, help="optional facade budget JSON, read once")
    p.add_argument("--calls-report", type=Path, help="optional current python_calls JSON, read once")
    p.add_argument("--leb-data-dir", type=Path, default=Path.home() / ".libephemeris")
    p.add_argument("--leb-tier", choices=("base", "medium", "extended"), default="extended")
    p.add_argument("--min-repetitions", type=int, default=30)
    p.add_argument("--min-seconds", type=float, default=2.)
    p.add_argument("--timeout", type=float, default=900.)
    p.add_argument("--idle-confirmed", action="store_true")
    p.add_argument("--smoke", action="store_true", help="one untimed operation per side; does not establish any speed gate")
    p.add_argument("--output", type=Path, help="new local scalar timing receipt; never application values")
    p.add_argument("--worker-case", help=argparse.SUPPRESS)
    p.add_argument("--side", choices=("source", "candidate"), help=argparse.SUPPRESS)
    p.add_argument("--count-calls", action="store_true", help=argparse.SUPPRESS)
    return p


def run(args):
    """Run every selected gate, continuing after individual failures."""
    spec = load_manifest(args.manifest)
    rows = select_cases(spec, args.family, args.case, args.surface)
    if args.output and args.output.exists():
        raise ValueError("timing output path already exists")
    if not args.idle_confirmed and not args.smoke:
        raise ValueError("timing requires explicit idle-machine confirmation")
    if (args.min_repetitions < 30 or args.min_seconds < 2 or args.timeout <= 0
            or not math.isfinite(args.min_seconds) or not math.isfinite(args.timeout)):
        raise ValueError("invalid or reduced measurement minima")
    if not args.source_python or not args.candidate_python:
        raise ValueError("both isolated interpreter paths are required")
    if args.core_target is not None and (
        not math.isfinite(args.core_target) or args.core_target <= 1 or args.smoke
        or not any("core" in row["surfaces"] for row in rows)
        or (args.surface and "core" not in args.surface)
    ):
        raise ValueError("Core target requires timed Core rows and a finite ratio above one")
    static = json.loads(args.binding_report.read_text())["metrics"] if args.binding_report else {}
    calls = json.loads(args.calls_report.read_text()) if args.calls_report else {}
    core_parity = json.loads(args.core_parity.read_text()) if args.core_parity else None
    python_parity = json.loads(args.python_parity.read_text()) if args.python_parity else None
    runtime_findings = None
    if args.calls_report:
        if calls.get("manifest_sha256") != digest(args.manifest):
            raise ValueError("runtime call report belongs to another manifest")
        expected = {row["id"] for row in rows if "python" in row["surfaces"]
                    and (not args.surface or "python" in args.surface)}
        observed = [row for row in calls.get("rows", []) if row.get("case") in expected]
        if ({row["case"] for row in observed} != expected or len(observed) != len(expected)
                or any(row.get("coverage_passed") is not True
                       or isinstance(row.get("violation_count"), bool)
                       or not isinstance(row.get("violation_count"), int)
                       or row["violation_count"] < 0 for row in observed)):
            raise ValueError("runtime call report lacks selected native coverage")
        if expected:
            for row in observed:
                identity = row.get("identity", {})
                native = identity.get("native")
                if not native or digest(native) != identity.get("native_sha256"):
                    raise ValueError("runtime call report belongs to another native artifact")
            runtime_findings = sum(row["violation_count"] for row in observed)
    source_admission(args.source_root, args.source_repository)
    results = []
    for row in rows:
        surfaces = [surface for surface in row["surfaces"] if not args.surface or surface in args.surface]
        source = None
        source_failure = None
        for surface in surfaces:
            phase = "source"
            try:
                def invoke(side):
                    """Run one bounded isolated Python/CLI attempt on its selected backend."""
                    return parse_child(child_command(args, row, side),
                        worker_environment(args, row["source_backend"]), args.timeout)
                if source is None:
                    if source_failure is not None:
                        raise source_failure
                    try:
                        source = invoke("source") if args.smoke else stable_result(lambda: invoke("source"),
                            spec["method"]["attempts"], spec["method"]["max_spread_pct"])
                    except Exception as error:
                        source_failure = error
                        raise
                phase = "candidate:" + surface
                if surface == "core":
                    binary = admit_binary(args.core_binary, args.release_receipt)
                    if core_parity is not None:
                        phase = "core_parity"
                        require_core_parity(core_parity, args.manifest, row["id"], binary, source)
                        phase = "candidate:core"
                    command = [str(binary), "--case", row["id"], "--manifest", str(args.manifest),
                               "--min-repetitions", str(args.min_repetitions), "--min-seconds", str(args.min_seconds)]
                    if args.smoke:
                        command.append("--smoke")
                    def core():
                        """Run the admitted native Core workload with unchanged timing options."""
                        return parse_child(command, worker_environment(args, row["source_backend"]), args.timeout)
                    candidate = core() if args.smoke else stable_result(core,
                        spec["method"]["attempts"], spec["method"]["max_spread_pct"])
                    if candidate.get("build_debug_assertions") is not False:
                        raise ValueError("Core executable is not an admitted release build")
                else:
                    if surface == "cli":
                        admit_binary(args.candidate_cli, args.release_receipt)
                    expected_python = None
                    if surface == "python" and python_parity is not None:
                        phase = "python_parity"
                        expected_python = require_python_parity(
                            python_parity, args.manifest, row["id"], source)
                        phase = "candidate:python"
                    candidate = invoke("candidate") if args.smoke else stable_result(lambda: invoke("candidate"),
                        spec["method"]["attempts"], spec["method"]["max_spread_pct"])
                    matching_runtime(source["identity"], candidate["identity"])
                    if expected_python is not None and expected_python != candidate["identity"]:
                        phase = "python_parity"
                        raise ValueError("timed Python worker used another candidate runtime")
                if args.smoke:
                    item = {"case": row["id"], "surface": surface, "passed": True, "status": "untimed_smoke"}
                    print(f"{row['id']} {surface}: smoke PASS", file=sys.stderr)
                    results.append(item)
                    continue
                for measured in (source, candidate):
                    if measured.get("sample_target_ns") != spec["method"]["sample_target_ns"]:
                        raise ValueError("child used a different sampling window")
                    if measured.get("repetitions", 0) < args.min_repetitions or measured.get("elapsed_ns", 0) < args.min_seconds * 1e9:
                        raise ValueError("child did not meet measurement minima")
                    if (measured.get("warmup_calls", 0) < spec["method"]["warmup"]
                            or measured.get("warmup_elapsed_ns", 0) < spec["method"]["min_warmup_seconds"] * 1e9):
                        raise ValueError("child did not meet warm-process minima")
                item = dict(case=row["id"], surface=surface, source=source, candidate=candidate,
                            **compare_case(source, candidate))
                item["target_ratio"] = (
                    args.core_target if surface == "core" and args.core_target is not None
                    else row["targets"].get(surface, 1.)
                )
                item["target_met"] = item["ratio"] >= item["target_ratio"]
                print(f"{row['id']} {surface}: source={source['median_ns']:.0f}ns candidate={candidate['median_ns']:.0f}ns "
                      f"spread={source['spread_pct']:.2f}/{candidate['spread_pct']:.2f}% ratio={item['ratio']:.3f} "
                      f"{'PASS' if item['passed'] else 'FAIL'}", file=sys.stderr)
            except Exception as error:
                item = {"case": row["id"], "surface": surface, "passed": False,
                        "status": "setup_or_measurement_error", "error_class": type(error).__name__,
                        "failed_side": phase,
                        "reason": str(error) if isinstance(error, ValueError) else "operation failed"}
                if isinstance(error, UnstableTimingError):
                    item["rejected_attempts"] = error.samples
                print(f"{row['id']} {surface}: FAIL {item['reason']}", file=sys.stderr)
            results.append(item)
    source_admission(args.source_root, args.source_repository)
    report = {"schema_version": 1, "source_pin": PIN, "manifest_sha256": digest(args.manifest),
              "runner_sha256": digest(Path(__file__)), "method": spec["method"],
              "selected_cases": len(rows), "speed_gate_failures": None if args.smoke else len({item["case"] for item in results if not item["passed"]}),
              "failed_surface_measurements": None if args.smoke else sum(not item["passed"] for item in results),
              "smoke_failures": sum(not item["passed"] for item in results) if args.smoke else None,
              "rows": results}
    report["metrics"] = {"static_binding_findings": static.get("static_binding_findings"),
        "runtime_binding_findings": runtime_findings,
        "speed_gate_failures": report["speed_gate_failures"],
        "host_generic_core_modules": static.get("host_generic_core_modules")}
    if args.core_target is not None:
        report["core_target"] = args.core_target
        report["core_target_failures"] = sum(
            row["surface"] == "core" and row.get("target_met") is not True for row in results
        )
    if args.core_parity:
        report["core_parity_sha256"] = digest(args.core_parity)
    if args.python_parity:
        report["python_parity_sha256"] = digest(args.python_parity)
    if args.output:
        with args.output.open("x") as output:
            json.dump(report, output, indent=2)
            output.write("\n")
    return report


def main():
    """Dispatch one worker or report a finite controller run using exit-status gates.

    Setup failures remain structured errors, not successful empty measurements.
    Numerical outputs are never included in the controller's timing report.
    """
    args = parser().parse_args()
    try:
        if args.worker_case:
            result = worker(args)
            print(json.dumps(result))
            return 0
        report = run(args)
        print(json.dumps({key: value for key, value in report.items() if key != "rows"}))
        return int(bool(report["speed_gate_failures"] or report["smoke_failures"]
                        or report.get("core_target_failures")))
    except Exception as error:
        print(json.dumps({"status": "error", "error_class": type(error).__name__}))
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
