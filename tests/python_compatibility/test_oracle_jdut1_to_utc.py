"""Finite UT1-to-UTC source gate; complete civil reference tuples remain in RAM."""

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
DAY = 2451545.0
COMMON = [
    ([], {}), ([], {'bad': 0}), ([DAY, 1, 0], {}),
    ([DAY], {'bad': 0}), ([None], {}), (['date'], {}), ([[]], {}),
    ([DAY, None], {}), ([DAY, 'calendar'], {}), ([DAY, []], {}),
    ([DAY, 99], {}), ([DAY, -1], {}), ([DAY, 2], {}),
    ([None, 99], {}), (['date', 99], {}),
    ([DAY], {}), ([DAY, 0], {}), ([DAY, 1], {}),
    ([DAY, False], {}), ([DAY, True], {}), ([DAY, 1.0], {}),
    ([1721059.5, 0], {}), ([1721059.5, 1], {}),
    ([2433282.5], {}), ([2441317.5], {}), ([2441317.5005], {}),
    ([2441317.50049, 0], {}), ([2457754.500789167], {}),
    ([2457754.500795], {}), ([2464328.5], {}), ([2464328.5008, 0], {}),
    ([2460111.0208333335], {}),
    ([2457754.499996], {}), ([2441317.49999, 0], {}),
]
LEB_CASES = COMMON + [
    ([], {'jd_ut1': DAY}), ([], {'jd_ut1': DAY, 'calendar': 0}),
    ([DAY], {'calendar': 0}), ([DAY], {'jd_ut1': DAY}),
    ([DAY], {'cal': 1}), ([], {'tjdut': DAY}),
]
SWISS_CASES = COMMON + [
    ([], {'tjdut': DAY}), ([], {'tjdut': DAY, 'cal': 0}),
    ([DAY], {'cal': 0}), ([DAY], {'tjdut': DAY}),
    ([DAY], {'calendar': 1}), ([], {'jd_ut1': DAY}),
]
DRIVER = protocol.DRIVER + '''
results=[]
for args,kwargs in json.loads(sys.argv[2]):
 with warnings.catch_warnings(record=True) as emitted:
  warnings.simplefilter('always')
  try:
   value=ephe.jdut1_to_utc(*args,**kwargs)
   out={'value':value,'type':type(value).__name__,'field_types':[type(x).__name__ for x in value]}
  except BaseException as error:out={'error':qualified_exception_class(type(error))}
  out['warnings']=[[w.category.__name__,str(w.message)] for w in emitted]
  results.append(out)
print(json.dumps(results,default=repr))
'''


class OracleJdut1ToUtcTests(unittest.TestCase):
    def compare_cases(self, engine, python):
        """Compare full binding/errors and all six civil fields with original types.

        Original UT1 day/calendar binding, pre1972/from2035 UT1 labels, UTC
        epoch/leap boundaries and all six components remain enabled. First five
        fields and every type match exactly; seconds use1e-9 seconds.
        No reference civil tuple is persisted or fabricated.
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
        maximum_seconds = 0.0
        paired = 0
        for index, ((args, kwargs), wanted) in enumerate(zip(cases, expected)):
            with warnings.catch_warnings(record=True) as emitted:
                warnings.simplefilter('always')
                try:
                    value = backend.ephe.jdut1_to_utc(*args, **kwargs)
                    actual = {'value': value, 'type': type(value).__name__}
                except BaseException as error:
                    actual = {'error': protocol.qualified_exception_class(type(error))}
                actual['warnings'] = [[w.category.__name__, str(w.message)] for w in emitted]
            normalized = json.loads(json.dumps(actual, default=repr))
            failed = normalized != wanted
            if 'value' in actual and 'value' in wanted:
                self.assertEqual(len(actual['value']), 6)
                self.assertEqual(len(wanted['value']), 6)
                delta = abs(actual['value'][5] - wanted['value'][5])
                maximum_seconds = max(maximum_seconds, delta)
                paired += 1
                failed = (not math.isfinite(delta) or delta > 1e-9
                          or normalized['value'][:5] != wanted['value'][:5]
                          or [type(x).__name__ for x in actual['value']] != wanted['field_types']
                          or actual['type'] != 'tuple' or actual['type'] != wanted['type']
                          or actual['warnings'] != wanted['warnings'])
            if failed:
                misses.append(index)
                print('failing input', engine, index, args, kwargs,
                      'actual error', normalized.get('error'), 'source error', wanted.get('error'),
                      'actual warnings', actual['warnings'], 'source warnings', wanted['warnings'],
                      'first5_same', normalized.get('value', [])[:5] == wanted.get('value', [])[:5],
                      'field_types_same', 'value' in actual and [type(x).__name__ for x in actual['value']] == wanted.get('field_types'))
        print(engine, 'cases', len(cases), 'errors', sum('error' in x for x in expected),
              'results', sum('value' in x for x in expected), 'paired_results', paired,
              'max_seconds', maximum_seconds, 'mismatches', len(misses))
        self.assertEqual(misses, [], 'complete finite UT1-to-UTC gate failed')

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
