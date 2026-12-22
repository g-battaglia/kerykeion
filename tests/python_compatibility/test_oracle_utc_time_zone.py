"""Finite UTC time-zone source gate; complete civil reference tuples remain in RAM."""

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
FIELDS = [2000, 1, 1, 12, 0, 0.0, 3.0]
COMMON = [
    ([], {}), ([2000], {}), ([], {'bad': 0}),
    (FIELDS, {'year': 2000}), (FIELDS + [0], {}),
    ([None, 1, 1, 12, 0, 0.0, 3.0], {}),
    (['year', 1, 1, 12, 0, 0.0, 3.0], {}),
    ([2000, None, 1, 12, 0, 0.0, 3.0], {}),
    ([2000, 1, None, 12, 0, 0.0, 3.0], {}),
    ([2000, 1, 1, None, 0, 0.0, 3.0], {}),
    ([2000, 1, 1, 12, None, 0.0, 3.0], {}),
    ([2000, 1, 1, 12, 0, None, 3.0], {}),
    ([2000, 1, 1, 12, 0, 'second', 3.0], {}),
    (FIELDS[:-1] + [None], {}), (FIELDS[:-1] + ['offset'], {}),
    ([2000.5, 1, 1, 12, 0, 0.0, 3.0], {}),
    ([2000, 13, 1, 12, 0, 0.0, 3.0], {}),
    ([2000, 1, 0, 12, 0, 0.0, 3.0], {}),
    ([2000, 1, 32, 12, 0, 0.0, 3.0], {}),
    ([2100, 2, 29, 12, 0, 0.0, 3.0], {}),
    ([2000, 1, 1, 24, 0, 0.0, 3.0], {}),
    ([2000, 1, 1, 12, 60, 0.0, 3.0], {}),
    ([2000, 1, 1, 12, 0, -1.0, 3.0], {}),
    (FIELDS, {}), ([2024, 1, 1, 0, 0, 0.0, 5.5], {}),
    ([2000, 1, 1, 0, 0, 0.0, 1.0], {}),
    ([2000, 12, 31, 23, 59, 59.125, -2.0], {}),
    ([0, 1, 1, 0, 0, 0.0, 1.0], {}),
    ([2000, 2, 29, 0, 0, 0.0, 1.0], {}),
    ([2016, 12, 31, 23, 59, 60.0, 0.0], {}),
    ([2016, 12, 31, 23, 59, 60.5, 3.0], {}),
    ([2000, 1, 1, 12, 0, 0.125, 1.0 / 120.0], {}),
    ([2000, 1, 1, 12, 0, 0.125, -1.0 / 120.0], {}),
    ([2000, 1, 1, 12.5, 0, 0.125, 3.0], {}),
    ([2000, 1, 1, 12, 0.5, 0.125, 3.0], {}),
    ([2000, 1, 1, 12, 0, 0.125, 24.0], {}),
    ([2000, 1, 1, 12, 0, 0.125, -24.0], {}),
]
LEB_CASES = COMMON + [
    ([], dict(year=2000, month=1, day=1, hour=12, minute=0, second=0.0, timezone_offset=3.0)),
    (FIELDS[:-1], {'timezone_offset': 3.0}), (FIELDS, {'offset': 3.0}),
    ([2000, 1, 1], dict(hour=12, minute=0, second=0.0, timezone_offset=3.0)),
]
SWISS_CASES = COMMON + [
    ([], dict(year=2000, month=1, day=1, hour=12, minutes=0, seconds=0.0, offset=3.0)),
    (FIELDS[:-1], {'offset': 3.0}), (FIELDS, {'timezone_offset': 3.0}),
    ([2000, 1, 1], dict(hour=12, minutes=0, seconds=0.0, offset=3.0)),
]
DRIVER = protocol.DRIVER + '''
results=[]
for args,kwargs in json.loads(sys.argv[2]):
 with warnings.catch_warnings(record=True) as emitted:
  warnings.simplefilter('always')
  try:
   value=ephe.utc_time_zone(*args,**kwargs)
   out={'value':value,'type':type(value).__name__,'field_types':[type(x).__name__ for x in value]}
  except BaseException as error:out={'error':qualified_exception_class(type(error))}
  out['warnings']=[[w.category.__name__,str(w.message)] for w in emitted]
  results.append(out)
print(json.dumps(results,default=repr))
'''


class OracleUtcTimeZoneTests(unittest.TestCase):
    def compare_cases(self, engine, python):
        """Compare full binding/errors and all six civil fields with original types.

        Offset sign/date normalization and seconds remain enabled. First five
        fields and their types must match exactly, including original opaque
        date fields on the Source no-day-shift branch; seconds use1e-9 seconds.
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
                    value = backend.ephe.utc_time_zone(*args, **kwargs)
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
                      'actual warnings', actual['warnings'], 'source warnings', wanted['warnings'])
        print(engine, 'cases', len(cases), 'errors', sum('error' in x for x in expected),
              'results', sum('value' in x for x in expected), 'paired_results', paired,
              'max_seconds', maximum_seconds, 'mismatches', len(misses))
        self.assertEqual(misses, [], 'complete finite UTC time-zone gate failed')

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
