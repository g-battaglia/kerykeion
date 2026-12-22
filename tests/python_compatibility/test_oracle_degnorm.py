"""Exact ephemeral source degree normalization including zero and operand errors."""

from decimal import Decimal
import importlib.abc
import inspect
import json
import math
import os
from pathlib import Path
import struct
import subprocess
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402
from failures import qualified_exception_class
from angular_oracle_inputs import check_typed_lib_scalar
from compatibility_paths import LEB_FILE, real_backend, select_real_backend

ORACLE_PYTHON = os.environ.get("KERYKEION_ORACLE_PYTHON", "")
ORACLE_SOURCE = os.environ.get("KERYKEION_ORACLE_SOURCE", "")
SOURCE_SHA = "cf0526dccde5d382f764ac73dec0e12a3af4aca13c4b52d7fb14abd20e39f4e2"
CASES = [("float", x) for x in (0.0, -0.0, 45.0, -45.0, 370.0, -370.0,
         360.0, -360.0, 720.0, -720.0, 359.99999999999994, -1e-12,
         1e-14, -1e-14, 5e-14, -5e-14, 1e-13, -1e-13,
         math.nextafter(1e-13, 0.0), -math.nextafter(1e-13, 0.0),
         math.nextafter(1e-13, math.inf), -math.nextafter(1e-13, math.inf),
         math.inf, -math.inf, math.nan)]
CASES += [("int", 10**80), ("int", -10**80), ("int", 10**1000),
          ("decimal", "1e-20"), ("decimal", "1"), ("other", "45"),
          ("other", None), ("other", True), ("other", False)]
DRIVER = inspect.getsource(qualified_exception_class) + "\n" + """
import hashlib,json,sys
from decimal import Decimal
from pathlib import Path
source=Path(sys.argv[1]).resolve()
assert hashlib.sha256((source/'kerykeion/ephemeris_backend/backend.py').read_bytes()).hexdigest()==sys.argv[2]
sys.path.insert(0,str(source))
from kerykeion.ephemeris_backend.backend import ephe,BACKEND_NAME
import libephemeris
assert BACKEND_NAME=='libephemeris' and libephemeris.__version__=='3.2.1'
values=[]
for kind,value in json.loads(sys.argv[3]):
    if kind=='decimal': value=Decimal(value)
    try:
        result=ephe.degnorm(value)
        values.append(['value',type(result).__name__,result])
    except Exception as error: values.append(['error',qualified_exception_class(type(error))])
print(json.dumps(values))
"""


@unittest.skipUnless(
    real_backend() == "libephemeris"
    and ORACLE_PYTHON and Path(ORACLE_PYTHON).is_file()
    and ORACLE_SOURCE and (Path(ORACLE_SOURCE) / "kerykeion/ephemeris_backend/backend.py").is_file(),
    "requires the immutable LibEphemeris application source oracle",
)
class OracleDegnormTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(str(LEB_FILE))

    def tearDown(self):
        backend.ephe.reopen()

    def test_exact_source_boundary_types_zero_sign_and_errors(self):
        env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        proc = subprocess.run(
            [ORACLE_PYTHON, "-B", "-c", DRIVER, ORACLE_SOURCE, SOURCE_SHA, json.dumps(CASES)],
            cwd="/tmp", env=env, capture_output=True, text=True, timeout=120,
        )
        self.assertEqual(proc.returncode, 0, "degree normalization source oracle execution failed")
        expected = json.loads(proc.stdout)
        self.assertEqual(len(expected), len(CASES))
        self.assertEqual(real_backend(), "libephemeris")
        select_real_backend(backend.ephe)
        errors = 0
        for index, ((kind, value), source) in enumerate(zip(CASES, expected)):
            if kind == "decimal":
                value = Decimal(value)
            if check_typed_lib_scalar(self, backend.ephe.degnorm, value, source[1] if source[0] == "error" else None):
                continue
            try:
                result = backend.ephe.degnorm(value)
                actual = ["value", type(result).__name__, result]
            except Exception as error:
                actual = ["error", qualified_exception_class(type(error))]
            self.assertEqual(actual[:2], source[:2], f"case {index}: result category/type")
            if source[0] == "error":
                errors += 1
            elif math.isnan(source[2]):
                self.assertTrue(math.isnan(actual[2]), f"case {index}: NaN")
            else:
                self.assertTrue(struct.pack(">d", actual[2]) == struct.pack(">d", source[2]),
                                f"case {index}: exact float/zero sign")
        print(f"degnorm oracle: {len(CASES)} cases including {errors} exact error cases")


if __name__ == "__main__":
    unittest.main()
