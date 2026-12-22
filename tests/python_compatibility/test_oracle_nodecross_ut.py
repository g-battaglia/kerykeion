"""Finite raw lunar-node crossing source gate; reference UT instants remain in RAM."""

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
    ([], {}), ([], {'bad': 0}), ([DAY], {'tjdut': DAY}),
    ([DAY, 2, False, 0], {}), ([DAY], {'bad': 0}),
    ([], {'flags': 2}), ([None], {}), (['date'], {}),
    ([DAY], {'flags': None}), ([DAY], {'flags': 'flags'}),
    ([DAY], {'flags': 2.5}), ([{'kind': 'real'}], {'bad': 0}),
    ([DAY], {'flags': {'kind': 'index'}, 'bad': 0}),
    ([2451545.0], {}), ([DAY], {}), ([DAY], {'flags': 4}),
    ([DAY], {'flags': 258}), ([DAY], {'flags': 8194}),
    ([DAY], {'flags': 66}), ([DAY], {'flags': 18}),
    ([DAY], {'flags': 65538}), ([DAY], {'flags': 10}),
    ([DAY], {'flags': 32770}), ([DAY], {'flags': 4098}),
    ([DAY], {'flags': 2050}), ([None], {'flags': None}),
]
LEB_CASES = COMMON + [
    ([DAY], {'backwards': True}), ([DAY], {'backwards': 'backward'}),
    ([DAY], {'backwards': ' forward '}), ([DAY], {'backwards': 32768}),
    ([DAY], {'backwards': None}), ([DAY], {'backwards': 'sideways'}),
    ([None], {'backwards': None}),
]
SWISS_CASES = COMMON + [
    ([DAY], {'backwards': True}), ([DAY], {'flags': 2**65}),
    ([DAY], {'flags': 2**31}), ([DAY], {'flags': 1}),
]
DECODE = '''def decode(value):
 """Construct only original scalar/bit/index callbacks, never a crossing."""
 if not isinstance(value,dict):return value
 class Operand:
  def fail(self,operation):
   error=RuntimeError('original lunar crossing '+operation)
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
   value=ephe.mooncross_node_ut(*[decode(x) for x in args],**{k:decode(v) for k,v in kwargs.items()})
   out={'value':value,'type':type(value).__name__}
  except BaseException as error:out={'error':qualified_exception_class(type(error))}
  out['warnings']=[[w.category.__name__,str(w.message)] for w in emitted]
  results.append(out)
print(json.dumps(results,default=repr))
'''


class OracleNodecrossUtTests(unittest.TestCase):
    def compare_cases(self, engine, python):
        """Compare complete three-float tuples/errors at1e-9 days/degrees.

        Source coordinate units, original flags, free/C required/default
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
        maximum_time = 0.0
        maximum_coordinate = 0.0
        matched_values = 0
        for index, ((args, kwargs), wanted) in enumerate(zip(cases, expected)):
            if 'incomplete' in wanted:
                misses.append(index)
                continue
            with warnings.catch_warnings(record=True) as emitted:
                warnings.simplefilter('always')
                try:
                    value = backend.ephe.mooncross_node_ut(*[decode(x) for x in args],
                                                    **{k: decode(v) for k, v in kwargs.items()})
                    actual = {'value': value, 'type': type(value).__name__}
                except BaseException as error:
                    actual = {'error': protocol.qualified_exception_class(type(error))}
                actual['warnings'] = [[w.category.__name__, str(w.message)] for w in emitted]
            normalized = json.loads(json.dumps(actual, default=repr))
            failed = normalized != wanted
            if 'value' in actual and 'value' in wanted:
                words = list(actual['value'])
                reference = list(wanted['value'])
                self.assertEqual(len(words), 3)
                self.assertEqual(len(reference), 3)
                delta = max(abs(a - b) for a, b in zip(words, reference))
                maximum_time = max(maximum_time, abs(words[0] - reference[0]))
                maximum_coordinate = max(maximum_coordinate, *(abs(a - b) for a, b in zip(words[1:], reference[1:])))
                maximum = max(maximum, delta)
                matched_values += 1
                failed = (not math.isfinite(delta) or delta > 1e-9 or actual['type'] != wanted['type']
                          or any(type(a).__name__ != 'float' for a in actual['value'])
                          or actual['warnings'] != wanted['warnings'])
            if failed:
                misses.append(index)
                print('failing input', engine, index, args, kwargs, 'actual error', normalized.get('error'),
                      'source error', wanted.get('error'), 'actual warnings', actual['warnings'],
                      'source warnings', wanted.get('warnings'))
        print(engine, 'cases', len(cases), 'errors', sum('error' in x for x in expected),
              'results', sum('value' in x for x in expected), 'paired_results', matched_values,
              'max_time_days', maximum_time, 'max_coordinate_native_units', maximum_coordinate,
              'max_word_delta', maximum, 'mismatches', len(misses))
        self.assertEqual(misses, [], 'complete finite lunar crossing gate failed')

    @unittest.skipUnless(protocol.ENGINE == "libephemeris" and LEB_PYTHON and protocol.SDK_DIGEST, 'immutable LEB source required')
    def test_selected_leb(self):
        self.compare_cases('libephemeris', LEB_PYTHON)

    @unittest.skipUnless(protocol.ENGINE == "swisseph" and SOURCE and SWISS_PYTHON and protocol.SDK_DIGEST, 'immutable Swiss source required')
    def test_selected_swiss(self):
        self.compare_cases('swisseph', SWISS_PYTHON)


if __name__ == '__main__':
    unittest.main()
