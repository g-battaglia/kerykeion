"""Installed calculation-mode admission and trace lifecycle checks."""

import argparse
import ast
import importlib.abc
import os
import subprocess
import sys
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from threading import Barrier

from tests.python_compatibility.test_public_factory_import_aliases import source_tree


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402

LEB_FILE = os.environ.get("KERYKEION_LEB_FILE")

SEED_JD = 2460111.0


def leb_available():
    return LEB_FILE is not None and Path(LEB_FILE).is_file()


def pinned_backend_exports():
    """Read only the pin's wildcard declaration, without importing Source."""
    return next(
        ast.literal_eval(node.value)
        for node in source_tree("kerykeion/ephemeris_backend/backend.py").body
        if isinstance(node, ast.Assign)
        and any(isinstance(target, ast.Name) and target.id == "__all__"
                for target in node.targets)
    )


class PublicEpheModesTests(unittest.TestCase):
    """Mode vocabulary and import-time name validation match the pin."""

    def test_valid_leb_modes_tuple_exact(self):
        self.assertEqual(backend.VALID_LEB_MODES, ("leb", "auto", "skyfield", "horizons"))
        from kerykeion.ephemeris_backend.backend import VALID_LEB_MODES
        self.assertIs(VALID_LEB_MODES, backend.VALID_LEB_MODES)
        self.assertEqual(backend.__all__, pinned_backend_exports())

    def observe_mode(self, raw):
        env = {key: value for key, value in os.environ.items()
               if not key.startswith(("KERYKEION_", "LIBEPHEMERIS_"))}
        env.update(KERYKEION_BACKEND="libephemeris", KERYKEION_LEB_MODE=raw,
                   LIBEPHEMERIS_NETWORK_POLICY="sealed")
        code = """import hashlib, importlib.util, sys
from pathlib import Path
package = Path(importlib.util.find_spec('kerykeion').origin).resolve().parent
assert package.is_relative_to(Path(sys.prefix).resolve())
expected = sys.argv[1]
if expected:
    native, = package.glob('_native*.so')
    assert hashlib.sha256(native.read_bytes()).hexdigest() == expected
from kerykeion.ephemeris_backend import backend
assert backend.ephe.selected_backend == 'leb'
print(backend.ephe.get_calc_mode())
"""
        return subprocess.run(
            [sys.executable, "-I", "-B", "-c", code, os.environ.get("KERYKEION_TEST_NATIVE_SHA256", "")],
            env=env, capture_output=True, text=True, timeout=30,
        )

    def test_resolve_leb_mode_names(self):
        for raw, expected in (("leb", "leb"), (" LEB\t", "leb"), ("AUTO", "auto"), (" auto ", "auto")):
            with self.subTest(raw=raw):
                observed = self.observe_mode(raw)
                self.assertEqual(observed.returncode, 0, observed.stderr)
                self.assertEqual(observed.stdout.strip(), expected)

    def test_resolve_leb_mode_rejects_unknown_names(self):
        for raw in ("", "   ", "bogus", "swisseph", "3"):
            with self.subTest(raw=raw):
                observed = self.observe_mode(raw)
                self.assertNotEqual(observed.returncode, 0)
                self.assertIn(f"Invalid KERYKEION_LEB_MODE={raw.strip()!r}", observed.stderr)
                self.assertIn(str(backend.VALID_LEB_MODES), observed.stderr)

    def test_resolve_leb_mode_refuses_unservable_modes_explicitly(self):
        """Check public admission of the connected native modes."""
        for raw, expected in (("skyfield", "skyfield"), (" SKYFIELD ", "skyfield"),
                              ("horizons", "horizons"), (" HORIZONS\t", "horizons")):
            with self.subTest(raw=raw):
                observed = self.observe_mode(raw)
                self.assertEqual(observed.returncode, 0, observed.stderr)
                self.assertEqual(observed.stdout.strip(), expected)

    def test_invalid_env_blocks_import_with_source_message(self):
        observed = self.observe_mode("bogus")
        self.assertNotEqual(observed.returncode, 0)
        self.assertIn("Invalid KERYKEION_LEB_MODE='bogus'", observed.stderr)

    def test_skyfield_env_refuses_without_silent_substitution(self):
        """Import stays lazy; the actual native owner retains explicit Skyfield."""
        kernel = Path(os.environ["KERYKEION_TEST_TRACE_SPK_FILE"]).resolve(strict=True)
        self.assertEqual(kernel.name, "de440.bsp")
        self.assertEqual(kernel.stat().st_size, 119_799_808)
        env = {key: value for key, value in os.environ.items()
               if not key.startswith(("KERYKEION_", "LIBEPHEMERIS_"))
               or key in ("KERYKEION_TEST_INSTALLED_PREFIX", "KERYKEION_TEST_NATIVE_SHA256")}
        env.update(
            KERYKEION_BACKEND="libephemeris",
            KERYKEION_LEB_MODE="skyfield",
            LIBEPHEMERIS_PRECISION="medium",
            LIBEPHEMERIS_DATA_DIR=str(kernel.parent),
            LIBEPHEMERIS_NETWORK_POLICY="allow",
        )
        code = r"""
import hashlib
import importlib.abc
import importlib.util
import os
import sys
from pathlib import Path
class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError('forbidden Python engine import: ' + fullname)
        return None
sys.meta_path.insert(0, RejectPythonAstronomy())
package = Path(importlib.util.find_spec('kerykeion').origin).resolve().parent
prefix = os.environ.get('KERYKEION_TEST_INSTALLED_PREFIX')
expected = os.environ.get('KERYKEION_TEST_NATIVE_SHA256')
if prefix is not None or expected is not None:
    assert prefix and expected
    assert Path(prefix).resolve() == Path(sys.prefix).resolve()
    assert package.is_relative_to(Path(prefix).resolve())
    extensions = list(package.glob('_native*.so'))
    assert len(extensions) == 1
    assert hashlib.sha256(extensions[0].read_bytes()).hexdigest() == expected
from kerykeion.ephemeris_backend import backend
assert backend.BACKEND_NAME == 'libephemeris'
assert backend.ephe.selected_backend == 'leb'
assert backend.ephe.get_calc_mode() == 'skyfield'
assert backend.ephe.data_identity()['data_path'] is None
backend.ephe.calc_ut(2451545.0, 0, backend.ephe.FLG_SWIEPH)
identity = backend.ephe.data_identity()
assert identity['source'] == identity['requested_source'] == 'jpl'
assert identity['data_path'] == identity['requested_data_path'] == str(
    Path(os.environ['LIBEPHEMERIS_DATA_DIR']) / 'de440.bsp')
assert identity['source_is_requested'] is True
assert backend.ephe.data_identity() == identity
assert backend.ephe.get_network_policy() == 'allow'
backend.ephe.close()
"""
        completed = subprocess.run(
            [sys.executable, "-I", "-B", "-c", code],
            env=env,
            capture_output=True,
            text=True,
            timeout=120,
        )
        self.assertEqual(completed.returncode, 0, completed.stderr)


class PublicEpheTraceTests(unittest.TestCase):
    """Tracing channel is real on LEB and absent on analytical."""

    def select_leb(self):
        if not leb_available():
            self.skipTest("explicit LEB file required")
        backend.ephe.select_leb(LEB_FILE)

    def test_ephemeris_trace_exported(self):
        """The named native service does not widen the pinned wildcard surface."""
        from kerykeion.ephemeris_backend.backend import ephemeris_trace
        self.assertIs(ephemeris_trace, backend.ephemeris_trace)
        self.assertTrue(callable(ephemeris_trace))
        self.assertEqual(backend.__all__, pinned_backend_exports())

    def test_analytical_has_no_tracing_channel(self):
        backend.ephe.select_analytical()
        with self.assertRaises(AttributeError):
            backend.ephe.start_tracing()
        with self.assertRaises(AttributeError):
            backend.ephe.get_trace_results()
        with self.assertRaises(AttributeError):
            backend.ephe.reset_tracing(1)

    def test_ephemeris_trace_yields_none_without_channel(self):
        backend.ephe.select_analytical()
        with backend.ephemeris_trace() as token:
            self.assertIsNone(token)

    def test_leb_trace_records_real_labels(self):
        self.select_leb()
        token = backend.ephe.start_tracing()
        try:
            self.assertIsInstance(token, int)
            self.assertEqual(backend.ephe.get_trace_results(), {})
            backend.ephe.calc_ut(SEED_JD, 0)
            self.assertEqual(backend.ephe.get_trace_results(), {0: "LEB"})
            backend.ephe.calc_ut(SEED_JD, 1)
            self.assertEqual(backend.ephe.get_trace_results(), {0: "LEB", 1: "LEB"})
        finally:
            self.assertTrue(backend.ephe.reset_tracing(token))
        self.assertEqual(backend.ephe.get_trace_results(), {})
        # A stale token resets nothing and reports False, never fails.
        self.assertFalse(backend.ephe.reset_tracing(token))

    def test_trace_snapshot_is_a_plain_dict_copy(self):
        self.select_leb()
        with backend.ephemeris_trace():
            backend.ephe.calc_ut(SEED_JD, 0)
            snapshot = backend.ephe.get_trace_results()
        self.assertEqual(snapshot, {0: "LEB"})
        snapshot[0] = "forged"
        snapshot[99] = "forged"
        self.select_leb()
        with backend.ephemeris_trace():
            backend.ephe.calc_ut(SEED_JD, 0)
            self.assertEqual(backend.ephe.get_trace_results(), {0: "LEB"})

    def test_ephemeris_trace_scope_resets_on_exit_and_error(self):
        self.select_leb()
        with backend.ephemeris_trace() as token:
            self.assertIsInstance(token, int)
            backend.ephe.calc_ut(SEED_JD, 0)
            self.assertEqual(backend.ephe.get_trace_results(), {0: "LEB"})
        self.assertEqual(backend.ephe.get_trace_results(), {})
        with self.assertRaises(ValueError):
            with backend.ephemeris_trace():
                backend.ephe.calc_ut(SEED_JD, 0)
                raise ValueError("boom")
        self.assertEqual(backend.ephe.get_trace_results(), {})

    def test_nested_map_restores_parent_and_out_of_order_token_fails(self):
        self.select_leb()
        first = backend.ephe.start_tracing()
        try:
            backend.ephe.calc_ut(SEED_JD, 0)
            second = backend.ephe.start_tracing()
            try:
                # A child map is empty and cannot prematurely reset its parent.
                self.assertEqual(backend.ephe.get_trace_results(), {})
                backend.ephe.calc_ut(SEED_JD, 1)
                self.assertEqual(backend.ephe.get_trace_results(), {1: "LEB"})
                self.assertFalse(backend.ephe.reset_tracing(first))
                self.assertEqual(backend.ephe.get_trace_results(), {1: "LEB"})
            finally:
                self.assertTrue(backend.ephe.reset_tracing(second))
            self.assertEqual(backend.ephe.get_trace_results(), {0: "LEB"})
            backend.ephe.calc_ut(SEED_JD, 1)
            self.assertEqual(backend.ephe.get_trace_results(), {0: "LEB", 1: "LEB"})
        finally:
            backend.ephe.reset_tracing(first)
        self.assertEqual(backend.ephe.get_trace_results(), {})

    def test_foreign_numeric_token_does_not_close_an_overlapping_worker_scope(self):
        self.select_leb()
        tokens = [None, None]
        opened = Barrier(2, timeout=10)
        checked = Barrier(2, timeout=10)

        def worker(slot):
            token = backend.ephe.start_tracing()
            try:
                tokens[slot] = token
                opened.wait()
                foreign = backend.ephe.reset_tracing(tokens[1 - slot])
                checked.wait()
            finally:
                own = backend.ephe.reset_tracing(token)
            return token, foreign, own

        with ThreadPoolExecutor(max_workers=2) as pool:
            first = pool.submit(worker, 0)
            second = pool.submit(worker, 1)
            first_token, first_foreign, first_own = first.result()
            second_token, second_foreign, second_own = second.result()
        self.assertNotEqual(first_token, second_token)
        self.assertEqual((first_foreign, first_own, second_foreign, second_own),
                         (False, True, False, True))

    def test_failed_native_read_preserves_nested_trace_and_parent(self):
        self.select_leb()
        with backend.ephemeris_trace() as parent:
            backend.ephe.calc_ut(SEED_JD, 0)
            before = backend.ephe.get_trace_results()
            self.assertEqual(before, {0: "LEB"})
            with backend.ephemeris_trace() as child:
                self.assertNotEqual(child, parent)
                backend.ephe.calc_ut(SEED_JD, 1)
                # A rejected body must not register a successful read in either scope.
                with self.assertRaises(backend.ephe.UnknownBodyError) as raised:
                    backend.ephe.calc_ut(SEED_JD, 999999)
                self.assertEqual(raised.exception.body_id, 999999)
                self.assertEqual(raised.exception.args, ("body 999999 not in LEB file",))
                self.assertEqual(backend.ephe.get_trace_results(), {1: "LEB"})
            self.assertEqual(backend.ephe.get_trace_results(), before)
            backend.ephe.calc_ut(SEED_JD, 1)
            self.assertEqual(backend.ephe.get_trace_results(), {0: "LEB", 1: "LEB"})
        self.assertEqual(backend.ephe.get_trace_results(), {})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, default=LEB_FILE)
    args, rest = parser.parse_known_args()
    LEB_FILE = str(args.leb_file) if args.leb_file else None
    unittest.main(argv=[sys.argv[0], *rest])
