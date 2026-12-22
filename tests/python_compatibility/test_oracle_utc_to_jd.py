"""Finite UTC-to-JD source gate; complete TT/UT1 reference pairs remain in RAM."""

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
FIELDS = [2000, 1, 1, 12, 0, 0.0]
COMMON = [
    ([], {}), ([2000], {}), ([], {'bad': 0}),
    (FIELDS, {'year': 2000}), (FIELDS + [1, 0], {}),
    ([None, 1, 1, 12, 0, 0.0], {}),
    (['year', 1, 1, 12, 0, 0.0], {}),
    ([2000, None, 1, 12, 0, 0.0], {}),
    ([2000, 1, None, 12, 0, 0.0], {}),
    ([2000, 1, 1, None, 0, 0.0], {}),
    ([2000, 1, 1, 12, None, 0.0], {}),
    ([2000, 1, 1, 12, 0, None], {}),
    ([2000, 1, 1, 12, 0, 'second'], {}),
    (FIELDS + [None], {}), (FIELDS + [2], {}),
    ([2000.5, 1, 1, 12, 0, 0.0], {}),
    ([2000, 13, 1, 12, 0, 0.0], {}),
    ([2000, 1, 0, 12, 0, 0.0], {}),
    ([2000, 1, 32, 12, 0, 0.0], {}),
    ([2100, 2, 29, 12, 0, 0.0], {}),
    ([2000, 1, 1, 24, 0, 0.0], {}),
    ([2000, 1, 1, 12, 60, 0.0], {}),
    ([2000, 1, 1, 12, 0, -1.0], {}),
    ([2017, 1, 1, 23, 59, 60.0], {}),
    (FIELDS, {}), ([2024, 1, 1, 0, 0, 0.0], {}),
    ([1960, 1, 1, 0, 0, 0.0], {}),
    ([2036, 1, 1, 0, 0, 0.0], {}),
    ([0, 1, 1, 0, 0, 0.0], {}),
    ([2000, 2, 29, 12, 0, 0.0], {}),
    ([2016, 12, 31, 23, 59, 60.0], {}),
    (FIELDS + [0], {}),
]
# Keep the original32 cases and append the newly exposed leap/era/keyword edges.
COMMON += [
    ([2016, 12, 31, 23, 59, 59.0], {}),
    ([2016, 12, 31, 23, 59, 60.5], {}),
    ([2016, 12, 31, 23, 59, 61.0], {}),
    ([2016, 12, 31, 22, 59, 60.0], {}),
    ([1960, 1, 1, 23, 59, 60.0], {}),
    ([2016, 12, 18, 23, 59, 60.0, 0], {}),
    ([2016, 12, 31, 23, 59, 60.0, 0], {}),
    ([1971, 12, 19, 0, 0, 0.0, 0], {}),
    ([2034, 12, 19, 0, 0, 0.0, 0], {}),
    ([2035, 1, 1, 0, 0, 0.0], {}),
    ([1972, 1, 1, 0, 0, 0.0], {}),
    ([2000, 1, 1, 12, 0, 0.125], {}),
    ([2000, 13, 1, 12, 0, -1.0], {}),
]
LEB_CASES = COMMON + [
    ([], dict(year=2000, month=1, day=1, hour=12, minute=0, second=0.0)),
    (FIELDS, {'calendar': 0}), (FIELDS, {'flag': 0}),
    ([], dict(year=2000, month=1, day=1, hour=12, minutes=0, seconds=0.0)),
    ([2000, 1, 1], dict(hour=12, minute=0, second=0.0)),
    (FIELDS[:5], {'second': 0.0}),
]
SWISS_CASES = COMMON + [
    ([], dict(year=2000, month=1, day=1, hour=12, minutes=0, seconds=0.0)),
    (FIELDS, {'flag': 0}), (FIELDS, {'calendar': 0}),
    ([], dict(year=2000, month=1, day=1, hour=12, minute=0, second=0.0)),
    ([2000, 1, 1], dict(hour=12, minutes=0, seconds=0.0)),
    (FIELDS[:5], {'seconds': 0.0}),
    (FIELDS, {'cal': 0}), (FIELDS, {'cal': None}),
]
DRIVER = protocol.DRIVER + '''
results=[]
for args,kwargs in json.loads(sys.argv[2]):
 with warnings.catch_warnings(record=True) as emitted:
  warnings.simplefilter('always')
  try:
   value=ephe.utc_to_jd(*args,**kwargs)
   out={'value':value,'type':type(value).__name__}
  except BaseException as error:out={'error':qualified_exception_class(type(error))}
  out['warnings']=[[w.category.__name__,str(w.message)] for w in emitted]
  results.append(out)
print(json.dumps(results,default=repr))
'''


class OracleUtcToJdTests(unittest.TestCase):
    def compare_cases(self, engine, python):
        """Compare original binding/errors and complete TT/UT1 pairs at1e-9 days.

        Every UTC/calendar input and every result word remains enabled;
        observed-table and configured native-clock differences are failures,
        never a substituted UT label, fitted DeltaT or dropped second word.
        Reference pairs remain in RAM; persisted evidence is inputs/errors/
        warnings/identity/status/count and scalar maxima only.
        """
        cases = LEB_CASES if engine == 'libephemeris' else SWISS_CASES
        env = {k: v for k, v in os.environ.items() if not k.startswith('KERYKEION_')}
        env.update(KERYKEION_BACKEND=engine, PYTHONDONTWRITEBYTECODE='1', LIBEPHEMERIS_PRECISION='base')
        run = subprocess.run([python, '-B', '-c', DRIVER, SOURCE, json.dumps(cases), engine,
                              protocol.SDK_DIGEST],
                             cwd='/tmp', env=env, capture_output=True, text=True, timeout=120)
        self.assertEqual(run.returncode, 0, run.stderr)
        expected = json.loads(run.stdout)
        self.assertEqual(len(expected), len(cases))
        misses = []
        maximum_tt = maximum_ut1 = 0.0
        paired = 0
        for index, ((args, kwargs), wanted) in enumerate(zip(cases, expected)):
            with warnings.catch_warnings(record=True) as emitted:
                warnings.simplefilter('always')
                try:
                    value = backend.ephe.utc_to_jd(*args, **kwargs)
                    actual = {'value': value, 'type': type(value).__name__}
                except BaseException as error:
                    actual = {'error': protocol.qualified_exception_class(type(error))}
                actual['warnings'] = [[w.category.__name__, str(w.message)] for w in emitted]
            normalized = json.loads(json.dumps(actual, default=repr))
            failed = normalized != wanted
            if 'value' in actual and 'value' in wanted:
                self.assertEqual(len(actual['value']), 2)
                self.assertEqual(len(wanted['value']), 2)
                deltas = [abs(a-b) for a, b in zip(actual['value'], wanted['value'])]
                maximum_tt = max(maximum_tt, deltas[0])
                maximum_ut1 = max(maximum_ut1, deltas[1])
                paired += 1
                failed = (any(not math.isfinite(x) or x > 1e-9 for x in deltas)
                          or actual['type'] != 'tuple' or actual['type'] != wanted['type']
                          or any(type(x).__name__ != 'float' for x in actual['value'])
                          or actual['warnings'] != wanted['warnings'])
            if failed:
                misses.append(index)
                print('failing input', engine, index, args, kwargs,
                      'actual error', normalized.get('error'), 'source error', wanted.get('error'),
                      'actual warnings', actual['warnings'], 'source warnings', wanted['warnings'])
        print(engine, 'cases', len(cases), 'errors', sum('error' in x for x in expected),
              'results', sum('value' in x for x in expected), 'paired_results', paired,
              'max_tt_days', maximum_tt, 'max_ut1_days', maximum_ut1, 'mismatches', len(misses))
        self.assertEqual(misses, [], 'complete finite UTC-to-JD gate failed')

    @unittest.skipUnless(
        protocol.ENGINE == "libephemeris" and LEB_PYTHON and protocol.SDK_DIGEST,
        "requires pinned LibEphemeris SDK oracle",
    )
    def test_selected_leb(self):
        self.compare_cases('libephemeris', LEB_PYTHON)

    @unittest.skipUnless(
        protocol.ENGINE == "swisseph" and SOURCE and SWISS_PYTHON and protocol.SDK_DIGEST,
        "requires pinned Swiss source oracle",
    )
    def test_selected_swiss(self):
        self.compare_cases('swisseph', SWISS_PYTHON)


if __name__ == '__main__':
    unittest.main()
