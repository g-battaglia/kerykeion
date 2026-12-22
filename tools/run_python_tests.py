"""Reconcile installed local Python targets without persisting reference outputs.

Run each file in an isolated process from outside the checkout. Owned checks,
critical runtime flows and pinned Swiss source matrices are distinct scopes.
Only target identities, outcomes, skips, frames and elapsed seconds are saved;
assertion payloads and application/numerical outputs stay in memory.
"""
import argparse
import ast
import concurrent.futures
import hashlib
import importlib
import importlib.util
import io
import json
import os
import re
import signal
import subprocess
import sys
import tempfile
import threading
import time
import traceback
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TESTS = ROOT / "tests/python_compatibility"
SHARDED_FILE = "test_native_cli_terminal_delivery.py"
COUNTERS = ("tests", "failed", "errors", "skipped", "expected_failures", "unexpected_successes")
JOINT = {"deg_midp", "rad_midp", "degree_normalization", "difdeg2n", "difdegn", "difrad2n", "split_deg"}
SWISS_ADDITIONAL_METHODS = {
    "test_oracle_midpoint_invocation.py": {"OracleMidpointInvocationTests.test_backend_specific_keywords_and_complete_errors"},
    "test_oracle_radnorm.py": {"OracleRadnormTests.test_exact_source_boundary_types_zero_sign_and_errors"},
    "test_oracle_planet_name.py": {"PlanetNameOracle.test_all_native_name_families_type_order_selected_engines_and_shared_callers"},
}
CRITICAL = [
    "native_models", "public_root_surface", "public_factory", "public_iso_current",
    "public_iso_current_online", "public_iso_inputs", "public_factory_geonames", "public_chart_data",
    "public_chart_drawer", "public_report", "public_return_charts", "public_transits",
    "public_native_default", "public_native_house_flags", "public_native_geometry_default",
    "public_native_namespace", "public_ephe", "public_ephe_calendar",
    "public_calc_ut_flags", "public_ayanamsa_result",
    "public_tt_ayanamsa", "public_houses", "public_house_name",
    "public_julday_invocation", "public_backend_threads", "public_star_catalog",
]


def installed_native():
    """Admit an explicitly configured installed ABI before test imports.

    Both prefix and lowercase SHA-256 are required together. An absent pair
    leaves development checks unbound; a supplied pair never falls back to a
    checkout extension. The validated pair remains available to shared helpers
    and inherited test subprocesses.
    """
    prefix = os.environ.get("KERYKEION_TEST_INSTALLED_PREFIX")
    expected = os.environ.get("KERYKEION_TEST_NATIVE_SHA256")
    if prefix is None and expected is None:
        return None
    if not prefix or not expected or re.fullmatch(r"[0-9a-f]{64}", expected) is None:
        raise ValueError("installed native admission requires prefix and lowercase SHA-256")
    prefix = Path(prefix)
    if not prefix.is_absolute() or prefix.resolve() != Path(sys.prefix).resolve():
        raise ValueError("installed native interpreter prefix differs")
    prefix = prefix.resolve(strict=True)
    package = importlib.import_module("kerykeion")
    native = importlib.import_module("kerykeion._native")
    package_path = Path(package.__file__).resolve(strict=True)
    native_path = Path(native.__file__).resolve(strict=True)
    if (not package_path.is_relative_to(prefix)
            or not native_path.is_relative_to(prefix)
            or package_path.parent != native_path.parent
            or hashlib.sha256(native_path.read_bytes()).hexdigest() != expected):
        raise ValueError("installed native package origin or identity differs")
    return native, {"prefix": str(prefix), "path": str(native_path), "sha256": expected}


class MethodResult(unittest.TextTestResult):
    """Record the canonical identities that unittest actually starts."""

    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self.executed_test_ids = []

    def startTest(self, test):
        super().startTest(test)
        self.executed_test_ids.append(test.id())


def child(path, names):
    """Execute original tests in one registered namespace and return outcomes.

    Exceptions retain their original module globals and patch targets. Every
    loaded unittest runs; an empty suite fails. Only repository test/tooling
    imports are bootstrapped: library and CLI packages remain installed inputs.
    Owned package files retain their importable names so their original
    self-subprocess and patch targets resolve; external fixtures use one private
    registered namespace. Neither case executes the file as a main script.
    Import/compile/collection failures produce a zero-test structured error with
    class and frame locations, never exception messages or captured output.
    """
    try:
        # These suites exercise discovery defaults and supply their own image.
        # Admission imports the wheel and freezes the SDK configuration, so
        # clearing the matrix overrides in setUp would already be too late.
        if path.resolve() in (TESTS / "test_public_leb_setup.py", TESTS / "test_oracle_leb_parity.py"):
            for key in ("LIBEPHEMERIS_PRECISION", "LIBEPHEMERIS_DATA_DIR", "KERYKEION_LEB_CONFIG"):
                os.environ.pop(key, None)
        admitted = installed_native()
        sys.path.insert(0, str(ROOT))
        sys.path.insert(0, str(path.parent))
        module_name = "_compatibility_checks"
        try:
            relative = path.resolve().relative_to(TESTS)
        except ValueError:
            pass
        else:
            components = relative.with_suffix("").parts
            if all(component.isidentifier() for component in components):
                module_name = ".".join(("tests", "python_compatibility", *components))
        spec = importlib.util.spec_from_file_location(module_name, path)
        if spec is None or spec.loader is None:
            raise ImportError("test module has no file loader")
        module = importlib.util.module_from_spec(spec)
        sys.modules[module.__name__] = module
        test_input = path.read_bytes()
        exec(compile(test_input, str(path), "exec"), module.__dict__)  # noqa: S102 - registered unittest namespace
        suite = (unittest.TestSuite(unittest.defaultTestLoader.loadTestsFromName(n, module)
                                    for n in names) if names else
                 unittest.defaultTestLoader.loadTestsFromModule(module))
    except BaseException as error:
        frames = [(frame.f_code.co_filename, str(line))
                  for frame, line in traceback.walk_tb(error.__traceback__)]
        own = [(p, n) for p, n in frames if Path(p).name == path.name]
        print(json.dumps({
            "file": path.name, "tests": 0, "failed": 0, "errors": 1,
            "skipped": 0, "expected_failures": 0, "unexpected_successes": 0,
            "problems": [{"kind": "bootstrap_error", "error_class": type(error).__name__,
                          "frame": own[-1:] or frames[-1:]}],
            "expected_failure_cases": [], "unexpected_success_cases": [], "skip_cases": [],
        }))
        return 1
    result = unittest.TextTestRunner(
        stream=io.StringIO(), verbosity=2, resultclass=MethodResult,
    ).run(suite)
    if admitted is not None:
        native, identity = admitted
        if (sys.modules.get("kerykeion._native") is not native
                or hashlib.sha256(Path(identity["path"]).read_bytes()).hexdigest()
                != identity["sha256"]):
            raise RuntimeError("test replaced the admitted installed native input")
    problems = []
    for kind, records in (("failure", result.failures), ("error", result.errors)):
        for test, trace in records:
            frames = re.findall(r'File "([^"]+)", line (\d+)', trace)
            own = [(p, n) for p, n in frames if Path(p).name == path.name]
            classes = re.findall(r"(?m)^([\w.]+(?:Error|Exception|Exit|Interrupt)):", trace)
            problems.append({"test": test.id(), "kind": kind, "frame": own[-1:] or frames[-1:],
                             "error_class": classes[-1] if classes else "unclassified"})
    print(json.dumps({"file": path.name, "tests": result.testsRun,
                      "test_input_sha256": hashlib.sha256(test_input).hexdigest(),
                      "executed_test_ids": result.executed_test_ids,
                      "failed": len(result.failures), "errors": len(result.errors),
                      "skipped": len(result.skipped), "expected_failures": len(result.expectedFailures),
                      "unexpected_successes": len(result.unexpectedSuccesses), "problems": problems,
                      "expected_failure_cases": [{"test": t.id(), "reason": t.shortDescription()}
                                                 for t, _ in result.expectedFailures],
                      "unexpected_success_cases": [t.id() for t in result.unexpectedSuccesses],
                      "skip_cases": [{"test": t.id(), "reason": r} for t, r in result.skipped],
                      "installed_native": admitted[1] if admitted is not None else None}))
    return int(not result.wasSuccessful() or not result.testsRun)


def targets(scope):
    """Select finite targets, preserving the separate source-only contract file.

    Owned scope includes every test file except that explicitly reference-only
    script. Swiss source scope selects original Swiss methods and complete joint
    geometry inputs with an explicit Swiss engine selection. LibEphemeris-only
    comparisons retain their own original gates and are not run as Swiss proof.
    """
    if scope == "critical":
        return {TESTS / f"test_{n}.py": [] for n in CRITICAL}
    if scope == "owned":
        return {p: [] for p in sorted(TESTS.glob("test_*.py"))
                if p.name != "test_source_contract.py"}
    selected = {}
    for p in sorted(TESTS.glob("test_oracle*.py")):
        names = []
        for cls in ast.parse(p.read_text()).body:
            if not isinstance(cls, ast.ClassDef):
                continue
            for method in cls.body:
                if not isinstance(method, ast.FunctionDef) or not method.name.startswith("test_"):
                    continue
                if "leb" in method.name.lower():
                    continue
                if ("swiss" in method.name.lower() or "swiss" in cls.name.lower()
                        or p.stem.removeprefix("test_oracle_") in JOINT
                        or f"{cls.name}.{method.name}" in SWISS_ADDITIONAL_METHODS.get(p.name, ())
                        or (p.name == "test_oracle_ephe_path_invocation.py"
                            and method.name == "test_session_path_setter_order_matches_selected_source")):
                    names.append(f"{cls.name}.{method.name}")
        if names:
            selected[p] = names
    return selected


def write_progress(output, proof):
    """Atomically retain sanitized progress; interruption keeps the last full JSON.

    Only the existing proof destination and its adjacent temporary file are
    written. Child output and exception messages never enter this operation.
    """
    temporary = output.with_name(output.name + ".tmp")
    temporary.write_text(json.dumps(proof, indent=2))
    temporary.replace(output)


def terminal_methods(path):
    """Enumerate the reviewed independent class without importing its runtime.

    Every direct test method is selected, including skipped/expected-failure
    methods. Refuse a changed collection shape rather than silently omitting a
    second class, inherited cases, asynchronous methods or a load_tests hook.
    """
    tree = ast.parse(path.read_text())
    classes = [node for node in tree.body if isinstance(node, ast.ClassDef)]
    if (
        len(classes) != 1
        or classes[0].name != "NativeTerminalDelivery"
        or [ast.unparse(base) for base in classes[0].bases] != ["unittest.TestCase"]
        or any(
            isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef))
            for node in tree.body
        )
    ):
        raise ValueError("reviewed terminal collection shape changed")
    methods = [
        node.name
        for node in classes[0].body
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef))
        and node.name.startswith("test_")
    ]
    if len(methods) != len(set(methods)) or any(
        isinstance(node, ast.AsyncFunctionDef) for node in classes[0].body
    ):
        raise ValueError("reviewed terminal methods changed")
    return [f"NativeTerminalDelivery.{name}" for name in sorted(methods)]


def terminal_group(path, python, env, progress, *, timeout=600, jobs=1):
    """Run reviewed independent methods serially unless jobs is explicit.

    Each method keeps the original child loader, installed inputs and timeout.
    Progress contains exact terminal method results, while the file remains
    incomplete until every selected method finishes. Timeout/interrupt cleanup
    kills only owned process groups and drains them before executor shutdown.
    The optional shorter timeout is solely an internal tooling-test seam.
    """
    if jobs < 1:
        raise ValueError("jobs must be positive")
    start = time.monotonic()
    completed = {}
    try:
        methods = terminal_methods(path)
    except (SyntaxError, ValueError) as error:
        row = {
            "file": path.name,
            **dict.fromkeys(COUNTERS, 0),
            "errors": 1,
            "exit": 1,
            "complete": False,
            "selected": [],
            "expected_methods": [],
            "method_rows": [],
            "completed_methods": 0,
            "seconds": 0,
            "problems": [
                {"kind": "collection_error", "error_class": type(error).__name__}
            ],
            "expected_failure_cases": [],
            "unexpected_success_cases": [],
            "skip_cases": [],
        }
        progress(row)
        return row

    def aggregate(complete):
        rows = [completed[name] for name in methods if name in completed]
        row = {
            "file": path.name,
            "selected": [],
            "complete": complete,
            "expected_methods": methods,
            "completed_methods": len(rows),
            "method_rows": rows,
            "seconds": round(time.monotonic() - start, 3),
            **{key: sum(item[key] for item in rows) for key in COUNTERS},
        }
        for key in (
            "problems",
            "executed_test_ids",
            "expected_failure_cases",
            "unexpected_success_cases",
            "skip_cases",
        ):
            row[key] = [item for result in rows for item in result.get(key, [])]
        hashes = {result.get("test_input_sha256") for result in rows}
        if len(hashes) == 1 and None not in hashes:
            row["test_input_sha256"] = hashes.pop()
        row["exit"] = (
            int(
                any(not result["tests"] or result["exit"] != 0 for result in rows)
                or not methods
                or bool(row["failed"] or row["errors"] or row["unexpected_successes"])
            )
            if complete
            else None
        )
        return row

    if not methods:
        row = aggregate(True)
        row["errors"] = 1
        row["problems"] = [{"kind": "empty_collection"}]
        progress(row)
        return row
    lock = threading.Lock()
    stopped = threading.Event()
    active = set()

    def terminate(process):
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass

    def run_method(name):
        began = time.monotonic()
        process = None
        work = None
        try:
            # Spawn/register atomically against cancellation; no task can start
            # another process after the owner's cleanup snapshot has been taken.
            with lock:
                if stopped.is_set():
                    return None
                work = tempfile.TemporaryDirectory(prefix="kerykeion-terminal-test-")
                process = subprocess.Popen(
                    [
                        python,
                        str(Path(__file__).resolve()),
                        "--child",
                        str(path),
                        "--select",
                        name,
                    ],
                    cwd=work.name,
                    env=env,
                    stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE,
                    text=True,
                    start_new_session=True,
                )
                active.add(process)
            output, _ = process.communicate(timeout=timeout)
            row = next(
                json.loads(line)
                for line in reversed(output.splitlines())
                if line.startswith('{"file":')
            )
            row["exit"] = process.returncode
        except (subprocess.TimeoutExpired, StopIteration, ValueError, OSError) as error:
            if process is not None:
                terminate(process)
                process.communicate()
            kind = "Interrupted" if stopped.is_set() else type(error).__name__
            row = {
                "file": path.name,
                **dict.fromkeys(COUNTERS, 0),
                "errors": 1,
                "exit": None,
                "problems": [{"kind": kind}],
                "expected_failure_cases": [],
                "unexpected_success_cases": [],
                "skip_cases": [],
            }
        finally:
            if process is not None:
                with lock:
                    active.discard(process)
            if work is not None:
                work.cleanup()
        row.update(selected=[name], seconds=round(time.monotonic() - began, 3))
        return row

    def interrupted(signum, _frame):
        raise SystemExit(128 + signum)

    previous = signal.signal(signal.SIGTERM, interrupted)
    executor = concurrent.futures.ThreadPoolExecutor(max_workers=jobs)
    futures = {}
    try:
        progress(aggregate(False))
        for name in methods:
            futures[executor.submit(run_method, name)] = name
        for future in concurrent.futures.as_completed(futures):
            row = future.result()
            if row is not None:
                completed[futures[future]] = row
            progress(aggregate(False))
    except BaseException:
        with lock:
            stopped.set()
            owned = list(active)
        for future in futures:
            future.cancel()
        for process in owned:
            terminate(process)
        executor.shutdown(wait=True, cancel_futures=True)
        for future, name in futures.items():
            if future.done() and not future.cancelled() and future.exception() is None:
                row = future.result()
                if row is not None:
                    completed[name] = row
        progress(aggregate(False))
        raise
    else:
        executor.shutdown(wait=True)
        row = aggregate(True)
        progress(row)
        return row
    finally:
        signal.signal(signal.SIGTERM, previous)


def leb_image(value: str) -> str:
    """Resolve an explicit path before changing directories or importing tests.

    The backend remains responsible for validating the image contents.
    """
    try:
        image = Path(value).resolve(strict=True)
        if image.is_file() and image.stat().st_size:
            return str(image)
    except (OSError, RuntimeError) as error:
        raise argparse.ArgumentTypeError(str(error)) from error
    raise argparse.ArgumentTypeError(f"expected a non-empty file: {value}")


def main():
    """Run a requested installed scope and save an incrementally reconciled proof.

    Require explicit pinned source/runtime for Swiss comparisons. Subprocess
    timeout/nonzero/zero-tests remain failures with the original target retained.
    Exit nonzero for any unresolved failure, error or missing expected target.
    Skips are preserved for subsequent explicit requirement reconciliation.
    """
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jobs", type=int, default=1, help="Explicit concurrent method processes (default: 1)")
    parser.add_argument("--child", type=Path)
    parser.add_argument("--select", nargs="*", default=[])
    parser.add_argument("--scope", choices=["owned", "critical", "swiss-source"], default="owned")
    parser.add_argument("--python", default=sys.executable)
    parser.add_argument("--installed-native-sha256")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--oracle-source", type=Path)
    parser.add_argument("--oracle-python", type=Path)
    parser.add_argument("--leb-file", type=leb_image, help="Base image for both scope and direct child runs")
    args = parser.parse_args()
    if (args.installed_native_sha256 is not None
            and re.fullmatch(r"[0-9a-f]{64}", args.installed_native_sha256) is None):
        parser.error("--installed-native-sha256 requires lowercase SHA-256")
    if args.child:
        if args.leb_file:
            os.environ["KERYKEION_LEB_FILE"] = args.leb_file
        if args.installed_native_sha256:
            os.environ.update(KERYKEION_TEST_INSTALLED_PREFIX=str(Path(sys.prefix).resolve()),
                              KERYKEION_TEST_NATIVE_SHA256=args.installed_native_sha256)
        return child(args.child, args.select)
    if not args.output:
        parser.error("--output is required")
    env = {k: v for k, v in os.environ.items() if not k.startswith("KERYKEION_ORACLE_")
           and k != "KERYKEION_SWISS_ORACLE_PYTHON"}
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    if args.installed_native_sha256:
        with tempfile.TemporaryDirectory(prefix="kerykeion-installed-prefix-") as work:
            prefix = subprocess.check_output(
                [args.python, "-I", "-B", "-c", "import sys; print(sys.prefix)"],
                cwd=work, env=env, text=True,
            ).strip()
        env.update(KERYKEION_TEST_INSTALLED_PREFIX=prefix,
                   KERYKEION_TEST_NATIVE_SHA256=args.installed_native_sha256)
    admission = {"mode": "explicit-installed" if env.get("KERYKEION_TEST_NATIVE_SHA256")
                 else "unbound-development", "prefix": env.get("KERYKEION_TEST_INSTALLED_PREFIX"),
                 "native_sha256": env.get("KERYKEION_TEST_NATIVE_SHA256")}
    if args.leb_file:
        env["KERYKEION_LEB_FILE"] = args.leb_file
    if args.scope == "swiss-source":
        if not args.oracle_source or not args.oracle_python:
            parser.error("Swiss source scope requires --oracle-source and --oracle-python")
        env.update(KERYKEION_ORACLE_SOURCE=str(args.oracle_source.resolve(strict=True)),
                   KERYKEION_ORACLE_PYTHON=str(args.oracle_python),
                   KERYKEION_SWISS_ORACLE_PYTHON=str(args.oracle_python),
                   KERYKEION_ORACLE_ENGINES="swisseph", KERYKEION_DEG_MIDP_ENGINES="swisseph",
                   KERYKEION_RAD_MIDP_ENGINES="swisseph")
    expected = targets(args.scope)
    rows = []
    for p, names in expected.items():
        if not names and p.resolve() == (TESTS / SHARDED_FILE).resolve():
            def progress(row):
                if rows and rows[-1]["file"] == p.name:
                    rows[-1] = row
                else:
                    rows.append(row)
                proof = {"scope": args.scope, "python": args.python, "native_admission": admission,
                         "expected": {path.name: selected for path, selected in expected.items()},
                         "rows": rows}
                write_progress(args.output, proof)

            row = terminal_group(p, args.python, env, progress, jobs=args.jobs)
            if row["failed"] or row["errors"] or row["unexpected_successes"] or row["exit"] != 0 or not row["tests"]:
                print(json.dumps(row), flush=True)
            continue
        start = time.monotonic()
        try:
            with tempfile.TemporaryDirectory(prefix="kerykeion-python-check-") as work:
                run = subprocess.run([args.python, str(Path(__file__).resolve()), "--child", str(p),
                                      "--select", *names], cwd=work, env=env,
                                     capture_output=True, text=True, timeout=600, check=False)
            row = next(json.loads(line) for line in reversed(run.stdout.splitlines())
                       if line.startswith('{"file":'))
            row["exit"] = run.returncode
        except (subprocess.TimeoutExpired, StopIteration, ValueError) as error:
            row = {"file": p.name, "tests": 0, "failed": 0, "errors": 1,
                   "skipped": 0, "expected_failures": 0, "unexpected_successes": 0, "exit": None, "problems": [{"kind": type(error).__name__}]}
        row.update(selected=names, seconds=round(time.monotonic() - start, 3))
        rows.append(row)
        proof = {"scope": args.scope, "python": args.python, "native_admission": admission,
                 "expected": {p.name: n for p, n in expected.items()}, "rows": rows}
        args.output.write_text(json.dumps(proof, indent=2))
        if row["failed"] or row["errors"] or row["unexpected_successes"] or row["exit"] != 0 or not row["tests"]:
            print(json.dumps(row), flush=True)
        elif len(rows) % 25 == 0:
            print(json.dumps({"completed_files": len(rows), "expected_files": len(expected)}), flush=True)
    summary = {key: sum(r[key] for r in rows) for key in ["tests", "failed", "errors", "skipped", "expected_failures", "unexpected_successes"]}
    summary.update(expected_files=len(expected), completed_files=sum(r.get("complete", True) for r in rows))
    proof = {"scope": args.scope, "python": args.python, "native_admission": admission,
             "expected": {p.name: n for p, n in expected.items()}, "rows": rows}
    proof["summary"] = summary
    args.output.write_text(json.dumps(proof, indent=2))
    print(json.dumps(summary), flush=True)
    return int(bool(summary["failed"] or summary["errors"] or summary["unexpected_successes"]
                    or summary["completed_files"] != summary["expected_files"]
                    or any(not r["tests"] or r["exit"] != 0 for r in rows)))


if __name__ == "__main__":
    raise SystemExit(main())
