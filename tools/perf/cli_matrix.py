#!/usr/bin/env python3
"""Compare broad offline Python/Rust CLI workloads, including process startup.

Run --phase preflight first, then --phase timing with that exact --preflight
receipt. Output values never enter receipts. Failed/mismatched workloads remain
visible but cannot receive an accepted speedup. No build or SDK update occurs.
The timing worker uses blocking process waits; its outer process-group timeout
bounds the complete workload without quantizing each short CLI launch.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
import run as perf
from cli_cases import EXCLUSIONS, PROFILES, cases

# The project parity contract explicitly excludes cold-import notices. Remove
# only this exact leading v6 notice during comparison, never ordinary warnings.
# Timed processes still execute and emit it; no startup work is hidden.
SOURCE_SWISS_IMPORT_NOTICE = (
    b"kerykeion ephemeris: pyswisseph (Swiss Ephemeris by Astrodienst AG, AGPL-3.0). "
    b"This is third-party code with AGPL network-disclosure obligations. "
    b"Install libephemeris for the default backend.\n"
)


def matrix_digest():
    """Bind receipts to all declared argv, profiles and intentional exclusions."""
    return hashlib.sha256(json.dumps({"cases": cases(), "profiles": PROFILES,
                                     "exclusions": EXCLUSIONS}, sort_keys=True).encode()).hexdigest()


def first_difference(left, right, path="$"):
    """Locate the first strict JSON mismatch without retaining either value.

    Dict order and scalar types are observable. JSON formatting alone is not;
    float equality additionally distinguishes signed zero through its hex form.
    """
    if type(left) is not type(right):
        return path + ":type"
    if isinstance(left, dict):
        if list(left) != list(right):
            return path + ":keys/order"
        for key in left:
            difference = first_difference(left[key], right[key], path + "." + key)
            if difference:
                return difference
        return None
    if isinstance(left, list):
        if len(left) != len(right):
            return path + ":length"
        for index, (a, b) in enumerate(zip(left, right)):
            difference = first_difference(a, b, f"{path}[{index}]")
            if difference:
                return difference
        return None
    equal = left.hex() == right.hex() if isinstance(left, float) else left == right
    return None if equal else path + ":value"


def output_difference(left, right, fmt, backend=None):
    """Require success, in-scope diagnostic equality and equivalent full output."""
    if left.returncode or right.returncode:
        return "exit"
    stderr = left.stderr
    if backend == "swisseph" and stderr.startswith(SOURCE_SWISS_IMPORT_NOTICE):
        stderr = stderr[len(SOURCE_SWISS_IMPORT_NOTICE):]
    if stderr != right.stderr:
        return "stderr"
    if fmt == "json":
        try:
            return first_difference(json.loads(left.stdout), json.loads(right.stdout))
        except (ValueError, UnicodeDecodeError):
            return "invalid_json"
    return None if left.stdout == right.stdout else "stdout"


def profile_files(directory):
    """Create input-only synthetic profiles, never calculated reference data."""
    result = {}
    for name, values in PROFILES.items():
        path = directory / (name + ".json")
        path.write_text(json.dumps({"kerykeion_profile": 1, "name": values["name"],
                                    "input": values, "meta": {"kerykeion_version": "benchmark-input"}}))
        result[name] = str(path)
    return result


def commands(args, row, profiles):
    """Build source/candidate argv without launching either process.

    ``profiles`` maps workload placeholders to input-only profile paths. The
    source uses the pinned Python driver; candidate-only flags select declared
    compatibility modes such as V1. Unknown placeholders raise ``KeyError``.
    """
    argv = [word.format(**profiles) for word in row["argv"]]
    return {
        "source": [str(args.source_python), "-I", "-B", "-c", perf.SOURCE_DRIVER,
                   str(args.source_root), json.dumps(argv)],
        "candidate": [str(args.candidate_cli), *argv, *row["candidate_extra"]],
    }


def invoke(command, environment, cwd, timeout):
    """Capture a correctness probe transiently and reap its entire group on error."""
    child = subprocess.Popen(command, cwd=cwd, env=environment, stdin=subprocess.DEVNULL,
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True)
    try:
        stdout, stderr = child.communicate(timeout=timeout)
    except BaseException:
        import signal
        try:
            os.killpg(child.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        child.communicate()
        raise
    return subprocess.CompletedProcess(command, child.returncode, stdout, stderr)


def worker(args):
    """Measure startup-inclusive calls; no Python imports on behalf of Rust."""
    command = json.loads(args.worker_command)
    def call():
        """Launch one complete CLI workload, discarding output and rejecting failure."""
        completed = subprocess.run(command, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                   stderr=subprocess.DEVNULL, check=False)
        if completed.returncode:
            raise RuntimeError("CLI exited unsuccessfully during timing")
    return dict(perf.measure(call), status="ok")


def admit(args):
    """Verify immutable source and release identities, independently of timings."""
    perf.source_admission(args.source_root, args.source_repository)
    perf.admit_binary(args.candidate_cli, args.release_receipt)
    identity_code = (
        "import sys,json;sys.path[:0]=[sys.argv[1],sys.argv[2]];"
        "import run;print(json.dumps(dict(run.identity(False),status='ok')))"
    )
    source = perf.worker_response(
        [str(args.source_python), "-I", "-B", "-c", identity_code,
         str(Path(__file__).resolve().parent), str(args.source_root)],
        perf.isolated_environment(args.backend, args.leb_data_dir, args.leb_tier), 60)
    return {"source_pin": perf.PIN, "source_runtime": source,
            "source_root": str(args.source_root.resolve()),
            "candidate_cli": str(args.candidate_cli.resolve()),
            "candidate_sha256": perf.digest(args.candidate_cli),
            "matrix_sha256": matrix_digest(), "runner_sha256": perf.digest(__file__),
            "timing_runner_sha256": perf.digest(perf.__file__),
            "backend": args.backend,
            "leb_data_dir": str(args.leb_data_dir.resolve()), "leb_tier": args.leb_tier}


def run(args):
    """Execute one admitted matrix phase and checkpoint its external receipt.

    ``args`` supplies the parser's paths, backend/data selection, timeout in
    seconds and optional exact case IDs. Timing additionally requires an idle
    machine declaration and a complete matching preflight. Failed correctness
    rows remain visible but are never timed; unstable attempts are retained.

    Return 0 only when every selected row passes, otherwise 1. Invalid admission
    or selection raises before execution. Existing receipts are never replaced
    at entry; the newly owned receipt remains incomplete on interruption.
    Calculated outputs are compared in memory and are not stored in receipts.
    """
    if args.output.exists():
        raise ValueError("refusing to replace an existing receipt")
    if args.phase == "timing" and (not args.idle_confirmed or not args.preflight):
        raise ValueError("timing requires --idle-confirmed and an exact --preflight receipt")
    identity = admit(args)
    selected = [row for row in cases() if not args.case or row["id"] in args.case]
    if not selected or set(args.case) - {row["id"] for row in cases()}:
        raise ValueError("unknown or empty workload selection")
    preflight = None
    if args.phase == "timing":
        preflight = json.loads(args.preflight.read_text())
        if (preflight["identity"] != identity or preflight["phase"] != "preflight"
                or preflight.get("complete") is not True):
            raise ValueError("preflight is incomplete or belongs to different artifacts, data selection or tooling")
        if [row["case"] for row in preflight["rows"]] != [row["id"] for row in selected]:
            raise ValueError("preflight does not cover this exact workload selection")
    report = {"phase": args.phase, "identity": identity, "exclusions": EXCLUSIONS,
              "scope": "end-to-end fresh CLI process; warm OS file cache, not warm in-process API",
              "diagnostic_policy": "ignore only exact leading Source Swiss cold-import notice (S1 out of scope); retain every calculation warning",
              "method": {"warmup_seconds": 2, "min_samples": 30, "min_seconds": 2,
                         "sample_target_ns": perf.SAMPLE_TARGET_NS, "max_spread_pct": 10,
                         "attempts": 2, "threads": 1}, "rows": [], "complete": False}
    if preflight:
        report["preflight_sha256"] = perf.digest(args.preflight)
    # Exclusive creation records interruption visibly. After each workload the
    # owned file is refreshed, so an external stop never erases earlier failures.
    with args.output.open("x") as stream:
        stream.write(json.dumps(report, indent=2) + "\n")
    with tempfile.TemporaryDirectory(prefix="kerykeion-cli-matrix-") as directory:
        scratch = Path(directory)
        profiles = profile_files(scratch)
        environment = perf.isolated_environment(args.backend,
                                                 args.leb_data_dir, args.leb_tier)
        environment.update(HOME=directory, XDG_CONFIG_HOME=str(scratch / "config"))
        for index, case in enumerate(selected):
            row = {"case": case["id"], "family": case["family"], "passed": False}
            pair = commands(args, case, profiles)
            started = time.monotonic()
            try:
                if args.phase == "preflight":
                    values = {side: invoke(command, environment, scratch, args.timeout)
                              for side, command in pair.items()}
                    difference = output_difference(values["source"], values["candidate"], case["format"], args.backend)
                    row.update(passed=difference is None, difference=difference,
                               source_import_notice_excluded=(args.backend == "swisseph" and
                                   values["source"].stderr.startswith(SOURCE_SWISS_IMPORT_NOTICE)),
                               source_exit=values["source"].returncode,
                               candidate_exit=values["candidate"].returncode,
                               source_stdout_bytes=len(values["source"].stdout),
                               candidate_stdout_bytes=len(values["candidate"].stdout))
                    del values
                elif not preflight["rows"][index]["passed"]:
                    row["status"] = "not_measured_failed_preflight"
                else:
                    for side in ("source", "candidate"):
                        row["active_side"] = side
                        command = [sys.executable, "-I", "-B", str(Path(__file__).resolve()),
                                   "--worker-command", json.dumps(pair[side])]
                        # Worker cwd is the isolated scratch, matching preflight.
                        # Avoid changing the parent's process-wide cwd.
                        def measure(command=command):
                            """Run one bounded timing attempt in the preflight's scratch environment."""
                            return perf.parse_child(command, environment | {"KERYKEION_BENCH_CWD": directory}, args.timeout)
                        row[side] = perf.stable_result(measure, attempts=2, max_spread=10)
                    row.update(perf.compare_case(row["source"], row["candidate"]), status="measured")
                    row.pop("active_side")
            except Exception as error:
                row.update(status="error", error_class=type(error).__name__)
                if isinstance(error, perf.UnstableTimingError):
                    row["rejected_attempts"] = error.samples
            row["wall_seconds"] = round(time.monotonic() - started, 3)
            report["rows"].append(row)
            args.output.write_text(json.dumps(report, indent=2) + "\n")
            print(json.dumps({key: row[key] for key in ("case", "passed", "ratio", "difference", "status", "error_class") if key in row}), flush=True)
    perf.source_admission(args.source_root, args.source_repository)
    perf.admit_binary(args.candidate_cli, args.release_receipt)
    report.update(complete=True, passed=all(row["passed"] for row in report["rows"]))
    args.output.write_text(json.dumps(report, indent=2) + "\n")
    return int(not report["passed"])


def parser():
    """Declare controller/worker options without reading resources or starting work.

    Timeouts are seconds; the default Lib precision tier is ``extended``.
    Required controller inputs and finite positive timeouts are checked by
    :func:`main`, since the internal worker uses a distinct argument subset.
    """
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--phase", choices=("preflight", "timing"))
    p.add_argument("--source-python", type=Path)
    p.add_argument("--source-root", type=Path)
    p.add_argument("--source-repository", type=Path, default=Path(__file__).resolve().parents[2])
    p.add_argument("--candidate-cli", type=Path)
    p.add_argument("--release-receipt", type=Path)
    p.add_argument("--backend", choices=sorted(perf.BACKENDS))
    p.add_argument("--leb-data-dir", type=Path, default=Path.home() / ".libephemeris")
    p.add_argument("--leb-tier", choices=("base", "medium", "extended"), default="extended")
    p.add_argument("--case", action="append", default=[])
    p.add_argument("--timeout", type=float, default=300)
    p.add_argument("--preflight", type=Path)
    p.add_argument("--idle-confirmed", action="store_true")
    p.add_argument("--output", type=Path)
    p.add_argument("--worker-command", help=argparse.SUPPRESS)
    return p


def main():
    """Dispatch validated controller arguments or one isolated timing worker.

    Return the selected operation's exit status. Worker exceptions become a
    structured failure containing only their class; controller setup errors
    propagate, and invalid CLI arguments use argparse's ordinary usage error.
    """
    p = parser()
    args = p.parse_args()
    if args.worker_command:
        try:
            os.chdir(os.environ["KERYKEION_BENCH_CWD"])
            print(json.dumps(worker(args)))
            return 0
        except Exception as error:
            print(json.dumps({"status": "error", "error_class": type(error).__name__}))
            return 1
    if any(getattr(args, key) is None for key in ("phase", "source_python", "source_root", "candidate_cli", "release_receipt", "backend", "output")):
        p.error("phase, source paths, candidate CLI, release receipt, backend and output are required")
    if not 0 < args.timeout < float("inf"):
        p.error("timeout must be finite and positive")
    return run(args)


if __name__ == "__main__":
    raise SystemExit(main())
