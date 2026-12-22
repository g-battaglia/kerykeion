#!/usr/bin/env python3
"""Count Python activity in public calls without changing native caller frames.

sys.setprofile can miss PyO3 c_call boundaries. The conservative public-operation
scope therefore counts all Python work except verified direct-native facade
shells and the explicit construction/extension/logging/warnings allowlist.
Coverage requires real native delegation, not an empty profile. No export is
wrapped or replaced: legacy caller-frame semantics remain unaffected.

Python frames and observable C calls are counted. CPython cannot expose every
C-to-C invocation (including direct native calls to Python math); the static
binding gate must reject those independently. This tool makes no contrary claim.
"""

from __future__ import annotations

from collections import Counter
import ctypes
import json
import ast
import inspect
import os
import textwrap
from pathlib import Path
import sys
from types import BuiltinFunctionType, FunctionType, ModuleType

sys.path.insert(0, str(Path(__file__).resolve().parent))

PUBLIC_CONFIGURATION_READS = {
    "zoneinfo.TZPATH": {
        "reason": "OD-1 public configuration read at entry",
        "module": "zoneinfo",
        "function": "__getattr__",
        "argument": "name",
        "value": "TZPATH",
        "max_per_call": 1,
    },
}

PUBLIC_MODEL_METADATA_READS = {
    "pydantic.BaseModel.model_fields_set": {
        "reason": "Public canonical field-set metadata captured once for result construction",
        "max_per_model": 1,
    },
}


class LoadedImage(ctypes.Structure):
    """POSIX dladdr metadata; addresses identify code, never application values."""

    _fields_ = [("filename", ctypes.c_char_p), ("base", ctypes.c_void_p),
                ("symbol", ctypes.c_char_p), ("address", ctypes.c_void_p)]


def native_static_resolver(native):
    """Recognize unbound built-ins by their actual loaded extension image.

    PyO3 static methods have neither __module__ nor __self__. Empty metadata is
    not evidence of native delegation: their C entry must belong to this exact
    extension. Unsupported loaders conservatively leave coverage unproven.
    Prepare the C accessors before attaching the profiler; do not call a native
    factory, replace the published owner or execute the inspected function.
    """
    filename = getattr(native, "__file__", None)
    # CDLL(None) looks up the current process only on POSIX. Other loaders
    # must still prove native entry through a named owner or a verified delegate.
    if not filename or os.name != "posix":
        return lambda function: False
    dladdr = getattr(ctypes.CDLL(None), "dladdr", None)
    if dladdr is None:
        return lambda function: False
    image = Path(filename).resolve()
    pointer = ctypes.pythonapi.PyCFunction_GetFunction
    pointer.argtypes = [ctypes.py_object]
    pointer.restype = ctypes.c_void_p
    dladdr.argtypes = [ctypes.c_void_p, ctypes.POINTER(LoadedImage)]
    dladdr.restype = ctypes.c_int

    def belongs_to_extension(function):
        """Check an unbound C callable's entry image against the admitted extension."""
        loaded = LoadedImage()
        return bool(dladdr(pointer(function), ctypes.byref(loaded)) and loaded.filename
                    and Path(os.fsdecode(loaded.filename)).resolve() == image)

    return belongs_to_extension


class NativeCallCounter:
    """Observe a public-operation envelope without changing native caller frames.

    Only AST-verified one-statement direct-native facade shells are transparent.
    All other Python activity is counted conservatively, including legacy Python
    work outside the native boundary. Native activity requires such a completed
    delegate, a directly supplied native callable, or an observable native c_call.
    Use call() inside the context; constructing the workload is outside it.
    """

    def __init__(self, native, extension_callbacks=(), public_configuration_reads=()):
        """Capture instrumentation identities without profiling or calling the API.

        ``native`` is the installed extension module. Explicit extension callbacks
        are recognized by code identity, not name. Configuration-read names must
        belong to the finite public allowlist or initialization raises ValueError.
        Counters start empty; constructing workloads remains outside the envelope.
        """
        self.native = native
        self.native_name = native.__name__
        self.native_static = native_static_resolver(native)
        self.extensions = {function.__code__ for function in extension_callbacks}
        self.native_entries = 0
        self.python_calls = 0
        self.allowed_calls = 0
        self.violations = Counter()
        self.allowed_frames = set()
        self.active = False
        self.delegates = set()
        self.delegate_frames = set()
        self.direct_native = False
        self.ignored_files = {__file__, str(Path(__file__).with_name("workloads.py"))}
        self.configuration_reads = Counter()
        self.configuration_boundary_reads = Counter()
        self.configuration_functions = {}
        self.model_metadata_reads = Counter()
        self.model_metadata_seen = set()
        # Result-identical construction requires the explicitly supplied field
        # names, which cannot be inferred from values equal to their defaults.
        # Bind the actual public getter before profiling; names alone never
        # admit a replacement function or any child computation.
        metadata = PUBLIC_MODEL_METADATA_READS.get("pydantic.BaseModel.model_fields_set")
        try:
            from pydantic import BaseModel
        except ImportError:
            self.model_metadata_code = None
        else:
            self.model_metadata_code = (BaseModel.model_fields_set.fget.__code__
                                        if metadata else None)
        for name in public_configuration_reads:
            entry = PUBLIC_CONFIGURATION_READS.get(name)
            if entry is None:
                raise ValueError("unknown public configuration read")
            module = __import__(entry["module"])
            function = getattr(module, entry["function"])
            self.configuration_functions[function.__code__] = (name, entry)

    def _native_function(self, function):
        """Recognize a real built-in owned by the captured extension, never a name alone."""
        return isinstance(function, BuiltinFunctionType) and (
            getattr(function, "__module__", None) == self.native_name
            or getattr(type(getattr(function, "__self__", None)), "__module__", None) == self.native_name
            or (function.__module__ is None and function.__self__ is None
                and self.native_static(function)))

    def _declarations(self):
        """Admit only real direct-native one-line functions, before profiling."""
        seen = set()
        def functions(value):
            """Yield module functions and declared methods, unwrapping public descriptors."""
            if isinstance(value, FunctionType):
                yield value
            elif isinstance(value, type) and value.__module__.startswith("kerykeion"):
                for member in vars(value).values():
                    if isinstance(member, (staticmethod, classmethod)):
                        member = member.__func__
                    if isinstance(member, FunctionType):
                        yield member
        for module in list(sys.modules.values()):
            if not isinstance(module, ModuleType) or not module.__name__.startswith("kerykeion"):
                continue
            for value in list(vars(module).values()):
                for function in functions(value):
                    if function in seen:
                        continue
                    seen.add(function)
                    if function.__globals__.get("_native") is not self.native:
                        continue
                    try:
                        declaration = ast.parse(textwrap.dedent(inspect.getsource(function))).body[0]
                    except (OSError, TypeError, SyntaxError, IndentationError):
                        continue
                    if not isinstance(declaration, (ast.FunctionDef, ast.AsyncFunctionDef)):
                        continue
                    body = declaration.body
                    if body and isinstance(body[0], ast.Expr) and isinstance(body[0].value, ast.Constant) and isinstance(body[0].value.value, str):
                        body = body[1:]
                    if len(body) != 1 or not isinstance(body[0], (ast.Return, ast.Expr)):
                        continue
                    expression = body[0].value
                    if not isinstance(expression, ast.Call) or not isinstance(expression.func, ast.Attribute):
                        continue
                    owner = expression.func.value
                    if isinstance(owner, ast.Name) and owner.id == "_native" and self._native_function(vars(self.native).get(expression.func.attr)):
                        self.delegates.add(function.__code__)

    def _allowed_root(self, frame):
        """Admit only explicit callbacks, logging/warnings and model construction roots."""
        module = frame.f_globals.get("__name__", "")
        if frame.f_code in self.extensions:
            return True
        if module == "logging" or module.startswith("logging.") or module == "warnings":
            return True
        # V2's input/result snapshots are canonical Pydantic construction;
        # scoring arithmetic stays entirely in Core.
        construction = {"__init__", "model_construct", "model_copy", "model_validate", "model_validate_json",
                        "model_validate_strings", "validate_python", "validate_json"}
        return (module == "pydantic" or module.startswith("pydantic.")) and frame.f_code.co_name in construction

    def _allowed_configuration_read(self, frame):
        """Count a captured public getter only for its exact key and per-entry budget."""
        selected = self.configuration_functions.get(frame.f_code)
        if selected is None:
            return False
        name, entry = selected
        if (frame.f_globals.get("__name__") != entry["module"]
                or frame.f_locals.get(entry["argument"]) != entry["value"]
                or self.configuration_boundary_reads[name] >= entry["max_per_call"]):
            return False
        self.configuration_reads[name] += 1
        self.configuration_boundary_reads[name] += 1
        return True

    def _allowed_model_metadata_read(self, frame):
        """Admit only the captured public getter, once per model per call."""
        if frame.f_code is not self.model_metadata_code:
            return None
        model = frame.f_locals.get("self")
        if model is None or id(model) in self.model_metadata_seen:
            return False
        self.model_metadata_seen.add(id(model))
        self.model_metadata_reads["pydantic.BaseModel.model_fields_set"] += 1
        return True

    def _profile(self, frame, event, argument):
        """Observe one profiler event without storing call operands or returned values.

        Verified delegate returns establish native activity. Allowed construction
        descendants keep their scope; metadata/configuration getters admit only
        the getter itself. Other calls become conservative violation labels.
        """
        if not self.active:
            return
        if event == "c_call" and self._native_function(argument):
            # A verified delegate is counted on return; a direct native target
            # is counted by call(). Avoid counting either observation twice.
            if frame.f_code not in self.delegates and not (self.direct_native and frame.f_code.co_filename == __file__):
                self.native_entries += 1
            return
        if frame.f_code.co_filename in self.ignored_files:
            return
        if event == "return":
            if frame.f_code in self.delegates:
                self.native_entries += 1
                self.delegate_frames.discard(id(frame))
            self.allowed_frames.discard(id(frame))
        elif event == "call":
            configuration = self._allowed_configuration_read(frame)
            metadata = self._allowed_model_metadata_read(frame)
            allowed = (metadata if metadata is not None else
                       configuration or self._allowed_root(frame) or id(frame.f_back) in self.allowed_frames)
            if frame.f_code in self.delegates:
                nested = bool(self.delegate_frames) or self.direct_native
                self.delegate_frames.add(id(frame))
                if not nested:
                    # A manifest operation may invoke multiple independent public
                    # calls (for example a series constructor and its data method).
                    # The owner limit is once per public entry, never once per
                    # benchmark envelope; native-to-Python reentry stays forbidden.
                    self.configuration_boundary_reads.clear()
                    self.model_metadata_seen.clear()
                    return
            self.python_calls += 1
            if allowed:
                # The getter itself is admitted, never arbitrary child calls.
                if not configuration and metadata is None:
                    self.allowed_frames.add(id(frame))
                self.allowed_calls += 1
            else:
                self.violations[(frame.f_globals.get("__name__", ""), frame.f_code.co_name)] += 1
        elif event == "c_call" and id(frame) not in self.allowed_frames:
            self.violations[(getattr(argument, "__module__", "") or "", getattr(argument, "__name__", "C callable") or "C callable")] += 1

    def call(self, function, *args, **kwargs):
        """Execute one operation; no native function/module is replaced."""
        if self.active:
            raise RuntimeError("nested measurement envelope")
        # Resolve instrumentation metadata before opening the operation envelope.
        # Image lookup itself must never appear as native-to-Python activity.
        self.direct_native = self._native_function(function)
        self.configuration_reads.clear()
        self.configuration_boundary_reads.clear()
        self.model_metadata_reads.clear()
        self.model_metadata_seen.clear()
        self.active = True
        if self.direct_native:
            self.native_entries += 1
        try:
            return function(*args, **kwargs)
        finally:
            self.active = False
            self.direct_native = False

    def __enter__(self):
        """Attach after declaration admission; reject an already active profiler.

        No callable is wrapped or replaced. Return this counter for ``with`` use.
        """
        if sys.getprofile() is not None:
            raise RuntimeError("an existing profiler would invalidate callback coverage")
        self._declarations()
        sys.setprofile(self._profile)
        return self

    def __exit__(self, *unused):
        """Detach profiling on every context exit without suppressing an exception."""
        self.active = False
        sys.setprofile(None)

    def result(self):
        """Return bounded callback labels/counts, never arguments or results."""
        return {"native_entries": self.native_entries, "python_calls": self.python_calls,
                "allowed_python_calls": self.allowed_calls,
                "public_model_metadata_reads": dict(self.model_metadata_reads),
                "violation_count": sum(self.violations.values()),
                "coverage_passed": self.native_entries > 0,
                "coverage": "whole public operation; verified direct-native facade shells excluded",
                "public_configuration_reads": dict(self.configuration_reads),
                "unobservable": "C-to-C invocations require the independent static binding gate",
                "violations": [{"module": module, "function": function, "count": count}
                               for (module, function), count in sorted(self.violations.items())]}


def main():
    """Count one warmed operation per Python case in an isolated release worker."""
    from run import (child_command, digest, worker_environment, load_manifest, parse_child,
                     parser, select_cases, source_admission)
    args = parser().parse_args()
    try:
        spec = load_manifest(args.manifest)
        rows = select_cases(spec, args.family, args.case, ["python"])
        if not args.candidate_python:
            raise ValueError("candidate interpreter is required")
        if args.smoke:
            raise ValueError("counter must observe native execution, not use smoke mode")
        if args.output and args.output.exists():
            raise ValueError("counter output path already exists")
        source_admission(args.source_root, args.source_repository)
        results = []
        for row in rows:
            try:
                result = parse_child(child_command(args, row, "candidate", count=True),
                                     worker_environment(args, row["source_backend"]), args.timeout)
                result["passed"] = result["coverage_passed"] and result["violation_count"] == 0
            except Exception as error:
                result = {"case": row["id"], "passed": False, "error_class": type(error).__name__}
            results.append(result)
            print(json.dumps(result), file=sys.stderr)
        failed_coverage = sum(not row.get("coverage_passed", False) for row in results)
        observed = sum(row.get("violation_count", 0) for row in results)
        report = {"selected_cases": len(rows), "manifest_sha256": digest(args.manifest),
                  "runtime_binding_findings": None if failed_coverage else observed,
                  "observed_runtime_binding_findings": observed,
                  "failed_coverage": failed_coverage,
                  "failed_coverage_or_cases": sum(not row["passed"] for row in results), "rows": results}
        if args.output:
            with args.output.open("x") as output:
                json.dump(report, output, indent=2)
                output.write("\n")
        print(json.dumps({key: value for key, value in report.items() if key != "rows"}))
        return int(bool(report["failed_coverage_or_cases"]))
    except Exception as error:
        print(json.dumps({"status": "error", "error_class": type(error).__name__}))
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
