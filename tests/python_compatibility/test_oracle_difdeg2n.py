"""Finite exact signed-degree differences; source results stay in RAM only."""
import importlib.abc
import inspect
import json
import math
import os
from oracle_scope import selected_engine_pairs
from pathlib import Path
import struct
import subprocess
import sys
import unittest
class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self,fullname,path=None,target=None):
        if fullname.partition('.')[0] in {'libephemeris','swisseph','skyfield'}:raise AssertionError(fullname)
sys.meta_path.insert(0,RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend
from failures import qualified_exception_class
from compatibility_paths import real_backend, select_real_backend, sdk_backend_source_digest
from angular_oracle_inputs import check_typed_lib_pair
SOURCE=os.environ.get('KERYKEION_ORACLE_SOURCE','')
LEB_PYTHON=os.environ.get('KERYKEION_ORACLE_PYTHON','')
SWISS_PYTHON=os.environ.get('KERYKEION_SWISS_ORACLE_PYTHON','')
PI=180.0;TAU=360.0
CASES=[(0.0,0.0),(-0.0,0.0),(0.0,-0.0),(-TAU,0.0),(-2*TAU,0.0),(TAU,0.0),(PI,0.0),(-PI,0.0),(0.0,PI),(0.0,-PI),(PI,-PI),(-PI,PI),(1.0,0.0),(-1.0,0.0),(0.1,0.2),(6.0,0.2),(0.2,6.0),(1e-14,0.0),(-1e-14,0.0),(0.0,1e-14),(0.0,-1e-14),(1e-13,0.0),(-1e-13,0.0),(math.nextafter(PI,0.0),0.0),(math.nextafter(PI,math.inf),0.0),(-math.nextafter(PI,0.0),0.0),(-math.nextafter(PI,math.inf),0.0),(math.nextafter(TAU,0.0),0.0),(math.nextafter(TAU,math.inf),0.0),(1e80,-1e80),(1e308,-1e308),(math.nan,0.0),(math.inf,0.0),(-math.inf,0.0),(0.0,math.nan),(math.inf,math.inf),(0.0,math.inf)]
CASES += [({'kind':'int','power':1000,'offset':0},{'kind':'int','power':1000,'offset':0}),({'kind':'int','power':1000,'offset':0},{'kind':'int','power':1000,'offset':1}),({'kind':'int','power':80,'offset':0},0.0),(None,0.0),(0.0,None),('1',0.0),(0.0,'1'),({'kind':'decimal','value':'1'},{'kind':'decimal','value':'2'}),({'kind':'decimal','value':'1e-20'},{'kind':'decimal','value':'0'}),({'kind':'fraction','num':1,'den':4},{'kind':'fraction','num':1,'den':8}),(True,False),(None,'1'),({'kind':'complex'},0.0)]
CASES += [({'kind':'int','power':80,'offset':1},{'kind':'int','power':80,'offset':0}),({'kind':'int','power':80,'offset':180},{'kind':'int','power':80,'offset':0})]
_selected=os.environ.get('KERYKEION_DIFDEG2N_CASE_INDICES','')
if _selected:CASES=[CASES[int(i)] for i in _selected.split(',')]

def decode(value):
    """Resolve input-only scalar descriptors; return no reference result."""
    from decimal import Decimal
    from fractions import Fraction
    if not isinstance(value,dict):return value
    if value['kind']=='int':return 10**value['power']+value['offset']
    if value['kind']=='decimal':return Decimal(value['value'])
    if value['kind']=='fraction':return Fraction(value['num'],value['den'])
    return 1+2j

DRIVER=inspect.getsource(qualified_exception_class) + "\n" + """
import hashlib,json,sys
from pathlib import Path
from decimal import Decimal
from fractions import Fraction
source=Path(sys.argv[1]);assert hashlib.sha256((source/'kerykeion/ephemeris_backend/backend.py').read_bytes()).hexdigest()==sys.argv[2]
sys.path.insert(0,str(source))
from kerykeion.ephemeris_backend.backend import ephe,BACKEND_NAME
assert BACKEND_NAME==sys.argv[3]
if BACKEND_NAME=='libephemeris':
 import libephemeris
 assert libephemeris.__version__=='3.2.1'
def decode(value):
 if not isinstance(value,dict):return value
 if value['kind']=='int':return 10**value['power']+value['offset']
 if value['kind']=='decimal':return Decimal(value['value'])
 if value['kind']=='fraction':return Fraction(value['num'],value['den'])
 return 1+2j
results=[]
for p1,p2 in json.loads(sys.argv[4]):
 try:
  result=ephe.difdeg2n(decode(p1),decode(p2));results.append({'value':result,'type':type(result).__name__})
 except Exception as e:results.append({'error':qualified_exception_class(type(e))})
print(json.dumps(results))
"""

ORB_CASES=[(1e-15,0.0),(0.0,1e-15),(180.0,0.0),(0.0,0.0)]
ORB_DRIVER=DRIVER[:DRIVER.index('results=[]')]+"""
from kerykeion.aspects.utils import get_aspect_from_two_points
settings=[{'name':'conjunction','degree':0,'orb':0}]
print(json.dumps([get_aspect_from_two_points(settings,p1,p2) for p1,p2 in json.loads(sys.argv[4])]))
"""

@unittest.skipUnless(SOURCE and Path(SOURCE).is_dir() and LEB_PYTHON and SWISS_PYTHON,'requires both immutable engine oracles')
class OracleDifdeg2nTests(unittest.TestCase):
    def tearDown(self):backend.ephe.reopen()
    def test_exact_orb_caller_uses_selected_native_difference(self):
        from kerykeion.aspects.utils import get_aspect_from_two_points
        settings=[{'name':'conjunction','degree':0,'orb':0}]
        engine = real_backend()
        python = LEB_PYTHON if engine == "libephemeris" else SWISS_PYTHON
        env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
        env.update(KERYKEION_BACKEND=engine, PYTHONDONTWRITEBYTECODE="1")
        source = subprocess.run(
            [python, "-I", "-B", "-c", ORB_DRIVER, SOURCE, sdk_backend_source_digest(SOURCE), engine, json.dumps(ORB_CASES)],
            capture_output=True, text=True, env=env, cwd="/tmp", timeout=90,
        )
        self.assertEqual(source.returncode, 0, "selected source aspect oracle failed")
        expected = json.loads(source.stdout)
        self.assertEqual(len(expected), len(ORB_CASES))
        select_real_backend(backend.ephe)
        for closed in (False, True):
            if closed:
                backend.ephe.close()
            try:
                for index, ((first, second), reference) in enumerate(
                    zip(ORB_CASES, expected, strict=True)
                ):
                    with self.subTest(case=index, closed=closed):
                        self.assertTrue(get_aspect_from_two_points(settings, first, second) == reference)
            finally:
                if closed:
                    backend.ephe.reopen()

    def test_complete_exact_finite_matrix(self):
        failures=[]
        for engine,python in selected_engine_pairs(LEB_PYTHON, SWISS_PYTHON):
            env={k:v for k,v in os.environ.items() if not k.startswith('KERYKEION_')};env.update(KERYKEION_BACKEND=engine,PYTHONDONTWRITEBYTECODE='1')
            source=subprocess.run([python,'-B','-c',DRIVER,SOURCE,sdk_backend_source_digest(SOURCE),engine,json.dumps(CASES)],capture_output=True,text=True,env=env,cwd='/tmp',timeout=90)
            self.assertEqual(source.returncode,0,source.stderr);expected=json.loads(source.stdout);self.assertEqual(len(expected),len(CASES))
            select_real_backend(backend.ephe)
            self.assertEqual(engine, real_backend())
            values=errors=0;misses=[]
            for index,((p1,p2),reference) in enumerate(zip(CASES,expected,strict=True)):
                if engine == 'libephemeris' and check_typed_lib_pair(
                    self, backend.ephe.difdeg2n, (decode(p1), decode(p2)), reference.get("error")
                ):
                    continue
                try:
                    result=backend.ephe.difdeg2n(decode(p1),decode(p2));actual={'value':result,'type':type(result).__name__}
                except Exception as e:actual={'error':qualified_exception_class(type(e))}
                if 'error' in reference:
                    errors+=1;matched=actual==reference
                elif 'error' in actual:matched=False
                else:
                    values+=1;matched=actual['type']==reference['type']
                    if matched:matched=(math.isnan(actual['value']) if math.isnan(reference['value']) else struct.pack('>d',actual['value'])==struct.pack('>d',reference['value']))
                if not matched:
                    misses.append(index);print('failing input:',engine,index,CASES[index],actual.get('error'),reference.get('error'))
            print(f'difdeg2n {engine}: cases={len(CASES)} numeric={values} error_inputs={errors} mismatches={len(misses)}')
            failures += [(engine,index) for index in misses]
        self.assertEqual(failures,[], 'exact type/finite bits/zero sign/error-class gate failed')
if __name__=='__main__':unittest.main()
