"""Public raw position tuples, flags and lifecycle on selected engines."""

import importlib.abc
import inspect
import json
import math
import os
import subprocess
import sys
import unittest
from pathlib import Path


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402
from compatibility_paths import EPHE_DIR, LEB_FILE, SOURCE_PYTHON, real_backend  # noqa: E402
from failures import assert_same_failure, expect_public_failure, qualified_exception_class  # noqa: E402
from test_public_native_geometry_default import exact_words  # noqa: E402
from utc_sdk_support import SWISS_PYTHON, admitted_sdk_digest  # noqa: E402

JD = 2460111.0208333335
ORACLE_PYTHON = os.environ.get("KERYKEION_ORACLE_PYTHON", "")
ORACLE_SOURCE = os.environ.get("KERYKEION_ORACLE_SOURCE", "")
MAX_DELTA_DEG = 1e-9
SWISS_REQUESTS = [(0, flag) for flag in (2, 258, 512, 1024)] + [(1, 258), (9999, 258)]
SWISS_REFERENCE = inspect.getsource(qualified_exception_class) + r"""
import hashlib, json, pathlib, sys
import swisseph as sdk

data, digest, day, requests = sys.argv[1:]
native = pathlib.Path(sdk.__file__).resolve(strict=True)
assert native.is_relative_to(pathlib.Path(sys.prefix).resolve())
assert hashlib.sha256(native.read_bytes()).hexdigest() == digest
assert sdk.version == '2.10.03'
sdk.set_ephe_path(data)
result = []
for body, flags in json.loads(requests):
    try:
        words, served = sdk.calc_ut(float(day), body, (flags & ~7) | 4)
    except sdk.Error as error:
        result.append(['error', qualified_exception_class(type(error))])
    else:
        assert type(words) is tuple and len(words) == 6 and type(served) is int
        result.append(['value', [word.hex() for word in words], served])
print(json.dumps(result))
"""


def oracle_available():
    return bool(ORACLE_PYTHON and ORACLE_SOURCE) \
        and Path(ORACLE_PYTHON).is_file() \
        and (Path(ORACLE_SOURCE) / "kerykeion" / "__init__.py").is_file()


def leb_available():
    return LEB_FILE.is_file()


@unittest.skipUnless(real_backend() == "swisseph", "requires selected Swiss")
class PublicCalcUtFlagsTests(unittest.TestCase):
    """Positional/default calls, shape, speeds, errors and lifecycle."""

    @classmethod
    def setUpClass(cls):
        run = subprocess.run(
            [SWISS_PYTHON or str(SOURCE_PYTHON), "-I", "-B", "-c", SWISS_REFERENCE,
             EPHE_DIR, admitted_sdk_digest("swisseph"), str(JD), json.dumps(SWISS_REQUESTS)],
            check=True, capture_output=True, text=True, timeout=45,
        )
        rows = json.loads(run.stdout)
        cls.reference = dict(zip(SWISS_REQUESTS, rows, strict=True))

    def setUp(self):
        backend.ephe.select_analytical()
        backend.ephe.set_ephe_path(EPHE_DIR)

    def tearDown(self):
        backend.ephe.reopen()

    def assert_swiss_outcome(self, body, flags, read):
        expected = self.reference[body, flags]
        if expected[0] == "error":
            assert_same_failure(read, expected[1])
            return
        actual = read()
        words = tuple(float.fromhex(word) for word in expected[1])
        self.assertTrue(exact_words(actual) == exact_words((words, expected[2])),
                        "complete native position words or flags differ")
        return actual

    def test_positional_flags_shape(self):
        result = self.assert_swiss_outcome(0, 2, lambda: backend.ephe.calc_ut(JD, 0, backend.ephe.FLG_SWIEPH))
        self.assertIsInstance(result, tuple)
        self.assertEqual(len(result), 2)
        position, returned = result
        self.assertEqual(len(position), 6)
        self.assertIsInstance(returned, int)
        for value in position:
            self.assertIsInstance(value, float)
            self.assertTrue(math.isfinite(value))

    def test_default_flags_serve_speeds(self):
        position, _ = self.assert_swiss_outcome(0, 258, lambda: backend.ephe.calc_ut(JD, 0))
        self.assertNotEqual(
            (position[3], position[4], position[5]), (0.0, 0.0, 0.0))

    def test_explicit_swieph_zeroes_speeds_like_source(self):
        position, _ = self.assert_swiss_outcome(0, 2, lambda: backend.ephe.calc_ut(JD, 0, 2))
        self.assertEqual((position[3], position[4], position[5]),
                         (0.0, 0.0, 0.0))
        self.assert_swiss_outcome(0, 258, lambda: backend.ephe.calc_ut(JD, 0, 258))

    def test_moon_keyword_flags(self):
        position, _ = self.assert_swiss_outcome(1, 258, lambda: backend.ephe.calc_ut(JD, 1, flags=258))
        self.assertEqual(len(position), 6)
        self.assertTrue(all(math.isfinite(v) for v in position))

    def test_original_flag_bits_preserve_native_outcomes(self):
        for unserved in (512, 1024):
            self.assert_swiss_outcome(0, unserved, lambda: backend.ephe.calc_ut(JD, 0, unserved))

    def test_non_int_flags_rejected(self):
        with expect_public_failure(self, TypeError):
            backend.ephe.calc_ut(JD, 0, "2")

    def test_unknown_body_preserves_native_error(self):
        self.assert_swiss_outcome(9999, 258, lambda: backend.ephe.calc_ut(JD, 9999))

    def test_closed_handle_refuses(self):
        backend.ephe.close()
        with expect_public_failure(self, backend.EpheSessionClosedError):
            backend.ephe.calc_ut(JD, 0, 2)
        backend.ephe.reopen()
        self.assertTrue(
            math.isfinite(backend.ephe.calc_ut(JD, 0)[0][0]))

    def test_no_alternate_engine_acquisition(self):
        before = backend.ephe.data_identity()
        backend.ephe.calc_ut(JD, 0, 2)
        backend.ephe.calc_ut(JD, 1)
        after = backend.ephe.data_identity()
        self.assertEqual(before["engine"], after["engine"])
        self.assertEqual(after["source"], "analytical")
        self.assertFalse(any(
            name in sys.modules for name in ("libephemeris", "swisseph", "skyfield")))


@unittest.skipUnless(real_backend() == "libephemeris" and leb_available(),
                     "requires the selected Base LEB image")
class PublicLibCalcUtFlagsTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(LEB_FILE)
        self.addCleanup(backend.ephe.reopen)

    def test_explicit_leb_selection_serves_tuple(self):
        for body in (0, 1):
            for flags in (258, 2):
                result = backend.ephe.calc_ut(JD, body, flags)
                position, returned = result
                self.assertEqual(returned, flags)
                self.assertEqual(len(position), 6)
        self.assertEqual(backend.ephe.calc_ut(JD, 0)[-1], 258)

    @unittest.skipUnless(oracle_available(), "requires the provisioned 3.2.1 oracle")
    def test_leb_matches_pinned_oracle(self):
        driver = (
            "import json, sys\n"
            f"sys.path.insert(0, {ORACLE_SOURCE!r})\n"
            "import libephemeris\n"
            "assert libephemeris.__version__ == '3.2.1'\n"
            f"libephemeris.set_leb_file({str(LEB_FILE)!r})\n"
            "libephemeris.set_calc_mode('leb')\n"
            f"out = {{}}\n"
            f"for _body in (0, 1):\n"
            f"    for _flags in (258, 2):\n"
            f"        _pos, _ret = libephemeris.calc_ut({JD!r}, _body, _flags)\n"
            "        out[f'{_body}/{_flags}'] = "
            "{'pos': list(_pos), 'ret': _ret}\n"
            "print(json.dumps(out))\n"
        )
        oracle_env = {k: v for k, v in os.environ.items()
                      if not k.startswith("KERYKEION_")}
        completed = subprocess.run(
            [ORACLE_PYTHON, "-c", driver], capture_output=True, text=True,
            timeout=300, env=oracle_env,
        )
        self.assertEqual(completed.returncode, 0, completed.stderr[-2000:])
        oracle = json.loads(completed.stdout)
        worst = 0.0
        for key, expected in sorted(oracle.items()):
            body, flags = (int(part) for part in key.split("/"))
            result = backend.ephe.calc_ut(JD, body, flags)
            self.assertEqual(result[1], expected["ret"], key)
            deltas = [abs(got - want)
                      for got, want in zip(result[0], expected["pos"], strict=True)]
            worst = max(worst, max(deltas))
            for delta in deltas:
                self.assertLessEqual(delta, MAX_DELTA_DEG, key)
        print(f"\ncalc_ut oracle: cases={len(oracle)}, max_delta_deg={worst:.3e}")


if __name__ == "__main__":
    unittest.main()
