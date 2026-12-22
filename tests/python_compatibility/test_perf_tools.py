"""Negative controls for timing admission and actual native callback coverage."""

import hashlib
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
from types import FunctionType, ModuleType
import unittest
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/perf"))
import run as perf
import parity
from python_calls import NativeCallCounter


class PerformanceToolsTests(unittest.TestCase):
    def test_core_numeric_parity_preserves_signed_zero_and_integer_flags(self):
        reference = {"tuple": [{"tuple": [{"float": "-0.0"}]}, {"int": 258}]}
        words = parity.comparison_words(parity.project_source_output(reference))
        self.assertEqual(words, parity.comparison_words([[-0.0], 258]))
        self.assertNotEqual(words, parity.comparison_words([[0.0], 258]))
        self.assertNotEqual(words, parity.comparison_words([[-0.0], 258.0]))
        self.assertNotEqual(words, parity.comparison_words([[-0.0], True]))
        nan_words = ("7ff8000000000000", "fff8000000000000", "7ff8000000000001")
        encoded = []
        for word in nan_words:
            binary = bytes.fromhex(word)
            value, = struct.unpack(">d", binary)
            projected = parity.public_value(value)
            restored = parity.project_source_output(projected)
            self.assertEqual(parity.comparison_words(restored), ("float", binary))
            encoded.append(json.dumps(projected))
        self.assertEqual(len(set(encoded)), len(nan_words))

    def test_core_model_parity_keeps_nulls_and_locates_the_first_difference(self):
        ref = {"model": "PublicResult", "fields_set": ["items", "optional"], "fields": [
            ["items", {"list": [{"float": "-0.0"}]}], ["optional", {"NoneType": None}]]}
        expected = parity.project_source_output(ref)
        self.assertIsNone(parity.first_difference(expected, {"optional": None, "items": [-0.0]}))
        self.assertEqual(parity.first_difference(expected, {"items": [0.0]}), ("items", 0))
        self.assertEqual(parity.first_difference(expected, {"items": [-0.0]}), ("optional",))
        ref["fields_set"] = ["items"]
        expected = parity.project_source_output(ref)
        self.assertIsNone(parity.first_difference(expected, {"items": [-0.0]}))
        self.assertIsNone(parity.first_difference(expected, {"items": [-0.0], "optional": None}))
        self.assertEqual(parity.first_difference(expected, {"items": [-0.0], "optional": 1}),
                         ("optional",))

    def test_core_datetime_parity_admits_only_equivalent_wire_spellings(self):
        timestamp = "2026-01-02T07:09:28.338000+00:00"
        expected = parity.project_source_output({"datetime": timestamp})
        self.assertIsNone(parity.first_difference(expected, timestamp))
        self.assertIsNone(parity.first_difference(expected, "2026-01-02T07:09:28.338Z"))
        self.assertEqual(parity.first_difference(expected, "2026-01-02T07:09:28.338000001Z"), ())
        self.assertEqual(parity.first_difference(expected, "2026-01-02T08:09:28.338+01:00"), ())
        literal = parity.project_source_output({"str": timestamp})
        self.assertEqual(parity.first_difference(literal, "2026-01-02T07:09:28.338Z"), ())

    def test_core_timing_rejects_parity_from_a_different_artifact_or_reference(self):
        with tempfile.TemporaryDirectory() as directory:
            binary = Path(directory) / "perf_core"
            binary.write_bytes(b"first binary")
            case = "ephe.calc_ut"
            source = {"identity": {"backend": "libephemeris", "leb_tier": "extended"}}
            row = {"surface": "core", "case": case, "passed": True,
                   "source_identity": dict(source["identity"]),
                   "candidate_identity": {"binary": str(binary), "sha256": perf.digest(binary)}}
            receipt = {"manifest_sha256": perf.digest(perf.MANIFEST), "rows": [row]}
            perf.require_core_parity(receipt, perf.MANIFEST, case, binary, source)
            with self.assertRaisesRegex(ValueError, "reference runtime"):
                perf.require_core_parity(receipt, perf.MANIFEST, case, binary,
                                         {"identity": dict(source["identity"], leb_tier="base")})
            binary.write_bytes(b"rebuilt binary")
            with self.assertRaisesRegex(ValueError, "another binary"):
                perf.require_core_parity(receipt, perf.MANIFEST, case, binary, source)

    def test_python_timing_requires_the_exact_installed_parity_artifact(self):
        with tempfile.TemporaryDirectory() as directory:
            native = Path(directory) / "_native.abi3.so"
            native.write_bytes(b"first extension")
            case = "ephe.calc_ut"
            source = {"identity": {"backend": "libephemeris", "leb_tier": "medium"}}
            candidate = {"native": str(native), "native_sha256": perf.digest(native)}
            row = {"surface": "python", "case": case, "passed": True,
                   "source_identity": source["identity"], "candidate_identity": candidate}
            receipt = {"manifest_sha256": perf.digest(perf.MANIFEST), "rows": [row]}
            self.assertEqual(perf.require_python_parity(receipt, perf.MANIFEST, case, source), candidate)
            with self.assertRaisesRegex(ValueError, "reference runtime"):
                perf.require_python_parity(receipt, perf.MANIFEST, case, {"identity": {}})
            with self.assertRaisesRegex(ValueError, "one passing Python parity row"):
                perf.require_python_parity(dict(receipt, rows=[row, row]), perf.MANIFEST, case, source)
            native.write_bytes(b"rebuilt extension")
            with self.assertRaisesRegex(ValueError, "another native artifact"):
                perf.require_python_parity(receipt, perf.MANIFEST, case, source)

    def test_cli_measurement_blocks_on_process_exit_without_timeout_polling(self):
        args = perf.parser().parse_args([
            # An installed test's ROOT is its candidate prefix. The mocked
            # Source root must remain distinct, just like the real two-runtime
            # campaign; do not weaken the worker's same-root admission guard.
            "--source-root", str(ROOT / "source-only-fixture"), "--worker-case", "cli.public_names",
            "--side", "candidate", "--candidate-cli", "/usr/bin/true", "--smoke",
            "--leb-data-dir", str(ROOT),
        ])
        waits = []
        original_wait = subprocess.Popen._wait

        def observe_wait(process, timeout):
            waits.append(timeout)
            return original_wait(process, timeout)

        with patch.object(perf, "identity", return_value={"package": str(Path(sys.prefix) / "kerykeion"), "backend": "libephemeris"}), \
             patch.object(subprocess.Popen, "_wait", observe_wait):
            result = perf.worker(args)
        self.assertTrue(result["smoke"])
        self.assertTrue(waits)
        self.assertTrue(all(timeout is None for timeout in waits),
                        "timed CLI waits must not use POSIX exponential timeout polling")
        waits.clear()
        with patch.object(subprocess.Popen, "_wait", observe_wait):
            subprocess.run(["/usr/bin/true"], timeout=1, check=True)
        self.assertTrue(any(timeout is not None for timeout in waits),
                        "the control must detect timeout polling in the original call shape")

    def test_manifest_covers_required_families_and_surfaces(self):
        spec = perf.load_manifest(perf.MANIFEST)
        self.assertEqual(len(spec["cases"]), 60)
        ids = {row["id"] for row in spec["cases"]}
        self.assertTrue({"subject.modern", "subject.bce", "subject.polar", "subject.sidereal",
            "subject.composite", "subject.relocated", "ephe.calc_ut", "ephe.houses_ex2",
            "ephe.julday", "motion.retrograde", "techniques.returns", "techniques.progressions", "techniques.directions",
            "relationship_score.affinity", "house_comparison.bidirectional", "horary.indicators",
            "receptions.mutual"} <= ids)
        self.assertEqual(sum("cli" in row["surfaces"] for row in spec["cases"]), 5)
        self.assertEqual(sum("core" in row["surfaces"] for row in spec["cases"]), 55)
        chart_types = {row["inputs"]["chart_type"] for row in spec["cases"] if row["operation"] == "svg"}
        self.assertEqual(chart_types, {"Natal", "Synastry", "Transit", "Composite", "DualReturnChart",
                                       "SingleReturnChart", "Progression"})

    def test_core_target_reports_a_strict_speed_pass_below_requested_gain(self):
        args = perf.parser().parse_args([
            "--source-root", str(ROOT), "--source-python", sys.executable,
            "--candidate-python", sys.executable, "--case", "ephe.calc_ut",
            "--surface", "core", "--core-target", "3", "--idle-confirmed",
        ])
        source = {"median_ns": 2400, "spread_pct": 0, "repetitions": 30,
                  "elapsed_ns": 3_000_000_000, "sample_target_ns": 100_000_000,
                  "warmup_calls": 3, "warmup_elapsed_ns": 2_000_000_000}
        core = dict(source, median_ns=1200, build_debug_assertions=False)
        with patch.object(perf, "source_admission"), \
             patch.object(perf, "admit_binary", return_value=Path("/fake/core")), \
             patch.object(perf, "parse_child", side_effect=[source, core]):
            report = perf.run(args)
        self.assertEqual(report["speed_gate_failures"], 0)
        self.assertEqual(report["core_target_failures"], 1)
        self.assertEqual(report["rows"][0]["target_ratio"], 3)
        self.assertFalse(report["rows"][0]["target_met"])

    def test_manifest_requires_cli_wait_without_timeout_polling(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "manifest.json"
            spec = perf.load_manifest(perf.MANIFEST)
            for value in (None, "per-invocation timeout polling"):
                spec["method"]["cli_wait"] = value
                path.write_text(json.dumps(spec))
                with self.assertRaises(ValueError):
                    perf.load_manifest(path)

    def test_manifest_requires_the_fixed_shared_sampling_window(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "manifest.json"
            spec = perf.load_manifest(perf.MANIFEST)
            for value in (None, 1_000_000, 99_999_999, 200_000_000, True):
                spec["method"]["sample_target_ns"] = value
                path.write_text(json.dumps(spec))
                with self.subTest(value=value), self.assertRaises(ValueError):
                    perf.load_manifest(path)

    def test_filters_refuse_missing_or_empty_cases(self):
        spec = perf.load_manifest(perf.MANIFEST)
        self.assertEqual([row["id"] for row in perf.select_cases(spec, cases=["subject.modern"])], ["subject.modern"])
        for kwargs in ({"cases": ["missing"]}, {"families": ["missing"]},
                       {"families": ["subject"], "surfaces": ["cli"]}):
            with self.subTest(kwargs=kwargs), self.assertRaises(ValueError):
                perf.select_cases(spec, **kwargs)

    def test_missing_or_invalid_targets_fail_before_measurement(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "manifest.json"
            spec = perf.load_manifest(perf.MANIFEST)
            row = spec["cases"][-1]
            for value in (None, {"python": True}, {"python": 0.5}, {"python": float("nan")}):
                row["targets"] = value
                path.write_text(json.dumps(spec))
                with self.assertRaises(ValueError):
                    perf.load_manifest(path)

    def test_stale_or_uncovered_call_reports_fail_before_timing(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "calls.json"
            args = perf.parser().parse_args(["--source-root", str(ROOT),
                "--source-python", sys.executable, "--candidate-python", sys.executable,
                "--case", "motion.retrograde", "--calls-report", str(path), "--idle-confirmed"])
            for report in (
                {"manifest_sha256": "stale", "rows": []},
                {"manifest_sha256": perf.digest(perf.MANIFEST), "runtime_binding_findings": 0, "rows": []},
                {"manifest_sha256": perf.digest(perf.MANIFEST), "rows": [
                    {"case": "motion.retrograde", "coverage_passed": False, "violation_count": 0}]},
                {"manifest_sha256": perf.digest(perf.MANIFEST), "rows": [
                    {"case": "motion.retrograde", "coverage_passed": True, "violation_count": 0,
                     "identity": {"native": str(path), "native_sha256": "stale"}}]},
            ):
                path.write_text(json.dumps(report))
                with patch.object(perf, "parse_child") as child, self.assertRaises(ValueError):
                    perf.run(args)
                child.assert_not_called()

    def test_manifest_duplicate_and_wrong_pin_fail(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "manifest.json"
            spec = perf.load_manifest(perf.MANIFEST)
            spec["cases"].append(spec["cases"][0])
            path.write_text(json.dumps(spec))
            with self.assertRaises(ValueError):
                perf.load_manifest(path)
            spec["cases"].pop()
            spec["source_pin"] = "moving-main"
            path.write_text(json.dumps(spec))
            with self.assertRaises(ValueError):
                perf.load_manifest(path)

    def test_release_receipt_binds_actual_binary(self):
        with tempfile.TemporaryDirectory() as directory:
            binary, receipt = Path(directory) / "executable", Path(directory) / "receipt.json"
            binary.write_bytes(b"test executable")
            with self.assertRaises(ValueError):
                perf.admit_binary(binary, None)
            record = {"profile": "release", "lto": "fat", "codegen_units": 1,
                      "artifacts": {str(binary): hashlib.sha256(binary.read_bytes()).hexdigest()}}
            receipt.write_text(json.dumps(record))
            self.assertEqual(perf.admit_binary(binary, receipt), binary.resolve())
            receipt.write_text(json.dumps(dict(record, lto="thin")))
            self.assertEqual(perf.admit_binary(binary, receipt), binary.resolve())
            for key, invalid in (("profile", "debug"), ("lto", False), ("codegen_units", 16)):
                wrong = dict(record, **{key: invalid})
                receipt.write_text(json.dumps(wrong))
                with self.subTest(key=key), self.assertRaises(ValueError):
                    perf.admit_binary(binary, receipt)
            receipt.write_text(json.dumps(record))
            binary.write_bytes(b"different build")
            with self.assertRaises(ValueError):
                perf.admit_binary(binary, receipt)

    def test_minima_cannot_be_reduced_and_both_are_met(self):
        for kwargs in ({"repetitions": 29}, {"seconds": 1.9}, {"warmup": 0},
                       {"warmup_seconds": 1.9}, {"warmup_seconds": float("nan")}):
            with self.subTest(kwargs=kwargs), self.assertRaises(ValueError):
                perf.measure(lambda: None, **kwargs)
        count = 0
        def work():
            nonlocal count
            count += 1
        tick = iter(range(0, 100_000_000_000, 100_000_000))
        result = perf.measure(work, clock=lambda: next(tick))
        self.assertEqual(result["repetitions"], 30)
        self.assertGreaterEqual(result["elapsed_ns"], 2_000_000_000)
        self.assertGreaterEqual(count, result["repetitions"] + 3)
        self.assertGreaterEqual(result["warmup_calls"], 3)
        self.assertGreaterEqual(result["warmup_elapsed_ns"], 2_000_000_000)
        self.assertEqual(result["spread_pct"], 0)

    def test_warm_process_requires_both_real_calls_and_duration(self):
        calls, now = 0, 0
        def work():
            nonlocal calls, now
            calls += 1
            now += 100_000_000
        result = perf.warm_process(work, calls=3, clock=lambda: now)
        self.assertEqual(calls, 20)
        self.assertEqual(result["warmup_calls"], calls)
        self.assertEqual(result["warmup_elapsed_ns"], 2_000_000_000)

    def test_clock_quantized_fast_calls_use_bounded_real_batches(self):
        now = 0
        def work():
            nonlocal now
            now += 1
        clock = lambda: now // 1000 * 1000
        start = clock()
        work()
        self.assertEqual(clock() - start, 0)
        batch = perf.sample_batch(work, clock)
        self.assertGreater(batch, 1)
        self.assertLessEqual(batch, 1_048_576)
        start = clock()
        for _ in range(batch):
            work()
        self.assertGreater(clock() - start, 0)

    def test_calibration_requires_a_hundred_milliseconds_of_real_work(self):
        now = 0

        def work():
            nonlocal now
            now += 1_000

        clock = lambda: now
        batch = perf.sample_batch(work, clock)
        start = clock()
        for _ in range(batch):
            work()
        self.assertGreaterEqual(clock() - start, 100_000_000)
        self.assertLessEqual(batch, 1_048_576)

    def test_spread_retries_and_rejects_unstable_or_missing(self):
        result = lambda spread: {"median_ns": 100, "spread_pct": spread}
        with patch.object(perf, "parse_child"):
            with self.assertRaises(perf.UnstableTimingError) as caught:
                perf.stable_result(lambda: result(11), 2, 10)
        self.assertEqual([row["median_ns"] for row in caught.exception.samples], [100, 100])
        self.assertEqual([row["spread_pct"] for row in caught.exception.samples], [11, 11])
        outcomes = iter([result(11), result(9)])
        self.assertEqual(perf.stable_result(lambda: next(outcomes), 2, 10)["attempts"], 2)
        for invalid in ({}, result(float("nan")), {"median_ns": 0, "spread_pct": 0},
                        {"median_ns": 0, "spread_pct": None},
                        {"median_ns": True, "spread_pct": 0}):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                perf.stable_result(lambda: invalid, 2, 10)

    def test_ties_fail_gate_and_runtime_mismatch_refuses_comparison(self):
        self.assertFalse(perf.compare_case({"median_ns": 10}, {"median_ns": 10})["passed"])
        self.assertTrue(perf.compare_case({"median_ns": 10}, {"median_ns": 9})["passed"])
        runtime = {"python": "3.14.7", "pydantic": "2.14.1", "platform": "darwin", "machine": "arm64"}
        perf.matching_runtime(runtime, dict(runtime))
        for key in runtime:
            with self.subTest(key=key), self.assertRaises(ValueError):
                perf.matching_runtime(runtime, dict(runtime, **{key: "different"}))

    def test_two_failed_surfaces_count_as_one_failed_manifest_case(self):
        args = perf.parser().parse_args(["--source-root", str(ROOT), "--source-python", sys.executable,
            "--candidate-python", sys.executable, "--core-binary", "fixture-core", "--case", "subject.modern",
            "--idle-confirmed"])
        runtime = {"python": "3.14.7", "pydantic": "2.14.1", "platform": "darwin", "machine": "arm64"}
        source = {"median_ns": 100, "spread_pct": 0, "repetitions": 30,
                  "elapsed_ns": 2_000_000_000, "identity": runtime,
                  "sample_target_ns": 100_000_000,
                  "warmup_calls": 3, "warmup_elapsed_ns": 2_000_000_000}
        slow = dict(source, median_ns=200, build_debug_assertions=False)
        with patch.object(perf, "source_admission"), patch.object(perf, "admit_binary", return_value=Path("fixture-core")), \
             patch.object(perf, "parse_child", side_effect=[source, slow, slow]):
            report = perf.run(args)
        self.assertEqual(report["speed_gate_failures"], 1)
        self.assertEqual(report["failed_surface_measurements"], 2)
        self.assertFalse(any(row["passed"] for row in report["rows"]))

    def test_fast_child_with_a_different_sampling_window_is_rejected(self):
        args = perf.parser().parse_args(["--source-root", str(ROOT), "--source-python", sys.executable,
            "--candidate-python", sys.executable, "--case", "subject.modern", "--surface", "python",
            "--idle-confirmed"])
        runtime = {"python": "3.14.7", "pydantic": "2.14.1", "platform": "darwin", "machine": "arm64"}
        source = {"median_ns": 100, "spread_pct": 0, "repetitions": 30,
                  "elapsed_ns": 2_000_000_000, "identity": runtime,
                  "sample_target_ns": 100_000_000,
                  "warmup_calls": 3, "warmup_elapsed_ns": 2_000_000_000}
        candidate = dict(source, median_ns=50, sample_target_ns=1_000_000)
        with patch.object(perf, "source_admission"), \
             patch.object(perf, "parse_child", side_effect=[source, candidate]):
            report = perf.run(args)
        self.assertEqual(report["speed_gate_failures"], 1)
        self.assertIn("different sampling window", report["rows"][0]["reason"])

    def test_worker_failure_and_unexpected_output_never_pass(self):
        for child in (subprocess.CompletedProcess([], 1, b'{"status":"missing"}', b""),
                      subprocess.CompletedProcess([], 0, b"application output", b""),
                      subprocess.CompletedProcess([], 0, b'{"status":"error","error_class":"ValueError"}', b"")):
            process = Mock(returncode=child.returncode)
            process.communicate.return_value = (child.stdout, child.stderr)
            with self.subTest(child=child.returncode), patch.object(perf.subprocess, "Popen", return_value=process):
                with self.assertRaises(ValueError):
                    perf.parse_child([], {}, 1)
        child = subprocess.CompletedProcess([], 0, b'{"status":"ok","median_ns":1,"forbidden_result":[1,2]}', b"")
        process = Mock(returncode=child.returncode)
        process.communicate.return_value = (child.stdout, child.stderr)
        with patch.object(perf.subprocess, "Popen", return_value=process):
            self.assertNotIn("forbidden_result", perf.parse_child([], {}, 1))

    def test_timeout_kills_owned_group_and_drains_before_return(self):
        process = Mock(pid=1234)
        process.communicate.side_effect = [subprocess.TimeoutExpired("fixture", 1), (b"", b"")]
        with patch.object(perf.subprocess, "Popen", return_value=process), patch.object(perf.os, "killpg") as kill:
            with self.assertRaises(subprocess.TimeoutExpired):
                perf.parse_child([], {}, 1)
        kill.assert_called_once_with(1234, perf.signal.SIGKILL)
        self.assertEqual(process.communicate.call_count, 2)

    def test_environment_forces_same_data_and_one_thread(self):
        env = perf.isolated_environment("libephemeris", leb_data_dir=Path("/owned/data"))
        self.assertEqual(env["KERYKEION_EPHE_PATH"], env["LIBEPHEMERIS_DATA_DIR"])
        self.assertEqual(env["LIBEPHEMERIS_DATA_DIR"], "/owned/data")
        self.assertNotIn("PYTHONPATH", env)
        for key in ("OMP_NUM_THREADS", "OPENBLAS_NUM_THREADS", "VECLIB_MAXIMUM_THREADS"):
            self.assertEqual(env[key], "1")

    def test_unobserved_native_path_is_coverage_failure(self):
        with NativeCallCounter(ModuleType("no_native_calls")) as counter:
            counter.call(sum, [1, 2])
        self.assertFalse(counter.result()["coverage_passed"])
        self.assertEqual(counter.result()["native_entries"], 0)

    def test_unbound_static_coverage_requires_the_actual_native_code_image(self):
        from kerykeion import _native
        from kerykeion.ephemeris_backend.backend import ephe
        # Both functions lack module/receiver metadata. Only the compiled
        # calendar entry belongs to the installed Kerykeion extension.
        self.assertIsNone(ephe.julday.__module__)
        self.assertIsNone(ephe.julday.__self__)
        self.assertIsNone(str.maketrans.__module__)
        self.assertIsNone(str.maketrans.__self__)
        with NativeCallCounter(_native) as counter:
            self.assertTrue(counter._native_function(ephe.julday))
            self.assertFalse(counter._native_function(str.maketrans))
            self.assertEqual(counter.call(ephe.julday, 2000, 1, 1), 2451545.0)
        self.assertTrue(counter.result()["coverage_passed"])
        self.assertEqual(counter.result()["violation_count"], 0)
        with NativeCallCounter(_native) as counter:
            self.assertEqual(counter.call(str.maketrans, "a", "b"), {97: 98})
        self.assertFalse(counter.result()["coverage_passed"])

    def test_actual_pyo3_callback_is_counted_even_without_c_call_events(self):
        from kerykeion import _native
        # The declared Any-to-text boundary deliberately invokes __str__.
        # Typed string helpers must no longer execute caller object protocols.
        original = _native.utility_strip_controls
        class Callback:
            def __str__(self):
                return "tropical"
        with NativeCallCounter(_native) as counter:
            result = counter.call(_native.utility_strip_controls, value=Callback())
        self.assertEqual(result, "tropical")
        result = counter.result()
        self.assertGreater(result["native_entries"], 0)
        self.assertGreater(result["violation_count"], 0)
        self.assertTrue(any(row["function"] == "__str__" for row in result["violations"]))
        self.assertIs(_native.utility_strip_controls, original)
        self.assertIsNone(sys.getprofile())

    def test_explicit_callback_allowlist_is_exact_and_restored_on_error(self):
        from kerykeion import _native
        class Extension:
            def __str__(self):
                return "tropical"
        class Other:
            def __str__(self):
                return "tropical"
        for value, expected in ((Extension(), 0), (Other(), 1)):
            with NativeCallCounter(_native, extension_callbacks=[Extension.__str__]) as counter:
                counter.call(_native.utility_strip_controls, value=value)
            self.assertEqual(counter.result()["violation_count"], expected)
        original = _native.utility_strip_controls
        with self.assertRaises(RuntimeError):
            with NativeCallCounter(_native):
                raise RuntimeError("owned fixture failure")
        self.assertIs(_native.utility_strip_controls, original)
        self.assertIsNone(sys.getprofile())

    def test_native_callback_reentry_into_verified_facade_is_not_exempt(self):
        from kerykeion import _native
        from kerykeion.utilities.core import normalize_zodiac_type
        class Reentry:
            def __str__(self):
                return normalize_zodiac_type("Tropical").lower()
        with NativeCallCounter(_native) as counter:
            self.assertIn(normalize_zodiac_type.__code__, counter.delegates)
            result = counter.call(_native.utility_strip_controls, value=Reentry())
        self.assertEqual(result, "tropical")
        self.assertTrue(any(row["function"] == "normalize_zodiac_type" for row in counter.result()["violations"]))

    def test_actual_native_call_without_python_callback_has_zero_findings(self):
        from kerykeion import _native
        with NativeCallCounter(_native) as counter:
            result = counter.call(_native.utility_normalize_zodiac_type, value="tropical")
        self.assertEqual(result, "Tropical")
        self.assertEqual(counter.result()["violation_count"], 0)
        self.assertTrue(counter.result()["coverage_passed"])

    def test_call_counter_warms_before_attaching_without_hiding_callbacks(self):
        from kerykeion import _native
        calls = []
        class Callback:
            def __str__(self):
                calls.append(sys.getprofile() is not None)
                return "tropical"
        value = Callback()
        ticks = iter(range(0, 10_000_000_000, 1_000_000_000))
        report = perf.count_native_calls(
            lambda: _native.utility_strip_controls(value=value), _native, clock=lambda: next(ticks))
        self.assertEqual(calls, [False] * report["warmup_calls"] + [True])
        self.assertGreaterEqual(report["warmup_calls"], 3)
        self.assertGreaterEqual(report["warmup_elapsed_ns"], 2_000_000_000)
        self.assertTrue(report["coverage_passed"])
        self.assertTrue(any(row["function"] == "__str__" for row in report["violations"]))
        self.assertGreater(report["violation_count"], 0)
        self.assertIsNone(sys.getprofile())
        with self.assertRaises(ValueError):
            perf.count_native_calls(lambda: None, _native, warmup=0)

    def test_public_model_field_set_metadata_is_exact_and_once_per_model(self):
        from pydantic import BaseModel
        from types import SimpleNamespace
        getter = BaseModel.model_fields_set.fget
        counter = NativeCallCounter(ModuleType("metadata_fixture"))
        class MetadataModel(BaseModel):
            value: int = 0
        first, second = MetadataModel.model_construct(), MetadataModel.model_construct()
        frame = SimpleNamespace(f_code=getter.__code__, f_locals={"self": first})
        self.assertTrue(counter._allowed_model_metadata_read(frame))
        self.assertFalse(counter._allowed_model_metadata_read(frame))
        frame.f_locals = {"self": second}
        self.assertTrue(counter._allowed_model_metadata_read(frame))
        frame.f_code = (lambda self: self).__code__
        self.assertIsNone(counter._allowed_model_metadata_read(frame))
        self.assertEqual(counter.result()["public_model_metadata_reads"],
                         {"pydantic.BaseModel.model_fields_set": 2})
        from python_calls import PUBLIC_MODEL_METADATA_READS
        with patch.dict(PUBLIC_MODEL_METADATA_READS, {}, clear=True):
            closed = NativeCallCounter(ModuleType("metadata_fixture"))
        frame.f_code = getter.__code__
        self.assertIsNone(closed._allowed_model_metadata_read(frame))

    def test_metadata_getter_does_not_allow_child_computation_or_repeated_reads(self):
        from pydantic import BaseModel
        from types import SimpleNamespace
        getter = BaseModel.model_fields_set.fget
        counter = NativeCallCounter(ModuleType("metadata_fixture"))
        class MetadataModel(BaseModel):
            value: int = 0
        model = MetadataModel.model_construct()
        frame = SimpleNamespace(f_code=getter.__code__, f_locals={"self": model},
                                f_globals=getter.__globals__, f_back=None)
        counter.active = True
        counter._profile(frame, "call", None)
        self.assertNotIn(id(frame), counter.allowed_frames)
        counter._profile(frame, "c_call", abs)
        counter._profile(frame, "call", None)
        self.assertEqual(counter.result()["violation_count"], 2)
        self.assertEqual({row["function"] for row in counter.result()["violations"]},
                         {"abs", "model_fields_set"})

    def test_timezone_configuration_is_exact_once_and_never_allows_computation(self):
        from kerykeion import _native
        import zoneinfo
        class Callback:
            def __init__(self, repetitions=1, key="TZPATH"):
                self.repetitions, self.key = repetitions, key
            def __str__(self):
                for _ in range(self.repetitions):
                    try:
                        getattr(zoneinfo, self.key)
                    except AttributeError:
                        pass
                return "tropical"
        for enabled, repeats, key, rejected in (
            (False, 1, "TZPATH", 1), (True, 1, "TZPATH", 0),
            (True, 2, "TZPATH", 1), (True, 1, "unknown_key", 1),
        ):
            with self.subTest(enabled=enabled, repeats=repeats, key=key):
                admitted = ("zoneinfo.TZPATH",) if enabled else ()
                with NativeCallCounter(_native, public_configuration_reads=admitted) as counter:
                    counter.call(_native.utility_strip_controls, value=Callback(repeats, key))
                report = counter.result()
                getters = sum(row["count"] for row in report["violations"]
                              if row["module"] == "zoneinfo" and row["function"] == "__getattr__")
                self.assertEqual(getters, rejected)
                self.assertLessEqual(report["public_configuration_reads"].get("zoneinfo.TZPATH", 0), 1)
        def computation(name):
            return abs(-2)
        fake = FunctionType(computation.__code__, {"__name__": "zoneinfo", "abs": abs})
        with patch.object(zoneinfo, "__getattr__", fake):
            with NativeCallCounter(_native, public_configuration_reads=("zoneinfo.TZPATH",)) as counter:
                counter.call(_native.utility_strip_controls, value=Callback())
        self.assertTrue(any(row["function"] == "abs" for row in counter.result()["violations"]))
        with self.assertRaises(ValueError):
            NativeCallCounter(_native, public_configuration_reads=("zoneinfo._tzpath",))

    def test_configuration_limit_is_per_verified_public_boundary(self):
        from types import SimpleNamespace
        from kerykeion import _native
        from kerykeion.utilities.core import safe_timezone
        import zoneinfo
        counter = NativeCallCounter(_native, public_configuration_reads=("zoneinfo.TZPATH",))
        counter.active = True
        counter.delegates.add(safe_timezone.__code__)
        boundary = SimpleNamespace(f_code=safe_timezone.__code__, f_globals=safe_timezone.__globals__,
                                   f_locals={}, f_back=None)
        getter = SimpleNamespace(f_code=zoneinfo.__getattr__.__code__, f_globals=zoneinfo.__getattr__.__globals__,
                                 f_locals={"name": "TZPATH"}, f_back=boundary)
        for _ in range(2):
            counter._profile(boundary, "call", None)
            counter._profile(getter, "call", None)
            counter._profile(getter, "return", None)
            counter._profile(boundary, "return", None)
        self.assertEqual(counter.result()["violation_count"], 0)
        self.assertEqual(counter.result()["public_configuration_reads"], {"zoneinfo.TZPATH": 2})
        counter._profile(boundary, "call", None)
        counter._profile(getter, "call", None)
        counter._profile(getter, "return", None)
        counter._profile(getter, "call", None)
        self.assertEqual(counter.result()["violation_count"], 1)

    def test_counter_keeps_original_native_caller_frame(self):
        from kerykeion import _native
        from kerykeion.utilities.core import safe_timezone
        with NativeCallCounter(_native) as counter:
            result = counter.call(safe_timezone, "Europe/London")
        self.assertEqual(result.key, "Europe/London")
        self.assertTrue(counter.result()["coverage_passed"])


if __name__ == "__main__":
    unittest.main()
