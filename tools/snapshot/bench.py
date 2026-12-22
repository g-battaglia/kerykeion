"""Measure the same release workloads on two revisions, not against upstream.

Usage: python tools/snapshot/bench.py capture --idle-confirmed --revision SHA \
    --python .venv/bin/python --core target/release/examples/perf_core \
    --cli target/release/kerykeion --leb-data-dir PATH --out target/bench.json
Usage: python tools/snapshot/bench.py compare BASELINE CANDIDATE
"""

import argparse
from contextlib import redirect_stderr, redirect_stdout
from functools import partial
from importlib.metadata import version
import io
import json
import math
import platform
import subprocess
import sys
import tempfile
from pathlib import Path


# Workers use isolated Python (-I), so the repository is not on sys.path.
sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from tools.perf import run as perf

ROOT = perf.ROOT


# Reuse the regular performance workloads, but run only the candidate side.
# The upstream parity runner requires a pinned Python installation on the
# other side; it cannot compare two native revisions.
CASES = (
    "subject.modern", "subject.polar", "subject.sidereal", "chart_data.natal", "chart_data.synastry",
    "aspects.natal", "svg.natal_classic", "svg.synastry", "cli.natal_json", "cli.natal_svg", "cli.natal_report",
)


def worker(args):
    """Time one public Python call or one CLI launch in an isolated process."""
    from workloads import build

    spec = perf.load_manifest(perf.MANIFEST)
    case = perf.select_cases(spec, cases=[args.case])[0]
    # Product diagnostics belong to the snapshot, not the scalar timing receipt.
    with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
        from kerykeion import BACKEND_NAME, _native
        from kerykeion.ephemeris_backend import ephe

        if BACKEND_NAME != case["source_backend"] or _native._build_debug_assertions is not False:
            raise ValueError("Benchmark requires a release extension and the selected engine")
        if case["operation"] == "cli":
            command = [str(args.cli), *case["inputs"]["argv"]]

            def operation():
                subprocess.run(command, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                               stderr=subprocess.DEVNULL, check=True)
        else:
            operation = build(case, spec["defaults"], candidate=True)
        if args.smoke:
            operation()
            row = {"smoke": True}
        else:
            row = perf.measure(operation, warmup=spec["method"]["warmup"],
                               warmup_seconds=spec["method"]["min_warmup_seconds"])
    row.update(status="ok", identity={
        "python": platform.python_version(), "pydantic": version("pydantic"),
        "backend": BACKEND_NAME, "backend_version": ephe.__version__, "native_sha256": perf.digest(_native.__file__),
    })
    print(json.dumps(row))
    return 0


def measure(args, case, surface, environment, options):
    """Use the production sampling minima and refuse debug Core binaries."""
    if surface == "core":
        command = [str(args.core), "--case", case["id"], "--manifest", str(perf.MANIFEST)]
    else:
        command = [str(args.python.absolute()), "-I", str(Path(__file__).resolve()), "worker",
                   "--case", case["id"], "--cli", str(args.cli)]
    result = perf.parse_child(command, environment, options.timeout)
    if surface == "core" and result.get("build_debug_assertions") is not False:
        raise ValueError(f"Expected a release Core build for {case['id']}")
    result["runtime"] = result.pop("identity", {})
    return result


def check_samples(row, method):
    """Count independent batches, not just calls inside the batches."""
    for field in ("sample_count", "sample_target_ns", "elapsed_ns", "warmup_calls", "warmup_elapsed_ns"):
        if type(row.get(field)) is not int:
            raise ValueError(f"Missing or invalid benchmark field: {field}")
    if (row["sample_count"] < method["min_repetitions"]
            or row["sample_target_ns"] != method["sample_target_ns"]
            or row["elapsed_ns"] < method["min_seconds"] * 1e9
            or row["warmup_calls"] < method["warmup"]
            or row["warmup_elapsed_ns"] < method["min_warmup_seconds"] * 1e9):
        raise ValueError("Insufficient benchmark warmup or sampling")


def capture_row(operation, method):
    """Retain rejected attempts, but never offer an unstable median for comparison."""
    def checked():
        row = operation()
        check_samples(row, method)
        return row

    try:
        return perf.stable_result(checked, method["attempts"], method["max_spread_pct"])
    except perf.UnstableTimingError as error:
        return {"status": "unstable", "attempt_samples": error.samples}


def capture(args) -> int:
    """Store measured scalars and enough identity to compare like-for-like runs."""
    if args.out.exists():
        raise ValueError(f"Receipt already exists: {args.out}")
    spec = perf.load_manifest(perf.MANIFEST)
    cases = perf.select_cases(spec, cases=CASES)
    args.core = args.core.resolve(strict=True)
    args.cli = args.cli.resolve(strict=True)
    args.leb_data_dir = args.leb_data_dir.resolve(strict=True)
    receipt = {"revision": args.revision, "core_sha256": perf.digest(args.core), "cli_sha256": perf.digest(args.cli),
               "platform": {"system": platform.system(), "release": platform.release(), "machine": platform.machine()},
               "manifest_sha256": perf.digest(perf.MANIFEST), "leb_tier": args.leb_tier,
               "workloads_sha256": perf.digest(ROOT / "tools/perf/workloads.py"),
               "leb_data_dir": str(args.leb_data_dir), "rows": {}}
    unstable = False
    with tempfile.TemporaryDirectory(prefix="kerykeion-bench-") as temp:
        home = Path(temp)
        options = perf.parser().parse_args([
            "--source-root", str(home), "--leb-data-dir", str(args.leb_data_dir), "--leb-tier", args.leb_tier,
        ])
        for case in cases:
            if case["source_backend"] != "libephemeris":
                raise ValueError(f"Expected a LibEphemeris workload for {case['id']}")
            env = perf.worker_environment(options, case["source_backend"])
            env.update(HOME=str(home), USERPROFILE=str(home), XDG_CONFIG_HOME=str(home / "config"), TZ="UTC")
            for surface in case["surfaces"]:
                key = f"{surface}/{case['id']}"
                operation = partial(measure, args, case, surface, env, options)
                row = capture_row(operation, spec["method"])
                receipt["rows"][key] = row
                if row["status"] == "unstable":
                    unstable = True
                    print(f"{key}: unstable; no accepted timing", flush=True)
                else:
                    print(f"{key}: {row['median_ns']:.0f} ns (spread {row['spread_pct']:.2f}%)", flush=True)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    with args.out.open("x", encoding="utf-8") as output:
        json.dump(receipt, output, indent=2)
        output.write("\n")
    return int(unstable)


def compare(args) -> int:
    """Flag a slowdown over 5% for repeated paired investigation, not acceptance."""
    old, new = (json.loads(path.read_bytes()) for path in (args.baseline, args.candidate))
    for key in ("manifest_sha256", "workloads_sha256", "platform", "leb_tier", "leb_data_dir"):
        if key not in old or key not in new or old[key] != new[key]:
            raise ValueError(f"Receipts do not have matching {key}")
    if not old["rows"] or old["rows"].keys() != new["rows"].keys():
        raise ValueError("Receipts do not contain the same workloads")
    method = perf.load_manifest(perf.MANIFEST)["method"]
    failures = 0
    for key, row in old["rows"].items():
        candidate_row = new["rows"][key]
        for sample in (row, candidate_row):
            if sample.get("status") != "ok" or not 0 <= sample["spread_pct"] <= method["max_spread_pct"]:
                raise ValueError(f"No stable timing for {key}")
            check_samples(sample, method)
        # We expect the native package to be rebuilt; the runtime that
        # executes it and the selected SDK must be held constant.
        comparable = ("python", "pydantic", "backend", "backend_version")
        if any(row["runtime"].get(field) != candidate_row["runtime"].get(field) for field in comparable):
            raise ValueError(f"Receipts do not have matching runtime configuration for {key}")
        before, after = row["median_ns"], candidate_row["median_ns"]
        if not all(math.isfinite(value) and value > 0 for value in (before, after)):
            raise ValueError(f"Invalid median in receipts for {key}")
        ratio = after / before
        failures += ratio > 1.05
        print(f"{key}: {ratio - 1:+.2%}")
    return int(failures != 0)


def main() -> int:
    """Select baseline capture or candidate comparison."""
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    recording = commands.add_parser("capture")
    recording.add_argument("--idle-confirmed", action="store_true", required=True)
    recording.add_argument("--revision", required=True, help="Source revision of all timed release artifacts")
    recording.add_argument("--python", type=Path, default=Path(sys.executable))
    recording.add_argument("--core", type=Path, required=True)
    recording.add_argument("--cli", type=Path, required=True)
    recording.add_argument("--leb-data-dir", type=Path, required=True)
    recording.add_argument("--leb-tier", choices=("base", "medium", "extended"), default="base")
    recording.add_argument("--out", type=Path, required=True)
    comparison = commands.add_parser("compare")
    comparison.add_argument("baseline", type=Path)
    comparison.add_argument("candidate", type=Path)
    measurement = commands.add_parser("worker", help=argparse.SUPPRESS)
    measurement.add_argument("--case", required=True, choices=CASES)
    measurement.add_argument("--cli", required=True, type=Path)
    measurement.add_argument("--smoke", action="store_true", help="Test the workload without taking timings")
    args = parser.parse_args()
    return {"capture": capture, "compare": compare, "worker": worker}[args.command](args)


if __name__ == "__main__":
    raise SystemExit(main())
