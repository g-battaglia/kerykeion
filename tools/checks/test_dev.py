"""Exercise the offline contributor entry point. Usage: python -m unittest tools.checks.test_dev."""

import io
import json
import re
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr
from pathlib import Path
from unittest.mock import patch
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from tools import dev


class DevCommands(unittest.TestCase):
    def run_dev(self, *args):
        with redirect_stderr(io.StringIO()) as stderr:
            status = dev.main(args)
        return status, stderr.getvalue()

    def test_quick_is_not_recursive_and_does_not_build(self):
        # Never actually dispatch another unittest discovery from this test.
        with patch.object(subprocess, "run") as invoke:
            status, log = self.run_dev("verify", "--level", "quick", "--dry-run")
            invoke.assert_not_called()
        self.assertEqual(status, 0)
        self.assertIn("facade_budget.py --strict", log)
        self.assertIn("tools.rust_core.architecture --strict", log)
        self.assertIn("cli_package_contents.py", log)
        self.assertNotIn("maturin build", log)

    def test_dry_run_never_executes_or_creates_a_directory(self):
        with patch.object(subprocess, "run") as invoke, patch.object(tempfile, "mkdtemp") as create:
            status, log = self.run_dev("test", "--scope", "python", "--dry-run")
        invoke.assert_not_called()
        create.assert_not_called()
        self.assertEqual(status, 0)
        self.assertEqual(log.count("maturin build --release --offline --locked -j 2"), 2)
        self.assertIn("--installed-native-sha256", log)
        self.assertLess(log.index("--smoke-only"), log.index("--require-native-exports"))
        self.assertLess(log.index("--require-native-exports"), log.index("--child"))
        # The wheels are checked without NumPy, which only the later tests use.
        numpy = log.index("numpy==")
        self.assertLess(log.index("--require-native-exports"), numpy)
        self.assertLess(numpy, log.index("--child"))
        self.assertIn("--native-sha256 '<installed-native-sha256>'", log)
        self.assertIn("--rss-limit-mib 12288", log)

    def test_geometry_builds_the_selected_probe_only_for_its_own_child(self):
        with patch.object(subprocess, "run") as invoke:
            status, log = self.run_dev(
                "test", "--scope", "python", "--file", "test_aspect_geometry_pair2.py", "--dry-run",
            )
        invoke.assert_not_called()
        self.assertEqual(status, 0)
        probe = "cargo build -p kerykeion-backend-libephemeris --example aspect_geometry_lib --offline --locked -j 2"
        self.assertIn(probe, log)
        self.assertLess(log.index(probe), log.index("--child"))
        self.assertNotIn("aspect_geometry_swiss", log)

        run = dev.Run(True)
        with patch.object(run, "command") as invoke, redirect_stderr(io.StringIO()):
            run.build()
            run.python_tests("test_aspect_geometry_pair2.py")
            expected = dev.TARGET / "debug/examples" / ("aspect_geometry_lib" + dev.EXE)
            self.assertEqual(invoke.call_args.kwargs["env"]["KERYKEION_GEOMETRY_PROBE"], str(expected))
            invoke.reset_mock()
            run.python_tests("test_public_degnorm.py")
            invoke.assert_called_once()
            self.assertNotIn("KERYKEION_GEOMETRY_PROBE", invoke.call_args.kwargs["env"])

    def test_pyo3_builds_before_running_embedded_python(self):
        with patch.object(subprocess, "run") as invoke:
            status, log = self.run_dev(
                "test", "--scope", "pyo3", "--leb-data-dir", "test data",
                "--constraints", "requirements.txt", "--dry-run",
            )
        invoke.assert_not_called()
        self.assertEqual(status, 0)
        self.assertLess(log.index("--smoke-only"), log.index("cargo test -p kerykeion-python --lib"))
        self.assertIn("--offline --locked -j 2", log)
        self.assertNotIn("--child", log)

    def test_pyo3_requires_all_base_groups_before_building(self):
        with tempfile.TemporaryDirectory() as folder, patch.object(dev.Run, "build") as build:
            images = Path(folder) / "leb"
            images.mkdir()
            for group in ("core", "asteroids", "exotics"):
                (images / f"base_{group}.leb2").write_bytes(b"fixture")
            (images / "base_apogee.leb2").touch()
            status, log = self.run_dev("test", "--scope", "pyo3", "--leb-data-dir", folder)
            self.assertEqual(status, 1)
            self.assertIn("base_apogee.leb2", log)
            build.assert_not_called()

    def test_installed_fixtures_do_not_require_a_developer_home(self):
        # The owned scope imports these modules in installed-wheel children.
        # A literal checkout or interpreter bypasses the caller's oracle inputs.
        home = re.compile(r'''["'](?:/Users/|/home/|[a-zA-Z]:[\\/]+Users[\\/]+)''')
        fixtures = dev.ROOT / "tests/python_compatibility"
        offenders = [
            path.name
            for path in sorted(fixtures.glob("*.py"))
            if home.search(path.read_text(encoding="utf-8"))
        ]
        self.assertEqual(offenders, [], "Select oracle inputs via compatibility_paths or the environment")

    def test_invalid_or_empty_selection_cannot_turn_green(self):
        for args in [
            ("test",),
            ("test", "--scope", "python", "--file", ""),
            ("test", "--scope", "python", "--file", "../test_example.py"),
            ("verify", "--level", "full"),
            ("check", "--unknown"),
            ("test", "--scope", "cli", "--constraints", "ignored.txt"),
            ("test", "--scope", "pyo3"),
            ("test", "--scope", "pyo3", "--leb-data-dir", "data", "--idle-confirmed"),
            ("test", "--scope", "python", "--leb-data-dir", "ignored"),
        ]:
            with self.subTest(args=args), self.assertRaises(SystemExit) as exc:
                self.run_dev(*args)
            self.assertEqual(exc.exception.code, 2)

    def test_setup_refuses_global_install(self):
        with patch.object(sys, "prefix", sys.base_prefix), patch.object(subprocess, "run") as invoke:
            self.assertEqual(self.run_dev("setup")[0], 1)
            invoke.assert_not_called()

    def test_cli_tests_refuse_an_unverified_binary_override(self):
        with (
            patch.dict(dev.os.environ, KERYKEION_TEST_CLI_BINARY="other/build/kerykeion"),
            patch.object(subprocess, "run") as invoke,
        ):
            status, log = self.run_dev("test", "--scope", "cli")
        self.assertEqual(status, 1)
        self.assertIn("Unset KERYKEION_TEST_CLI_BINARY", log)
        invoke.assert_not_called()

    def test_installed_tests_receive_the_verified_cli_not_an_inherited_path(self):
        with tempfile.TemporaryDirectory() as folder, patch.dict(
            dev.os.environ, KERYKEION_TEST_CLI_BINARY="foreign", KERYKEION_TEST_CLI_SHA256="stale"
        ):
            run = dev.Run(False)
            root = Path(folder)
            run.out = root / "RUN"
            wheels = root / "wheels"
            wheels.mkdir()
            cli = root / "venv" / dev.BIN / ("kerykeion" + dev.EXE)
            native = root / "venv/site-packages/kerykeion/_native.so"
            for name, binary in (("kerykeion_cli", cli), ("kerykeion", native)):
                binary.parent.mkdir(parents=True)
                binary.write_bytes(name.encode())
                with ZipFile(wheels / f"{name}-test.whl", "w") as wheel:
                    wheel.write(binary, f"package/{binary.name}")
            with (
                patch.object(tempfile, "mkdtemp", return_value=folder),
                patch.object(dev, "require_space"),
                patch.object(dev, "source_id", return_value="synthetic"),
                patch.object(run, "command") as invoke,
                redirect_stderr(io.StringIO()),
            ):
                run.build()
                run.python_tests("test_cli_birth_diagnostics.py")
            env = invoke.call_args.kwargs["env"]
            self.assertEqual(env.get("KERYKEION_TEST_CLI_BINARY"), str(cli))
            self.assertEqual(env.get("KERYKEION_TEST_CLI_SHA256"), dev.sha256(cli))

    def test_pyo3_uses_only_the_verified_wheel_site_and_selected_image(self):
        with tempfile.TemporaryDirectory(prefix="binding tests ") as folder, patch.dict(
            dev.os.environ, PYTHONPATH="foreign", PYTHONHOME="foreign", KERYKEION_LEB_FILE="wrong"
        ):
            run = dev.Run(False)
            run.out = Path(folder)
            run.native_path = run.out / "venv/site-packages/kerykeion/_native.so"
            run.native_path.parent.mkdir(parents=True)
            run.native_path.write_bytes(b"release")
            run.native = dev.sha256(run.native_path)
            run.inputs = "verified"
            image = run.out / "selected data/leb/base_core.leb2"
            with patch.object(run, "command") as invoke, patch.object(dev, "source_id", return_value=run.inputs):
                run.pyo3_tests(image)
                env = invoke.call_args.kwargs["env"]
                self.assertEqual(env["PYTHONPATH"], str(run.native_path.parent.parent))
                self.assertNotIn("PYTHONHOME", env)
                self.assertEqual(env["PYTHONNOUSERSITE"], "1")
                self.assertEqual(env["KERYKEION_LEB_FILE"], str(image))
                self.assertTrue(invoke.call_args.kwargs["heavy"])
                run.native_path.write_bytes(b"different")
                with self.assertRaisesRegex(ValueError, "changed"):
                    run.pyo3_tests(image)
                invoke.assert_called_once()

    def test_watchdog_exit_propagates(self):
        with (
            patch.object(dev, "require_space"),
            patch.object(subprocess, "run", side_effect=subprocess.CalledProcessError(13, "cargo")),
        ):
            self.assertEqual(self.run_dev("test", "--scope", "cli")[0], 13)

    def test_disk_and_data_checks_precede_build(self):
        with tempfile.TemporaryDirectory() as folder, patch.object(dev.Run, "build") as build:
            status, log = self.run_dev("bench", "--idle-confirmed", "--leb-data-dir", folder)
            self.assertEqual(status, 1)
            self.assertIn("base_core.leb2", log)
            build.assert_not_called()
        with patch.object(dev.shutil, "disk_usage") as space, patch.object(subprocess, "run") as invoke:
            space.return_value.free = 20 * 2**30 - 1
            self.assertEqual(self.run_dev("test", "--scope", "core")[0], 1)
            invoke.assert_not_called()

    def test_doctor_fails_when_locked_sdk_is_not_cached(self):
        pin = dev.tomllib.loads((dev.ROOT / "rust-toolchain.toml").read_text())["toolchain"]["channel"]
        with (
            patch.object(dev, "require_space"),
            patch.object(dev.shutil, "which", return_value="available"),
            patch.object(subprocess, "check_output", return_value=f"rustc {pin}"),
            patch.object(subprocess, "run", side_effect=subprocess.CalledProcessError(101, "cargo")) as run,
        ):
            self.assertEqual(self.run_dev("doctor")[0], 101)
            self.assertEqual(run.call_args.args[0][:4], ["cargo", "metadata", "--locked", "--offline"])

    def test_full_dry_run_uses_the_pinned_dependencies_and_all_gates(self):
        status, log = self.run_dev(
            "verify",
            "--level",
            "full",
            "--dry-run",
            "--idle-confirmed",
            "--leb-data-dir",
            "data",
            "--baseline",
            "prior",
        )
        self.assertEqual(status, 0)
        self.assertIn(str(dev.ORACLE / "requirements.txt"), log)
        self.assertIn("numpy --constraint", log)
        self.assertEqual(log.count("--leb-file"), 2)
        self.assertIn(str(Path("data/leb/base_core.leb2").resolve()), log)
        for step in (
            "cargo clippy",
            "cargo doc",
            "--scope critical",
            "--scope owned",
            "snapshot/compare.py",
            "snapshot/bench.py capture",
        ):
            self.assertIn(step, log)

    def test_explicit_oracle_controls_constraints_and_requires_full(self):
        root = Path("separate export").resolve()
        status, log = self.run_dev(
            "verify", "--level", "full", "--dry-run", "--idle-confirmed",
            "--leb-data-dir", "data", "--baseline", "prior", "--oracle-dir", str(root),
        )
        self.assertEqual(status, 0)
        self.assertIn(str(root / "requirements.txt"), log)
        self.assertNotIn(str(dev.ORACLE / "requirements.txt"), log)
        with self.assertRaises(SystemExit):
            self.run_dev("build", "--oracle-dir", str(root))

    def test_mixed_constraints_are_rejected_before_the_build(self):
        with tempfile.TemporaryDirectory() as folder, patch.object(dev.Run, "command") as invoke:
            path = Path(folder) / "requirements.txt"
            for entry in ("pyswisseph==2.10.3.2", "-c legacy.txt"):
                path.write_text(entry)
                status, log = self.run_dev("build", "--constraints", str(path))
                self.assertEqual(status, 1)
                self.assertIn(str(path), log)
            invoke.assert_not_called()

    def test_full_supplies_one_verified_sdk_identity_to_both_scopes(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            image = root / "selected data" / "leb" / "base_core.leb2"
            image.parent.mkdir(parents=True)
            image.write_bytes(b"fixture")
            run = dev.Run(False)
            run.out = root
            run.python = dev.interpreter(root / "venv")
            run.native = "a" * 64
            run.runtime = dev.environment(root)
            digest = "b" * 64
            with patch.object(run, "command") as invoke:
                run.full(root / "repository", root / "baseline", image, digest, root / "export")

            scopes = [call for call in invoke.call_args_list if "--scope" in call.args]
            self.assertEqual([call.args[call.args.index("--scope") + 1] for call in scopes], ["critical", "owned"])
            self.assertNotIn("KERYKEION_GEOMETRY_PROBE", scopes[0].kwargs["env"])
            expected = dev.TARGET / "debug/examples" / ("aspect_geometry_lib" + dev.EXE)
            self.assertEqual(scopes[1].kwargs["env"]["KERYKEION_GEOMETRY_PROBE"], str(expected))
            for call in scopes:
                env = call.kwargs["env"]
                self.assertEqual(env["KERYKEION_SOURCE_ROOT"], str(root / "export/source"))
                self.assertEqual(env["KERYKEION_SOURCE_PYTHON"], str(dev.interpreter(root / "export/venv")))
                self.assertEqual(call.args[call.args.index("--leb-file") + 1], image)
                self.assertEqual(env.get("KERYKEION_TEST_LEB_DIRECTORY"), str(image.parent))
                self.assertEqual(env.get("KERYKEION_TEST_TRACE_SPK_FILE"), str(image.parent.parent / "de440.bsp"))
                self.assertEqual(env.get("KERYKEION_TEST_LIB_SDK_NATIVE_SHA256"), digest)
                self.assertEqual(env.get("KERYKEION_TEST_SDK_NATIVE_SHA256"), digest)
                receipt = root / "oracle-inputs.json"
                self.assertEqual(env.get("KERYKEION_TEST_SDK_ADMISSION"), str(receipt))
                identity = json.loads(receipt.read_bytes())
                self.assertEqual(identity["source_backend"], {"backend": "libephemeris", "native_sha256": digest})
                self.assertEqual(identity["oracle_sdk_sha256"], digest)
                self.assertEqual(identity["base_core_sha256"], dev.sha256(image))
            # The candidate extension is not the reference SDK.
            self.assertNotIn("KERYKEION_TEST_SDK_ADMISSION", run.runtime)
            self.assertNotIn("KERYKEION_TEST_LEB_DIRECTORY", run.runtime)
            self.assertNotIn("KERYKEION_TEST_TRACE_SPK_FILE", run.runtime)

    def test_mismatched_oracle_is_not_imported(self):
        with (
            patch.object(dev, "verify_source", side_effect=ValueError("bad source")),
            patch.object(subprocess, "check_output") as invoke,
        ):
            with self.assertRaisesRegex(ValueError, "bad source"):
                dev.check_oracle(Path("repo"), Path("oracle"))
            invoke.assert_not_called()

    def test_oracle_requires_the_pinned_sdk_in_its_own_environment(self):
        with (
            tempfile.TemporaryDirectory() as tmp,
            patch.object(dev, "verify_source"),
            patch.object(subprocess, "check_output") as probe,
        ):
            oracle = Path(tmp) / "oracle"
            package = oracle / "source/kerykeion/__init__.py"
            sdk = oracle / "venv/sdk.so"
            sdk.parent.mkdir(parents=True)
            sdk.write_bytes(b"native")
            foreign = Path(tmp) / "sdk.so"
            foreign.write_bytes(b"native")
            probe.return_value = json.dumps([str(package), "4.1.0", str(sdk), ["libephemeris"]])
            self.assertEqual(dev.check_oracle(Path("repo"), oracle), sdk.resolve())
            probe.return_value = json.dumps([str(package), "4.1.0", str(sdk), ["pyswisseph"]])
            with self.assertRaisesRegex(ValueError, "forbidden"):
                dev.check_oracle(Path("repo"), oracle)
            probe.return_value = json.dumps([str(package), "4.0.0", str(sdk), []])
            with self.assertRaisesRegex(ValueError, "version"):
                dev.check_oracle(Path("repo"), oracle)
            probe.return_value = json.dumps([str(package), "4.1.0", str(foreign), []])
            with self.assertRaisesRegex(ValueError, "foreign SDK"):
                dev.check_oracle(Path("repo"), oracle)

    def test_wrong_installed_binary_rejected_even_with_matching_filename(self):
        with tempfile.TemporaryDirectory() as folder:
            binary = Path(folder) / "_native.so"
            wheel = Path(folder) / "candidate.whl"
            with ZipFile(wheel, "w") as archive:
                archive.writestr("kerykeion/_native.so", b"new")
            binary.write_bytes(b"old")
            with self.assertRaisesRegex(ValueError, "does not match"):
                dev.installed_hash(wheel, binary)
            binary.write_bytes(b"new")
            self.assertEqual(dev.installed_hash(wheel, binary), dev.sha256(binary))
