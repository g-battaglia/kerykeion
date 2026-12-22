"""Exercise LEB input selection without requiring a data download or native build."""

import ast
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch


ROOT = Path(__file__).resolve().parents[2]
RUNNER = ROOT / "tools/run_python_tests.py"
PROBE = """\
import os
import unittest

# Capture at module load: test decorators and fixture defaults read this early.
selected = os.environ.get('KERYKEION_LEB_FILE')

class Selection(unittest.TestCase):
    def test_selected(self):
        self.assertEqual(selected, os.environ['EXPECTED_IMAGE'])
"""


class RunnerLebInputs(unittest.TestCase):
    def invoke(self, folder, expected, *args):
        """A new child must honor explicit inputs even with a competing environment value."""
        probe = folder / "test_selection.py"
        probe.write_text(PROBE, encoding="utf-8")
        env = {k: v for k, v in os.environ.items() if not k.startswith("KERYKEION_")}
        env.update(KERYKEION_LEB_FILE="inherited.leb2", EXPECTED_IMAGE=str(expected))
        return subprocess.run(
            [sys.executable, "-IB", RUNNER, "--child", probe, *args],
            env=env,
            cwd=folder,
            capture_output=True,
            text=True,
            timeout=30,
        )

    def test_public_fixtures_do_not_hardcode_the_home_image(self):
        # Installed tests run as modules, not as scripts. A __main__ override
        # cannot repair a home-only default already read by a skip decorator.
        fixtures = ROOT / "tests/python_compatibility"
        for path in sorted(fixtures.glob("test_public_*.py")):
            for node in ast.parse(path.read_bytes()).body:
                if not isinstance(node, ast.Assign) or not any(
                    isinstance(target, ast.Name) and target.id == "LEB_FILE"
                    for target in node.targets
                ):
                    continue
                expression = ast.unparse(node.value)
                if "Path.home()" in expression:
                    with self.subTest(path=path.name):
                        self.assertIn("KERYKEION_LEB_FILE", expression)

    def test_raw_fixtures_and_sdk_helpers_honor_the_selected_image(self):
        # Some raw tests call select_leb directly instead of declaring LEB_FILE.
        # A home path is valid only as the fallback of an explicit input read.
        fixtures = ROOT / "tests/python_compatibility"
        for path in sorted(fixtures.glob("*.py")):
            source = path.read_bytes()
            if b"base_core.leb2" not in source:
                continue
            tree = ast.parse(source)
            defaults = set()
            for node in ast.walk(tree):
                if isinstance(node, ast.BoolOp) and isinstance(node.op, ast.Or):
                    selection, *fallbacks = node.values
                elif isinstance(node, ast.Call):
                    selection, fallbacks = node, node.args[1:]
                else:
                    continue
                if (isinstance(selection, ast.Call) and selection.args
                        and isinstance(selection.args[0], ast.Constant)
                        and selection.args[0].value == "KERYKEION_LEB_FILE"
                        and ast.unparse(selection.func) == "os.environ.get"):
                    for fallback in fallbacks:
                        defaults.update(ast.walk(fallback))
            for node in ast.walk(tree):
                if (isinstance(node, ast.BinOp) and isinstance(node.op, ast.Div)
                        and isinstance(node.right, ast.Constant)
                        and node.right.value == ".libephemeris/leb/base_core.leb2"
                        and ast.unparse(node.left) == "Path.home()"):
                    with self.subTest(path=path.name, line=node.lineno):
                        self.assertTrue(node in defaults, "Use compatibility_paths.LEB_FILE")

    def test_cumulative_directory_selects_local_kernels_independently_of_single_image(self):
        paths = ROOT / "tests/python_compatibility/compatibility_paths.py"
        with tempfile.TemporaryDirectory() as tmp, patch.dict(os.environ):
            root = Path(tmp) / "selected data"
            image = Path(tmp) / "single" / "base_core.leb2"
            os.environ["KERYKEION_LEB_FILE"] = str(image)
            os.environ.pop("KERYKEION_TEST_LEB_DIRECTORY", None)
            self.assertEqual(runpy.run_path(str(paths))["INTEGRATION_DATA_ROOT"], Path.home() / ".libephemeris")

            # A missing kernel in the selected root must not trigger a home lookup.
            os.environ["KERYKEION_TEST_LEB_DIRECTORY"] = str(root / "leb")
            selected = runpy.run_path(str(paths))
            self.assertEqual(selected["INTEGRATION_DATA_ROOT"], root)
            self.assertEqual(selected["LEB_FILE"], image)

    def test_only_default_discovery_suites_start_without_matrix_overrides(self):
        # Copy just the runner: use synthetic fixtures at its two repository
        # paths and an external namesake without importing a candidate wheel.
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            runner = root / "tools/run_python_tests.py"
            runner.parent.mkdir()
            shutil.copyfile(RUNNER, runner)
            tests = root / "tests/python_compatibility"
            tests.mkdir(parents=True)
            overrides = {
                "LIBEPHEMERIS_PRECISION": "base",
                "LIBEPHEMERIS_DATA_DIR": "matrix data",
                "KERYKEION_LEB_CONFIG": "matrix.toml",
            }
            env = {k: v for k, v in os.environ.items() if not k.startswith("KERYKEION_")}
            env.update(overrides, KERYKEION_LEB_FILE="selected.leb2", LIBEPHEMERIS_NETWORK_POLICY="sealed")
            for path, defaults in (
                (tests / "test_public_leb_setup.py", True),
                (tests / "test_oracle_leb_parity.py", True),
                (tests / "test_oracle_rise_trans.py", False),
                (root / "test_public_leb_setup.py", False),
            ):
                with self.subTest(path=path):
                    expected = {} if defaults else overrides
                    path.write_text(
                        PROBE + f"\nassert {{k: os.environ[k] for k in {tuple(overrides)!r} if k in os.environ}} == {expected!r}\n"
                        "assert os.environ['LIBEPHEMERIS_NETWORK_POLICY'] == 'sealed'\n",
                        encoding="utf-8",
                    )
                    result = subprocess.run(
                        [sys.executable, "-IB", runner, "--child", path],
                        env=dict(env, EXPECTED_IMAGE="selected.leb2"), cwd=root,
                        capture_output=True, text=True, timeout=30,
                    )
                    self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                    self.assertEqual(json.loads(result.stdout)["tests"], 1)

    def test_child_resolves_explicit_image_before_import(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            image = folder / "selected image.leb2"
            image.write_bytes(b"path selection only")
            result = self.invoke(folder, image.resolve(), "--leb-file", image.name)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertEqual(json.loads(result.stdout)["tests"], 1)

    def test_child_inherits_parent_selection_when_option_is_absent(self):
        with tempfile.TemporaryDirectory() as tmp:
            result = self.invoke(Path(tmp), "inherited.leb2")
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertEqual(json.loads(result.stdout)["tests"], 1)

    def test_bad_image_path_never_runs_the_fixture(self):
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "empty.leb2").touch()
            for path in ("absent.leb2", ".", "empty.leb2"):
                with self.subTest(path=path):
                    result = self.invoke(
                        Path(tmp), "inherited.leb2", "--leb-file", path
                    )
                    self.assertEqual(
                        result.returncode, 2, result.stdout + result.stderr
                    )
                    self.assertIn("--leb-file", result.stderr)
                    self.assertEqual(result.stdout, "")
