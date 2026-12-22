"""Finite equation-of-time Source gate; reference day values remain in RAM."""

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
    ([], {}), ([], {'bad': 0}), ([DAY, 0], {}), ([DAY], {'bad': 0}),
    ([None], {}), (['date'], {}), (['2451545.0'], {}), ([[]], {}),
    ([DAY], {}), ([int(DAY)], {}), ([2460111.0208333335], {}),
    ([2415020.5], {}), ([2441317.5], {}), ([2451575.0], {}),
    ([2451855.0], {}), ([2457754.499996], {}), ([2464328.5], {}),
]
LEB_CASES = COMMON + [
    ([], {'jd': DAY}), ([DAY], {'jd': DAY}), ([], {'tjdut': DAY}),
    ([DAY], {'tjdut': DAY}), ([], {'jd': None, 'bad': 0}),
]
SWISS_CASES = COMMON + [
    ([], {'tjdut': DAY}), ([DAY], {'tjdut': DAY}), ([], {'jd': DAY}),
    ([DAY], {'jd': DAY}), ([], {'tjdut': None, 'bad': 0}),
]
DRIVER = protocol.DRIVER + '''
if sys.argv[3]=='swisseph':ephe.set_ephe_path(sys.argv[5])
results=[]
for args,kwargs in json.loads(sys.argv[2]):
 with warnings.catch_warnings(record=True) as emitted:
  warnings.simplefilter('always')
  try:
   value=ephe.time_equ(*args,**kwargs);out={'value':value,'type':type(value).__name__}
  except BaseException as error:out={'error':qualified_exception_class(type(error))}
  out['warnings']=[[w.category.__name__,str(w.message)] for w in emitted]
  results.append(out)
print(json.dumps(results,default=repr))
'''


class OracleTimeEquTests(unittest.TestCase):
    def compare_cases(self, engine, python):
        """Compare full binding/errors/warnings and day-valued native EoT.

        All declared original UT inputs remain enabled. Complete error records
        and float types agree exactly; native day values use unchanged1e-9 days.
        No reference Sun coordinates, clock or EoT values are persisted.
        """
        cases = LEB_CASES if engine == 'libephemeris' else SWISS_CASES
        env = {k: v for k, v in os.environ.items() if not k.startswith('KERYKEION_')}
        env.update(KERYKEION_BACKEND=engine, PYTHONDONTWRITEBYTECODE='1', LIBEPHEMERIS_PRECISION='base')
        run = subprocess.run([python, '-B', '-c', DRIVER, SOURCE, json.dumps(cases), engine, protocol.SDK_DIGEST,
                               os.environ.get("KERYKEION_EPHE_PATH", "")],
                             cwd='/tmp', env=env, capture_output=True, text=True, timeout=120)
        self.assertEqual(run.returncode, 0, run.stderr)
        expected = json.loads(run.stdout)
        self.assertEqual(len(expected), len(cases))
        misses = []
        maximum = 0.0
        paired = 0
        for index, ((args, kwargs), wanted) in enumerate(zip(cases, expected)):
            with warnings.catch_warnings(record=True) as emitted:
                warnings.simplefilter('always')
                try:
                    value = backend.ephe.time_equ(*args, **kwargs)
                    actual = {'value': value, 'type': type(value).__name__}
                except BaseException as error:
                    actual = {'error': protocol.qualified_exception_class(type(error))}
                actual['warnings'] = [[w.category.__name__, str(w.message)] for w in emitted]
            normalized = json.loads(json.dumps(actual, default=repr))
            failed = normalized != wanted
            if 'value' in actual and 'value' in wanted:
                delta = abs(actual['value'] - wanted['value'])
                maximum = max(maximum, delta)
                paired += 1
                failed = (not math.isfinite(delta) or delta > 1e-9
                          or actual['type'] != wanted['type'] or actual['type'] != 'float'
                          or actual['warnings'] != wanted['warnings'])
            if failed:
                misses.append(index)
                print('failing input', engine, index, args, kwargs,
                      'actual error', normalized.get('error'), 'source error', wanted.get('error'),
                      'actual warnings', actual['warnings'], 'source warnings', wanted['warnings'])
        print(engine, 'cases', len(cases), 'errors', sum('error' in x for x in expected),
              'results', sum('value' in x for x in expected), 'paired_results', paired,
              'max_days', maximum, 'mismatches', len(misses))
        self.assertEqual(misses, [], 'complete finite equation-of-time gate failed')

    @unittest.skipUnless(protocol.ENGINE == "libephemeris" and LEB_PYTHON and protocol.SDK_DIGEST,
                         "requires admitted Lib SDK")
    def test_selected_leb(self):
        self.compare_cases('libephemeris', LEB_PYTHON)

    @unittest.skipUnless(protocol.ENGINE == "swisseph" and SOURCE and SWISS_PYTHON and protocol.SDK_DIGEST,
                         "requires admitted Swiss source")
    def test_selected_swiss(self):
        self.compare_cases('swisseph', SWISS_PYTHON)


if __name__ == '__main__':
    unittest.main()
