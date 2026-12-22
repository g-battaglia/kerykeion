"""Exact ephemeral source radian normalization including zero and operand errors."""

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
from oracle_scope import selected_engine_pairs


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402
from failures import qualified_exception_class
from angular_oracle_inputs import check_typed_lib_scalar
from compatibility_paths import real_backend, select_real_backend, sdk_backend_source_digest

SWISS_PYTHON = os.environ.get("KERYKEION_SWISS_ORACLE_PYTHON", "")
ORACLE_PYTHON = os.environ.get("KERYKEION_ORACLE_PYTHON", "")
ORACLE_SOURCE = os.environ.get("KERYKEION_ORACLE_SOURCE", "")
CASES = [("float",x) for x in (0.0,-0.0,1.0,-1.0,math.pi,-math.pi,math.tau,-math.tau,2*math.tau,-2*math.tau,math.nextafter(math.tau,0.0),math.nextafter(math.tau,math.inf),-1e-12,1e-14,-1e-14,5e-14,-5e-14,1e-13,-1e-13,math.nextafter(1e-13,0.0),-math.nextafter(1e-13,0.0),math.nextafter(1e-13,math.inf),-math.nextafter(1e-13,math.inf),math.inf,-math.inf,math.nan)]
CASES += [("int",10**80),("int",-10**80),("int",10**1000),("decimal","1e-20"),("decimal","1"),("other","1"),("other",None),("other",True),("other",False)]
_selected=os.environ.get("KERYKEION_RADNORM_CASE_INDICES","")
if _selected:CASES=[CASES[int(i)] for i in _selected.split(",")]
DRIVER = inspect.getsource(qualified_exception_class) + "\n" + """
import hashlib,json,sys
from decimal import Decimal
from pathlib import Path
source=Path(sys.argv[1]).resolve()
assert hashlib.sha256((source/'kerykeion/ephemeris_backend/backend.py').read_bytes()).hexdigest()==sys.argv[2]
sys.path.insert(0,str(source))
from kerykeion.ephemeris_backend.backend import ephe,BACKEND_NAME
assert BACKEND_NAME==sys.argv[4]
if BACKEND_NAME=='libephemeris':
 import libephemeris
 assert libephemeris.__version__=='3.2.1'
values=[]
for kind,value in json.loads(sys.argv[3]):
    if kind=='decimal': value=Decimal(value)
    try:
        result=ephe.radnorm(value)
        values.append(['value',type(result).__name__,result])
    except Exception as error: values.append(['error',qualified_exception_class(type(error))])
print(json.dumps(values))
"""


@unittest.skipUnless(
    all(python and Path(python).is_file()
        for _, python in selected_engine_pairs(ORACLE_PYTHON, SWISS_PYTHON))
    and ORACLE_SOURCE and (Path(ORACLE_SOURCE) / "kerykeion/ephemeris_backend/backend.py").is_file(),
    "requires immutable source oracle",
)
class OracleRadnormTests(unittest.TestCase):
    def tearDown(self):
        backend.ephe.reopen()

    def test_exact_source_boundary_types_zero_sign_and_errors(self):
        failures=[]
        for engine,python in selected_engine_pairs(ORACLE_PYTHON, SWISS_PYTHON):
            failures += self._compare_engine(engine,python)
        self.assertEqual(failures,[], "exact float/type/zero-sign/error contract remains failing")

    def _compare_engine(self,engine,python):
        """Compare one selected native engine; retain only input/status counts."""
        env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        env["KERYKEION_BACKEND"] = engine
        self.assertEqual(real_backend(), engine)
        select_real_backend(backend.ephe)
        proc = subprocess.run(
            [python, "-B", "-c", DRIVER, ORACLE_SOURCE, sdk_backend_source_digest(ORACLE_SOURCE), json.dumps(CASES),engine],
            cwd="/tmp", env=env, capture_output=True, text=True, timeout=120,
        )
        self.assertEqual(proc.returncode, 0, "radian normalization source oracle execution failed")
        expected = json.loads(proc.stdout)
        self.assertEqual(len(expected), len(CASES))
        errors = 0
        misses=[]
        for index, ((kind, value), source) in enumerate(zip(CASES, expected)):
            if kind == "decimal":
                value = Decimal(value)
            if engine == "libephemeris" and check_typed_lib_scalar(self, backend.ephe.radnorm, value, source[1] if source[0] == "error" else None):
                continue
            try:
                result = backend.ephe.radnorm(value)
                actual = ["value", type(result).__name__, result]
            except Exception as error:
                actual = ["error", qualified_exception_class(type(error))]
            matched=actual[:2]==source[:2]
            if source[0]=="error":
                errors+=1
            elif matched:
                if math.isnan(source[2]):matched=math.isnan(actual[2])
                else:matched=struct.pack(">d",actual[2])==struct.pack(">d",source[2])
            if not matched:
                misses.append(index)
                print("failing input:",engine,index,(kind, {"integer_bits":value.bit_length()} if isinstance(value,int) and value.bit_length()>400 else value),"expected category/type:",source[:2],"actual category/type:",actual[:2])
        print(f"radnorm {engine}: cases={len(CASES)} error_inputs={errors} mismatches={len(misses)}")
        return [(engine,index) for index in misses]


if __name__ == "__main__":
    unittest.main()
