"""Historical timings cannot be compared across changed workload definitions."""

import json
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock


class BenchmarkSamplingTests(unittest.TestCase):
    def setUp(self):
        from bench import perf

        self.method = perf.load_manifest(perf.MANIFEST)["method"]
        self.row = dict(status="ok", runtime={}, median_ns=100, spread_pct=10, sample_count=30,
                        repetitions=3000, sample_target_ns=100_000_000, elapsed_ns=3_000_000_000,
                        warmup_calls=3, warmup_elapsed_ns=2_000_000_000)

    def test_only_a_stable_attempt_can_supply_the_median(self):
        from bench import capture_row

        rejected = dict(self.row, median_ns=10, spread_pct=10.01)
        worker = Mock(side_effect=[rejected, self.row])
        accepted = capture_row(worker, self.method)
        self.assertEqual(accepted["median_ns"], 100)
        self.assertEqual([row["median_ns"] for row in accepted["attempt_samples"]], [10, 100])
        unstable = capture_row(Mock(return_value=rejected), self.method)
        self.assertEqual(unstable["status"], "unstable")
        self.assertNotIn("median_ns", unstable)
        self.assertEqual(len(unstable["attempt_samples"]), 2)

    def test_large_call_count_does_not_replace_batches_or_warmup(self):
        from bench import capture_row

        for key, value in (("sample_count", 29), ("warmup_calls", 2), ("sample_target_ns", 1),
                           ("elapsed_ns", 1_999_999_999), ("warmup_elapsed_ns", 1_999_999_999)):
            with self.subTest(field=key), self.assertRaisesRegex(ValueError, "Insufficient"):
                capture_row(Mock(return_value={**self.row, key: value}), self.method)

    def test_comparison_refuses_unstable_rows_and_flags_over_five_percent(self):
        from bench import compare

        directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        args = SimpleNamespace(baseline=directory / "old.json", candidate=directory / "new.json")
        metadata = dict(manifest_sha256="a" * 64, workloads_sha256="b" * 64,
                        platform={}, leb_tier="base", leb_data_dir="fixture")

        def receipt(**changes):
            return json.dumps(dict(metadata, rows={"case": dict(self.row, **changes)}))

        args.baseline.write_text(receipt())
        for median, status in ((105, 0), (106, 1)):
            args.candidate.write_text(receipt(median_ns=median))
            self.assertEqual(compare(args), status)
        for changes in ({"status": "unstable"}, {"spread_pct": 10.01}):
            args.candidate.write_text(receipt(**changes))
            with self.assertRaisesRegex(ValueError, "No stable timing"):
                compare(args)


class BenchmarkReceiptTests(unittest.TestCase):
    def test_require_the_same_workload_definition_on_both_sides(self):
        from bench import compare

        directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        args = SimpleNamespace(baseline=directory / "old.json", candidate=directory / "new.json")
        legacy = {"manifest_sha256": "a" * 64}
        current = dict(legacy, workloads_sha256="b" * 64)
        changed = dict(legacy, workloads_sha256="c" * 64)
        for before, after in ((legacy, current), (current, legacy), (legacy, legacy), (current, changed)):
            with self.subTest(before=before, after=after):
                args.baseline.write_text(json.dumps(before))
                args.candidate.write_text(json.dumps(after))
                with self.assertRaisesRegex(ValueError, "workloads_sha256"):
                    compare(args)
