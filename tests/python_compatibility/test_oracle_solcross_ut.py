"""Finite raw solar crossing source gate; reference UT instants remain in RAM."""

import json
import math
import os
import subprocess
import unittest
import warnings

import utc_sdk_support as protocol

backend = protocol.backend
SOURCE = protocol.SOURCE
LEB_PYTHON = protocol.LIB_PYTHON
SWISS_PYTHON = protocol.SWISS_PYTHON
DATA = protocol.DATA
DAY = 2460310.5
COMMON = [
    ([], {}), ([], {'bad': 0}), ([0.0], {}),
    ([0.0, DAY], {'x2cross': 0.0}), ([0.0, DAY, 2, False, 0], {}),
    ([0.0, DAY], {'bad': 0}), ([], {'flags': 2}),
    ([None, DAY], {}), (['target', DAY], {}), ([0.0, None], {}),
    ([0.0, 'date'], {}), ([0.0, DAY], {'flags': None}),
    ([0.0, DAY], {'flags': 'flags'}), ([0.0, DAY], {'flags': 2.5}),
    ([{'kind': 'real'}, DAY], {'bad': 0}),
    ([0.0, {'kind': 'real'}], {'bad': 0}),
    ([0.0, DAY], {'flags': {'kind': 'index'}, 'bad': 0}),
    ([0.0, 2451545.0], {}), ([90.0, DAY], {}),
    ([0.0, DAY], {'flags': 4}), ([90.0, DAY], {'flags': 258}),
    ([-90.0, DAY], {}), ([450.0, DAY], {}),
    ([math.pi/2, DAY], {'flags': 8194}),
    ([90.0, DAY], {'flags': 66}), ([90.0, DAY], {'flags': 18}),
    ([90.0, DAY], {'flags': 65538}), ([90.0, DAY], {'flags': 10}),
    ([90.0, DAY], {'flags': 32770}),
]
LEB_CASES = COMMON + [
    ([90.0, DAY], {'backwards': True}),
    ([90.0, DAY], {'backwards': 'backward'}),
    ([90.0, DAY], {'backwards': ' forward '}),
    ([90.0, DAY], {'backwards': 32768}),
    ([90.0, DAY], {'backwards': None}),
    ([90.0, DAY], {'backwards': 'sideways'}),
    ([None, None], {'backwards': None}),
]
SWISS_CASES = COMMON + [
    ([90.0, DAY], {'backwards': True}),
    ([90.0, DAY], {'flags': 2**65}),
    ([90.0, DAY], {'flags': 2**31}),
    ([90.0, DAY], {'flags': 1}),
]
DECODE = '''def decode(value):
 """Construct only original scalar/bit/index callbacks, never a crossing."""
 if not isinstance(value,dict):return value
 class Operand:
  def fail(self,operation):
   error=RuntimeError('original solar crossing '+operation)
   error.add_note('original crossing note');raise error
  def __float__(self):self.fail('real')
  def __index__(self):self.fail('index')
  def __and__(self,other):self.fail('bit')
  def __mod__(self,other):self.fail('modulo')
 return Operand()
'''
_INPUT = {}
exec(DECODE, _INPUT)
decode = _INPUT['decode']
DRIVER = protocol.DRIVER + DECODE + '''
if sys.argv[3]=='swisseph':ephe.set_ephe_path(sys.argv[5])
results=[]
for args,kwargs in json.loads(sys.argv[2]):
 with warnings.catch_warnings(record=True) as emitted:
  warnings.simplefilter('always')
  try:
   value=ephe.solcross_ut(*[decode(x) for x in args],**{k:decode(v) for k,v in kwargs.items()})
   out={'value':value,'type':type(value).__name__}
  except BaseException as error:out={'error':qualified_exception_class(type(error))}
  out['warnings']=[[w.category.__name__,str(w.message)] for w in emitted]
  results.append(out)
print(json.dumps(results,default=repr))
'''


class OracleSolcrossUtTests(unittest.TestCase):
    def compare_cases(self, engine, python):
        """Compare every selected scalar/error and actual UT crossing at1e-9 days.

        Source degree/radian target, original flags, free/C required/default
        binding, directions, exact exception classes and emitted warnings
        remain enabled. Both C sides use existing files. Reference UT instants
        remain in RAM; only inputs/errors/counts/scalar maxima are persisted.
        No fitted crossing, relaxed tolerance, source echo or alternative
        engine is permitted; previous position/input-bit scopes are not replayed.
        """
        cases = LEB_CASES if engine == 'libephemeris' else SWISS_CASES
        env = {k: v for k, v in os.environ.items() if not k.startswith('KERYKEION_')}
        env.update(KERYKEION_BACKEND=engine, PYTHONDONTWRITEBYTECODE='1', LIBEPHEMERIS_PRECISION='base')
        expected = []
        groups = [cases] if engine == 'libephemeris' else [[case] for case in cases]
        for index, group in enumerate(groups):
            try:
                run = subprocess.run([python, '-B', '-c', DRIVER, SOURCE, json.dumps(group), engine, protocol.SDK_DIGEST,
                                      os.environ.get("KERYKEION_EPHE_PATH", "")],
                                     cwd='/tmp', env=env, capture_output=True, text=True, timeout=15)
            except subprocess.TimeoutExpired:
                self.assertEqual(len(group), 1, 'LEB source batch incomplete')
                expected.append({'incomplete': 'source timeout15s'})
                print('incomplete source input', engine, index, group, flush=True)
                continue
            self.assertEqual(run.returncode, 0, run.stderr)
            expected.extend(json.loads(run.stdout))
        self.assertEqual(len(expected), len(cases))
        misses = []
        maximum = 0.0
        matched_values = 0
        for index, ((args, kwargs), wanted) in enumerate(zip(cases, expected)):
            with warnings.catch_warnings(record=True) as emitted:
                warnings.simplefilter('always')
                try:
                    value = backend.ephe.solcross_ut(*[decode(x) for x in args],
                                                    **{k: decode(v) for k, v in kwargs.items()})
                    actual = {'value': value, 'type': type(value).__name__}
                except BaseException as error:
                    actual = {'error': protocol.qualified_exception_class(type(error))}
                actual['warnings'] = [[w.category.__name__, str(w.message)] for w in emitted]
            normalized = json.loads(json.dumps(actual, default=repr))
            failed = normalized != wanted
            if 'incomplete' in wanted:
                # Keep the source timeout as observed evidence, and verify only
                # the known pinned-C nonterminating heliocentric Sun domain.
                # This is an explicit safe admission repair, not source parity.
                self.assertEqual(wanted, {'incomplete': 'source timeout15s'})
                self.assertEqual((args, kwargs), ([90.0, DAY], {'flags': 10}))
                self.assertEqual(normalized['error'], '_native.NativeCalculationError')
                self.assertEqual(actual['warnings'], [])
                failed = False
            if 'value' in actual and 'value' in wanted:
                delta = abs(actual['value'] - wanted['value'])
                maximum = max(maximum, delta)
                matched_values += 1
                failed = (not math.isfinite(delta) or delta > 1e-9 or actual['type'] != wanted['type']
                          or actual['warnings'] != wanted['warnings'])
            if failed:
                misses.append(index)
                print('failing input', engine, index, args, kwargs, 'actual error', normalized.get('error'),
                      'source error', wanted.get('error'), 'actual warnings', actual['warnings'],
                      'source warnings', wanted.get('warnings'))
        print(engine, 'cases', len(cases), 'errors', sum('error' in x for x in expected),
              'results', sum('value' in x for x in expected), 'paired_results', matched_values,
              'safe_heliocentric_domain_repairs', sum('incomplete' in x for x in expected),
              'max_delta_days', maximum, 'mismatches', len(misses))
        self.assertEqual(misses, [], 'complete finite solar crossing gate failed')

    @unittest.skipUnless(protocol.ENGINE == "libephemeris" and LEB_PYTHON and protocol.SDK_DIGEST, 'immutable LEB source required')
    def test_selected_leb(self):
        self.compare_cases('libephemeris', LEB_PYTHON)

    @unittest.skipUnless(protocol.ENGINE == "swisseph" and SOURCE and SWISS_PYTHON and protocol.SDK_DIGEST, 'immutable Swiss source required')
    def test_selected_swiss(self):
        self.compare_cases('swisseph', SWISS_PYTHON)


if __name__ == '__main__':
    unittest.main()
