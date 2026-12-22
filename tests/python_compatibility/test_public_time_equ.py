"""Equation of time against the selected native SDK and public owner lifecycle."""

import inspect
import json
import math
import os
from pathlib import Path
import struct
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import expect_public_failure
from utc_sdk_support import LIB_PYTHON, SWISS_PYTHON, sdk_digest

from kerykeion import _native
from kerykeion.ephemeris_backend import backend

DATA = Path(os.environ.get("KERYKEION_LEB_FILE", Path.home() / ".libephemeris/leb/base_core.leb2"))
SWISS_DATA = Path(os.environ.get("SWISSEPH_EPHE_DIR", Path.home() / ".kerykeion/sweph"))
DAY = 2451545.0
DAYS = (2415020.5, 2441317.5, DAY, 2451575.0, 2451855.0,
        2457754.499996, 2460111.0208333335, 2464328.5)

WORKER = """
import hashlib, importlib, json, struct, sys
from pathlib import Path
engine, sha256, data, days = sys.argv[1:]
sdk = importlib.import_module(engine)
native = importlib.import_module('libephemeris._core') if engine == 'libephemeris' else sdk
path = Path(native.__file__).resolve(strict=True)
assert path.is_relative_to(Path(sys.prefix).resolve())
assert hashlib.sha256(path.read_bytes()).hexdigest() == sha256
if engine == 'libephemeris':
    sdk.set_calc_mode('leb')
    sdk.set_network_policy('sealed')
    sdk.set_leb_file(data)
else:
    sdk.set_ephe_path(data)
print(json.dumps([struct.pack('!d', sdk.time_equ(day)).hex() for day in json.loads(days)]))
"""


class PublicTimeEquTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.lib = backend.BACKEND_NAME == "libephemeris"
        cls.expected = cls.sdk_values(DATA if cls.lib else SWISS_DATA, DAYS)

    @classmethod
    def sdk_values(cls, data, days):
        python = LIB_PYTHON if cls.lib else SWISS_PYTHON
        child = subprocess.run(
            [python, "-I", "-B", "-c", WORKER,
             backend.BACKEND_NAME, sdk_digest(backend.BACKEND_NAME),
             str(data), json.dumps(days)],
            capture_output=True, text=True, timeout=60,
        )
        if child.returncode:
            raise RuntimeError(f"identified equation-of-time SDK worker failed: {child.stderr}")
        return dict(zip(days, json.loads(child.stdout), strict=True))

    def setUp(self):
        if self.lib:
            backend.ephe.select_leb(str(DATA))
        else:
            backend.ephe.select_analytical()
            backend.ephe.set_ephe_path(str(SWISS_DATA))

    def assert_native_day(self, day):
        result = backend.ephe.time_equ(day)
        self.assertIs(type(result), float)
        self.assertEqual(struct.pack("!d", result).hex(), self.expected[day])

    def test_free_required_day_name(self):
        keyword = "jd" if self.lib else "tjdut"
        self.assertEqual(list(inspect.signature(backend.ephe.time_equ).parameters), [keyword])
        self.assertEqual(backend.ephe.time_equ(**{keyword: DAY}), backend.ephe.time_equ(DAY))
        with expect_public_failure(self, TypeError):
            backend.ephe.time_equ()

    def test_exact_sdk_results(self):
        for day in DAYS:
            with self.subTest(day=day):
                self.assert_native_day(day)

    def test_nonfinite_days_are_refused(self):
        if self.lib:
            for day in (math.nan, math.inf, -math.inf):
                with self.subTest(day=day), expect_public_failure(self, ValueError):
                    backend.ephe.time_equ(day)
        else:
            # Swiss's published checked adapter refuses a nonfinite UT1 day.
            with expect_public_failure(self, _native.NativeCalculationError):
                backend.ephe.time_equ(math.inf)
        self.assert_native_day(DAY)

    def test_closed_handle_refuses_and_reopens(self):
        self.assert_native_day(2460111.0208333335)
        backend.ephe.close()
        with expect_public_failure(self, backend.EpheSessionClosedError):
            backend.ephe.time_equ(DAY)
        backend.ephe.reopen()
        self.assert_native_day(DAY)

    def test_nonnumeric_days_are_refused(self):
        for invalid in ([], None, "2451545.0"):
            with self.subTest(invalid=invalid), expect_public_failure(self, TypeError):
                backend.ephe.time_equ(invalid)
        self.assert_native_day(DAY)

    def test_swiss_analytical_equation_of_time_without_ephemeris_files(self):
        if self.lib:
            self.skipTest("requires the explicit Swiss analytical selection")
        with TemporaryDirectory() as empty:
            expected = self.sdk_values(empty, (DAY,))
            try:
                backend.ephe.set_ephe_path(empty)
                value = backend.ephe.time_equ(DAY)
                self.assertIs(type(value), float)
                self.assertEqual(struct.pack("!d", value).hex(), expected[DAY])
            finally:
                backend.ephe.set_ephe_path(str(SWISS_DATA))
        self.assert_native_day(DAY)

    def test_actual_seasonal_values_and_closed_owner(self):
        winter = backend.ephe.time_equ(2451575.0)
        autumn = backend.ephe.time_equ(2451855.0)
        self.assertIs(type(winter), float)
        self.assertTrue(-0.02 < winter < 0.0 < autumn < 0.02)
        backend.ephe.close()
        with expect_public_failure(self, backend.EpheSessionClosedError):
            backend.ephe.time_equ(DAY)


if __name__ == "__main__":
    unittest.main()
