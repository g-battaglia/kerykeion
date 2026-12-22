#!/usr/bin/env python3
"""Compare real manifest outputs in memory on the same selected native engine.

Worker pipes carry transient results. The controller retains only case identities,
runtime/artifact identities and pass/fail, including for SVGs. This is a correctness
check, never a timing receipt, numerical tolerance or stored reference dataset.
"""

from __future__ import annotations

from contextlib import redirect_stderr, redirect_stdout
from datetime import date, datetime, time, timedelta
from enum import Enum
import argparse
import io
import json
import math
from pathlib import Path
import struct
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import run as perf


# Rust serializes optional DTO fields either as null or as an omitted key.
# This sentinel represents the reference model's unset null default, never an
# explicitly provided null. Python-to-Python parity retains fields_set.
UNSET_NULL = object()


def public_value(value):
    """Preserve public model classes, field sets, scalar types and ordering."""
    from pydantic import BaseModel

    if isinstance(value, BaseModel):
        return {
            "model": type(value).__module__ + "." + type(value).__qualname__,
            "fields_set": sorted(value.model_fields_set),
            "fields": [[name, public_value(getattr(value, name))]
                       for name in type(value).model_fields],
        }
    if isinstance(value, Enum):
        return {"enum": type(value).__module__ + "." + type(value).__qualname__,
                "value": public_value(value.value)}
    if isinstance(value, dict):
        return {"dict": [[public_value(key), public_value(item)] for key, item in value.items()]}
    if isinstance(value, (tuple, list)):
        return {type(value).__name__: [public_value(item) for item in value]}
    if isinstance(value, (datetime, date, time)):
        return {type(value).__name__: value.isoformat()}
    if isinstance(value, timedelta):
        from pydantic import TypeAdapter

        return {"timedelta": [value.days, value.seconds, value.microseconds],
                "wire": TypeAdapter(timedelta).dump_python(value, mode="json")}
    if type(value) is float and not math.isfinite(value):
        # Python's repr collapses NaN signs and payloads.
        return {"nonfinite_binary64": struct.pack(">d", value).hex()}
    if value is None or type(value) in (str, bool, int, float):
        # Finite float repr preserves binary64 bits, including signed zero.
        return {type(value).__name__: repr(value) if type(value) is float else value}
    raise TypeError("undeclared manifest result type")


def worker(args):
    """Execute one actual operation; return its transient public output only."""
    spec = perf.load_manifest(args.manifest)
    case = perf.select_cases(spec, cases=[args.parity_worker_case])[0]
    if args.side == "source":
        perf.source_admission(args.source_root, args.source_repository)
        sys.path[:0] = [str(args.source_root), str(args.source_root / "cli")]
    elif args.candidate_root:
        sys.path.insert(0, str(args.candidate_root))
    from workloads import build

    with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
        identity = perf.identity(args.side == "candidate")
        package = Path(identity["package"])
        if args.side == "source" and not package.is_relative_to(args.source_root.resolve()):
            raise ValueError("Source imported outside its admitted snapshot")
        if args.side == "candidate" and package.is_relative_to(args.source_root.resolve()):
            raise ValueError("candidate imported Source")
        identity.update(leb_data_dir=str(args.leb_data_dir.resolve(strict=True)), leb_tier=args.leb_tier)
        if case["operation"] == "cli":
            command = ([sys.executable, "-I", "-B", "-c", perf.SOURCE_DRIVER,
                        str(args.source_root), json.dumps(case["inputs"]["argv"])]
                       if args.side == "source" else [str(args.candidate_cli), *case["inputs"]["argv"]])
            result = subprocess.run(command, stdin=subprocess.DEVNULL, capture_output=True, check=True)
            value = {"stdout": result.stdout.decode("utf-8"), "stderr": result.stderr.decode("utf-8")}
        else:
            value = public_value(build(case, spec["defaults"], candidate=args.side == "candidate")())
    return {"status": "ok", "identity": identity, "value": value}


def child_command(args, case, side):
    """Use isolated interpreters and exactly the controller's data selection."""
    return perf.child_command(args, case, side, script=Path(__file__).resolve(),
                              case_flag="--parity-worker-case")


def project_source_output(value):
    """Project public values into Core's wire types, keeping every model field.

    Pydantic class identity and field provenance belong to Python parity.
    Native parity compares the serialized DTO fields, including explicit nulls.
    """
    if isinstance(value, dict):
        match value:
            case {"model": _, "fields_set": names, "fields": fields}:
                fields_set = set(names)
                return {key: UNSET_NULL if item == {"NoneType": None} and key not in fields_set
                        else project_source_output(item) for key, item in fields}
            case {"dict": items}:
                return {project_source_output(key): project_source_output(item)
                        for key, item in items}
            case {"enum": _, "value": item}:
                return project_source_output(item)
            case {"tuple": items} | {"list": items}:
                return [project_source_output(item) for item in items]
            case {"float": item} if type(item) is str:
                return float(item)
            case {"nonfinite_binary64": item} if type(item) is str:
                return struct.unpack(">d", bytes.fromhex(item))[0]
            case {"int": item} if type(item) is int:
                return item
            case {"bool": item} if type(item) is bool:
                return item
            case {"NoneType": None}:
                return None
            case {"timedelta": _, "wire": item} if type(item) is str:
                return item
            case {"datetime": item} if type(item) is str:
                return datetime.fromisoformat(item)
            case {"str": item} | {"date": item} | {"time": item} if type(item) is str:
                return item
    raise TypeError("unexpected reference output projection")


def comparison_words(value):
    """Preserve signed zero, binary64 words, integer types and text bytes."""
    if isinstance(value, list):
        return tuple(comparison_words(item) for item in value)
    if isinstance(value, dict) and all(type(key) is str for key in value):
        return ("object", tuple((key, comparison_words(item)) for key, item in sorted(value.items())))
    if value is UNSET_NULL:
        return ("NoneType", None)
    if value is None or type(value) is bool:
        return (type(value).__name__, value)
    if type(value) is float:
        return ("float", struct.pack(">d", value))
    if type(value) is int:
        return ("int", value)
    if type(value) is str:
        return ("str", value.encode("utf-8"))
    raise TypeError("unexpected Core output projection")


def first_difference(left, right, path=()):
    """Locate one differing field, index or type without recording its value."""
    if isinstance(left, dict) and isinstance(right, dict):
        for key in sorted(left.keys() | right.keys()):
            if key not in right and left[key] is UNSET_NULL:
                continue
            if key not in left or key not in right:
                return (*path, key)
            difference = first_difference(left[key], right[key], (*path, key))
            if difference is not None:
                return difference
        return None
    if isinstance(left, list) and isinstance(right, list):
        for index, (a, b) in enumerate(zip(left, right)):
            difference = first_difference(a, b, (*path, index))
            if difference is not None:
                return difference
        return (*path, min(len(left), len(right))) if len(left) != len(right) else None
    if isinstance(left, datetime):
        # Chrono writes UTC as Z and may omit three trailing fractional zeros.
        # Only accept exact spellings of this datetime. Parsing the candidate
        # with Python could silently truncate nonzero nanoseconds.
        spellings = {left.isoformat()}
        if left.microsecond and left.microsecond % 1_000 == 0:
            spellings.add(left.isoformat(timespec="milliseconds"))
        spellings.update(text.removesuffix("+00:00") + "Z"
                         for text in tuple(spellings) if text.endswith("+00:00"))
        return None if type(right) is str and right in spellings else path
    return path if comparison_words(left) != comparison_words(right) else None


def core_response(args, case, environment):
    """Run the untimed output path of the admitted Core timing executable."""
    binary = perf.admit_binary(args.core_binary, args.release_receipt)
    response = perf.worker_response(
        [str(binary), "--manifest", str(args.manifest), "--case", case["id"], "--compare-output"],
        environment, args.timeout,
    )
    if response.get("case") != case["id"] or response.get("build_debug_assertions") is not False:
        raise ValueError("unexpected Core output identity")
    identity = {"binary": str(binary), "sha256": perf.digest(binary),
                "backend": case["source_backend"]}
    identity.update(leb_data_dir=str(args.leb_data_dir.resolve(strict=True)), leb_tier=args.leb_tier)
    value = response["value"]
    if case["operation"] == "chart_data" and isinstance(value, dict) and len(value) == 1:
        # The outer tag selects a Rust enum variant. Its payload still carries
        # the public chart type and every field required for comparison.
        variant, payload = next(iter(value.items()))
        if variant in {"Single", "Dual", "CanonicalSingle", "CanonicalDual"}:
            value = payload
    return value, identity


def compare(args):
    """Compare transient payloads; never include them in the durable report."""
    if args.output and args.output.exists():
        raise ValueError("refusing to replace a parity receipt")
    core_only = args.surface == ["core"]
    if "core" in args.surface and not core_only:
        raise ValueError("select Core parity independently of Python and CLI parity")
    if not args.source_python or (not core_only and not args.candidate_python):
        raise ValueError("required isolated interpreter path is missing")
    spec = perf.load_manifest(args.manifest)
    cases = perf.select_cases(spec, args.family, args.case, args.surface)
    perf.source_admission(args.source_root, args.source_repository)
    rows = []
    for case in cases:
        row = {"case": case["id"], "passed": False}
        phase = "artifact_admission"
        try:
            if case["operation"] == "cli":
                perf.admit_binary(args.candidate_cli, args.release_receipt)
            environment = perf.worker_environment(args, case["source_backend"])
            phase = "source_worker"
            left = perf.worker_response(child_command(args, case, "source"), environment, args.timeout)
            if core_only:
                phase = "core_worker"
                value, identity = core_response(args, case, environment)
                keys = ("backend", "leb_data_dir", "leb_tier")
                if any(left["identity"].get(key) != identity.get(key) for key in keys):
                    raise ValueError("reference and Core resource selections differ")
                difference = first_difference(project_source_output(left["value"]), value)
                row.update(surface="core", passed=difference is None,
                           source_identity=left["identity"], candidate_identity=identity)
                if difference is not None:
                    row["first_difference_path"] = difference
            else:
                phase = "candidate_worker"
                right = perf.worker_response(child_command(args, case, "candidate"), environment, args.timeout)
                phase = "runtime_admission"
                perf.matching_runtime(left["identity"], right["identity"])
                row.update(surface="cli" if case["operation"] == "cli" else "python",
                           passed=left["value"] == right["value"],
                           source_identity=left["identity"], candidate_identity=right["identity"])
        except Exception as error:
            row["error_class"] = type(error).__name__
            row["failed_phase"] = phase
        rows.append(row)
        print(json.dumps({"case": row["case"], "passed": row["passed"]}), file=sys.stderr, flush=True)
    perf.source_admission(args.source_root, args.source_repository)
    return {"scope": "untimed exact real-backend public outputs; values remain in memory",
            "manifest_sha256": perf.digest(args.manifest), "selected_cases": len(rows),
            "passed": all(row["passed"] for row in rows), "rows": rows}


def main():
    """Dispatch exact transient comparison or its isolated worker.

    An optional receipt is created exclusively and contains identities/outcomes,
    not compared values. Return 0 only for a successful operation; setup errors
    produce a structured error class and status 1, never an empty passing matrix.
    """
    parser = perf.parser()
    parser.description = __doc__
    parser.add_argument("--parity-worker-case", help=argparse.SUPPRESS)
    args = parser.parse_args()
    try:
        if args.parity_worker_case:
            print(json.dumps(worker(args)))
            return 0
        report = compare(args)
        if args.output:
            with args.output.open("x") as stream:
                json.dump(report, stream, indent=2)
                stream.write("\n")
        print(json.dumps({key: value for key, value in report.items() if key != "rows"}))
        return int(not report["passed"])
    except Exception as error:
        print(json.dumps({"status": "error", "error_class": type(error).__name__}))
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
