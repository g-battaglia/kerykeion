"""Selected body names and the shared occultation naming callback."""

import json
import os
import subprocess
import unittest

import utc_sdk_support as sdk
from kerykeion import OccultationFactory

# The original input selectors from Lib 3.2.1. Reference results are computed
# by the selected SDK at test time.
EXOTIC_IDS = [16, 10010, 10016, 10052, 10055, 10080, 10087, 10433, 10511, 10704,
              10944, 11181, 11221, 11566, 11685, 14179, 17066, 18405, 20199, 30000,
              35143, 38978, 60000, 100377, 100482, 109942, 146108, 146199, 146472,
              172173, 235088]
LEGACY_MOONS = [9001, 9002, 9003, 9004, 9011, 9012, 9013, 9014, 9015, 9016, 9017,
                9018, 9021, 9022, 9023, 9024, 9025, 9031, 9041, 9042, 9051]
CANONICAL_MOONS = [9501, 9502, 9503, 9504, 9601, 9602, 9603, 9604, 9605, 9606,
                   9607, 9608, 9705, 9701, 9702, 9703, 9704, 9801, 9401, 9402, 9901]

ids=list(range(-1,60))+[10000+n for n in (1,2,3,4,2060,5145)]
ids+=EXOTIC_IDS+LEGACY_MOONS
ids+=CANONICAL_MOONS
ids+=[999,10000,10005,99999,9400,9401,9499,9505,9999,10000,2**80,-2**80,
      2**31,-2**31-1,2**63-1,-2**63]
cases=[dict(kind='integer',value=str(body)) for body in ids]
cases+=[dict(kind='float',value=str(body)) for body in (0,1,10001,11181.5,9501,9501.5,10000.5)]
cases+=[dict(kind='float',value=value) for value in ('nan','inf','-inf')]
cases+=[dict(kind='complex',value=value) for value in ((0,0),(1,0),(2,1))]
cases+=[dict(kind='value',value=value) for value in (False,True,None,'0',[],{})]
cases+=[dict(kind='fraction',value=value) for value in ((0,1),(9501,1),(19003,2),(22363,2))]
cases+=[dict(kind='decimal',value=value) for value in ('0','9501','9501.5','11181.5','NaN','Infinity')]
cases+=[dict(kind='bytes',value='30')]
cases+=[dict(kind=kind,count=count,error=error) for kind in ('factory_global','factory_local')
        for count,error in ((0,False),(0,True),(1,False))]
cases+=[dict(kind='integer',value=str(body),closed=True) for body in (0,11181,9501,99999)]

COMMON = '''
def run_case(case):
 calls=[];failure=RuntimeError('name callback failed')
 def decode(spec):
  kind=spec['kind'];value=spec.get('value')
  if kind=='integer':return int(value)
  if kind=='float':return float(value)
  if kind=='complex':return complex(*value)
  if kind=='fraction':
   from fractions import Fraction
   return Fraction(*value)
  if kind=='decimal':
   from decimal import Decimal
   return Decimal(value)
  if kind=='bytes':return bytes.fromhex(value)
  return value
 kind=case['kind'];original=ephe.get_planet_name
 glob=local=None
 try:
  if case.get('closed'):ephe.close()
  if kind.startswith('factory'):
   def name_read(body):
    calls.append(['name',body])
    if case.get('error'):raise failure
    return 'shared name marker'
   ephe.get_planet_name=name_read
   if case.get('count',0):
    glob=ephe.lun_occult_when_glob;local=ephe.lun_occult_when_loc
    ephe.lun_occult_when_glob=lambda *args,**kwargs:(4,(2451545.0,)+(0.0,)*9)
    ephe.lun_occult_when_loc=lambda *args,**kwargs:(4,(2451545.0,)+(0.0,)*9,(0.0,)*20)
   factory=OccultationFactory()
   if kind=='factory_global':result=factory.search_global(2451545.0,3,count=case.get('count',0))
   else:result=factory.search_local(2451545.0,3,41.9,12.5,count=case.get('count',0))
   result=[model.model_dump(mode='json') for model in result]
  else:result=ephe.get_planet_name(decode(case))
  return [result,None,calls,ephe.is_closed if not source else bool(case.get('closed'))]
 except BaseException as error:
  return [None,[qualified_exception_class(type(error)),error is failure],calls,
          ephe.is_closed if not source else bool(case.get('closed'))]
 finally:
  if kind.startswith('factory'):ephe.get_planet_name=original
  if glob is not None:
   ephe.lun_occult_when_glob=glob;ephe.lun_occult_when_loc=local
  if case.get('closed') and not source:ephe.reopen()
'''
REFERENCE = sdk.DRIVER + """
if sys.argv[3] == "swisseph":
    from kerykeion import OccultationFactory
source = True
cases = json.loads(sys.argv[2])
""" + COMMON + """
print(json.dumps([run_case(case) for case in cases]))
"""


class PlanetNameOracle(unittest.TestCase):
    def test_all_native_name_families_type_order_selected_engines_and_shared_callers(self):
        owner = sdk.backend.ephe
        self.addCleanup(owner.reopen)
        if sdk.ENGINE == "libephemeris":
            owner.select_leb(os.environ.get("KERYKEION_LEB_FILE", str(sdk.DATA)))
            python = sdk.LIB_PYTHON
        else:
            owner.select_analytical()
            python = sdk.SWISS_PYTHON
        env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
        env["KERYKEION_BACKEND"] = sdk.ENGINE
        factory_cases = [case for case in cases if case["kind"].startswith("factory")]
        sdk_cases = cases if sdk.ENGINE == "swisseph" else [
            case for case in cases if case not in factory_cases]
        result = subprocess.run(
            [python, "-I", "-B", "-c", REFERENCE, sdk.SOURCE, json.dumps(sdk_cases),
             sdk.ENGINE, sdk.SDK_DIGEST],
            cwd="/tmp", env=env, capture_output=True, text=True, timeout=120,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        namespace = dict(
            ephe=owner, OccultationFactory=OccultationFactory, source=False,
            qualified_exception_class=sdk.qualified_exception_class,
        )
        exec(COMMON, namespace)
        for case, expected in zip(sdk_cases, json.loads(result.stdout), strict=True):
            with self.subTest(case=case):
                actual = json.loads(json.dumps(namespace["run_case"](case)))
                self.assertEqual(actual, expected)
        if sdk.ENGINE == "libephemeris":
            for case in factory_cases:
                with self.subTest(case=case):
                    models, error, calls, closed = namespace["run_case"](case)
                    self.assertEqual(calls, [["name", 3]])
                    self.assertFalse(closed)
                    if case["error"]:
                        self.assertIsNone(models)
                        self.assertEqual(error, [sdk.qualified_exception_class(RuntimeError), True])
                    else:
                        self.assertIsNone(error)
                        self.assertEqual([model["planet_name"] for model in models],
                                         ["shared name marker"] * case["count"])
        print(f"{sdk.ENGINE} get_planet_name SDK cases={len(sdk_cases)}; "
              f"application cases={len(cases) - len(sdk_cases)}")


if __name__ == "__main__":
    unittest.main()
