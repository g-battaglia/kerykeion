"""Each run compares one explicitly declared real backend on both sides."""

import json
from pathlib import Path
import tempfile
import unittest

from tools.perf import run as perf


class BackendReferencePolicyTests(unittest.TestCase):
    def test_default_manifest_uses_libephemeris_on_every_case(self):
        manifest = perf.load_manifest(perf.MANIFEST)
        self.assertEqual(manifest["backend"], "libephemeris")
        self.assertTrue(manifest["cases"])
        self.assertEqual({case["source_backend"] for case in manifest["cases"]}, {"libephemeris"})

    def test_case_reason_cannot_substitute_another_engine(self):
        manifest = perf.load_manifest(perf.MANIFEST)
        manifest["cases"][0]["source_backend"] = "swisseph"
        manifest["cases"][0]["source_backend_reason"] = "The selected engine operation is unavailable"
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "manifest.json"
            path.write_text(json.dumps(manifest))
            with self.assertRaisesRegex(ValueError, "must use the manifest backend"):
                perf.load_manifest(path)

    def test_explicit_swiss_manifest_is_refused(self):
        manifest = perf.load_manifest(perf.MANIFEST)
        manifest["backend"] = "swisseph"
        for case in manifest["cases"]:
            case["source_backend"] = "swisseph"
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "manifest.json"
            path.write_text(json.dumps(manifest))
            with self.assertRaisesRegex(ValueError, "unknown manifest backend"):
                perf.load_manifest(path)

    def test_real_worker_environment_preserves_selection_and_coverage(self):
        default = perf.isolated_environment()
        self.assertEqual(default["KERYKEION_BACKEND"], "libephemeris")
        self.assertEqual(default["LIBEPHEMERIS_PRECISION"], "extended")
        self.assertEqual(default["LIBEPHEMERIS_NETWORK_POLICY"], "sealed")
        with self.assertRaisesRegex(ValueError, "unknown real backend"):
            perf.isolated_environment("swisseph")
        with self.assertRaisesRegex(ValueError, "unknown real backend"):
            perf.isolated_environment("unavailable")

    def test_selected_data_configuration_reaches_every_child(self):
        args = perf.parser().parse_args([
            "--source-root", "/snapshot", "--source-python", "/source/python",
            "--leb-data-dir", "/selected/data", "--leb-tier", "extended",
        ])
        case = perf.load_manifest(perf.MANIFEST)["cases"][0]
        command = perf.child_command(args, case, "source")
        self.assertEqual(command[command.index("--leb-data-dir") + 1], "/selected/data")
        self.assertEqual(command[command.index("--leb-tier") + 1], "extended")
        env = perf.worker_environment(args, case["source_backend"])
        self.assertEqual(env["LIBEPHEMERIS_DATA_DIR"], "/selected/data")
        self.assertEqual(env["KERYKEION_EPHE_PATH"], "/selected/data")

    def test_runtime_matching_refuses_cross_engine_or_data_comparisons(self):
        runtime = {"backend": "libephemeris", "backend_version": "4.0.0",
                   "leb_tier": "extended", "leb_data_dir": "/admitted/data"}
        perf.matching_runtime(runtime, dict(runtime))
        for name in runtime:
            with self.subTest(name=name), self.assertRaises(ValueError):
                perf.matching_runtime(runtime, dict(runtime, **{name: "different"}))


if __name__ == "__main__":
    unittest.main()
