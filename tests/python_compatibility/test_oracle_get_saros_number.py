"""Complete finite raw Saros scalar oracle; catalog outputs remain in RAM."""
import json
import os
import subprocess
import unittest

from kerykeion import _native
import utc_sdk_support as protocol

backend = protocol.backend

CASES=[{'date':jd,'kind':kind} for jd in (0,2451545.,2460310.5,2460409.28,2460394.5,-100000.,1e7,1e12,1e14)
       for kind in ('solar','lunar','SOLAR','LUNAR')]
CASES += [{'date':None,'kind':kind} for kind in (None,3,False,[],{},'unknown',' solar ')]
CASES += [{'date':jd,'kind':'solar'} for jd in (None,'date',[],{},True)]
CASES += [{'date_kind':tag,'kind':'solar'} for tag in ('nan','inf','-inf','decimal','fraction','complex')]
DECODE='''
from decimal import Decimal
from fractions import Fraction
def decode(case):
 tag=case.get('date_kind')
 if tag in ('nan','inf','-inf'):return float(tag)
 if tag=='decimal':return Decimal('2460409.28')
 if tag=='fraction':return Fraction(246040928,100)
 if tag=='complex':return complex(2460409.28,1)
 return case.get('date')
'''
DRIVER = protocol.DRIVER + DECODE + '''
results=[]
for case in json.loads(sys.argv[2]):
 try:
  getter=getattr(ephe,'get_saros_number',None)
  out={'available':getter is not None}
  if getter is not None:
   value=getter(decode(case),case['kind'])
   out.update(value=value,type=type(value).__name__)
 except Exception as error:
  out={'error':qualified_exception_class(type(error))}
 results.append(out)
print(json.dumps(results))
'''

_INPUT = {}
exec(DECODE, _INPUT)
decode = _INPUT["decode"]


def catalog_record(getter, case):
    if getter is None:
        return {"available": False}
    try:
        value = getter(decode(case), case["kind"])
    except Exception as error:
        return {"error": protocol.qualified_exception_class(type(error))}
    return {"available": True, "value": value, "type": type(value).__name__}


class SarosMixin:
    def compare(self, python, engine):
        env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
        env.update(PYTHONDONTWRITEBYTECODE="1", KERYKEION_BACKEND=engine)
        proc = subprocess.run(
            [python, "-B", "-c", DRIVER, protocol.SOURCE, json.dumps(CASES), engine, protocol.SDK_DIGEST],
            cwd="/tmp", env=env, capture_output=True, text=True, timeout=120,
        )
        self.assertEqual(proc.returncode, 0, "admitted Saros scalar reference failed")
        expected = json.loads(proc.stdout)
        getter = getattr(backend.ephe, "get_saros_number", None)
        policy_cases = 0
        backend.ephe.close()
        try:
            for case, reference in zip(CASES, expected, strict=True):
                with self.subTest(case=case):
                    actual = catalog_record(getter, case)
                    if engine == "swisseph":
                        self.assertEqual(actual, {"available": False})
                        self.assertEqual(actual, reference)
                    elif (os.environ.get("KERYKEION_TEST_SAROS_DEBUG_OVERFLOW") == "1"
                          and case.get("date") == 1e14):
                        policy_cases += 1
                        self.assertEqual(reference, {"available": True, "type": "int", "value": -99999999})
                        self.assertEqual(actual["error"], protocol.qualified_exception_class(_native.NativeCalculationError))
                    elif case.get("date_kind") in ("nan", "inf", "-inf"):
                        policy_cases += 1
                        self.assertEqual(reference["value"], -99999999)
                        self.assertEqual(actual["error"], protocol.qualified_exception_class(_native.NativeCalculationError))
                    elif case["kind"] not in ("solar", "lunar", "SOLAR", "LUNAR"):
                        policy_cases += 1
                        self.assertEqual(reference["error"], protocol.qualified_exception_class(TypeError))
                        self.assertEqual(actual["error"], protocol.qualified_exception_class(ValueError))
                    else:
                        self.assertEqual(actual, reference)
        finally:
            backend.ephe.reopen()
        print(f"{engine} Saros catalog cases={len(CASES)} application_or_debug_policy={policy_cases}")


@unittest.skipUnless(protocol.ENGINE == "libephemeris" and protocol.LIB_PYTHON and protocol.SDK_DIGEST,
                     "requires the admitted LibEphemeris SDK")
class OracleSarosTests(SarosMixin, unittest.TestCase):
    def test_complete_catalog_and_scalar_protocol(self):
        self.compare(protocol.LIB_PYTHON, "libephemeris")


@unittest.skipUnless(protocol.ENGINE == "swisseph" and protocol.SOURCE
                     and protocol.SWISS_PYTHON and protocol.SDK_DIGEST,
                     "requires the admitted Swiss source")
class OracleSwissSarosTests(SarosMixin, unittest.TestCase):
    def test_optional_extension_absence(self):
        self.compare(protocol.SWISS_PYTHON, "swisseph")


if __name__ == "__main__":
    unittest.main()
