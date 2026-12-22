"""Complete finite central durations and optional-backend/error protocols."""
import json
import os
import struct
import subprocess
import unittest
import warnings

import utc_sdk_support as sdk

backend = sdk.backend
SEED = 2460409.28
EPOCHS = [2451545.0, 2460310.5, 2459877.9583333335, 2460232.25, SEED, 2461619.9166666665]
CASES = [(jd, flags) for jd in EPOCHS
         for flags in (2, 0, 1, 4, 258, 32770, 33026, 65538, 66, -1, True, 1 << 40)]
CASES += [(None, 2), ('date', 2), (None, None), ('date', None),
          (SEED, None), (SEED, 3.5), (SEED, 'flag'), (SEED, {})]
DRIVER = sdk.DRIVER + '''
if sys.argv[3]=='libephemeris':
 ephe.set_calc_mode('leb')
 ephe.set_network_policy('sealed')
 ephe.set_precision_tier('base')
 ephe.set_leb_file(sys.argv[5])
results=[]
for case in json.loads(sys.argv[2]):
 day,flags=case
 # The public operation forwards only ephemeris bits after i32 extraction.
 if sys.argv[3]=='libephemeris' and isinstance(day,(int,float)) and isinstance(flags,int) and -(1<<31)<=flags<(1<<31):
  case=(day,flags&7)
 with warnings.catch_warnings(record=True) as records:
  warnings.simplefilter('always')
  try:
   getter=getattr(ephe,'calc_solar_eclipse_duration',None)
   out={'available':getter is not None}
   if getter is not None:out['value']=getter(*case)
  except Exception as error:
   out={'error':qualified_exception_class(type(error))}
 out['warnings']=[(w.category.__name__,str(w.message)) for w in records]
 results.append(out)
print(json.dumps(results,default=repr))
'''


class SolarDurationMixin:
    def compare(self, python, swiss):
        env = {k: v for k, v in os.environ.items() if not k.startswith('KERYKEION_')}
        engine = 'swisseph' if swiss else 'libephemeris'
        env.update(PYTHONDONTWRITEBYTECODE='1', KERYKEION_BACKEND=engine)
        proc = subprocess.run([python, '-B', '-c', DRIVER, sdk.SOURCE, json.dumps(CASES),
                               engine, sdk.SDK_DIGEST, str(sdk.DATA)],
                              cwd='/tmp', env=env, capture_output=True, text=True, timeout=300)
        self.assertEqual(proc.returncode, 0, 'source complete solar duration execution failed')
        expected = json.loads(proc.stdout)
        self.assertEqual(len(expected), len(CASES))
        if swiss:
            backend.ephe.select_analytical()
        else:
            backend.ephe.select_leb(sdk.DATA)
        self.addCleanup(backend.ephe.reopen)
        results = errors = matched_errors = absent = warnings_count = 0
        misses = []
        numeric_misses = []
        maximum = 0.0
        for index, (case, source) in enumerate(zip(CASES, expected)):
            with warnings.catch_warnings(record=True) as records:
                warnings.simplefilter('always')
                try:
                    getter = getattr(backend.ephe, 'calc_solar_eclipse_duration', None)
                    observed = {'available': getter is not None}
                    if getter is not None:
                        observed['value'] = getter(*case)
                except Exception as error:
                    observed = {'error': sdk.qualified_exception_class(type(error))}
            observed['warnings'] = [(w.category.__name__, str(w.message)) for w in records]
            warnings_count += len(records)
            normalized = json.loads(json.dumps(observed, default=repr))
            if 'error' in observed or 'error' in source:
                errors += 1
                if normalized == source:
                    matched_errors += 1
                else:
                    misses.append(index)
                    if os.environ.get('KERYKEION_ORACLE_ERROR_DIAGNOSTICS'):
                        print('protocol input', index, 'source', {k: v for k, v in source.items() if k != 'value'},
                              'native', {k: v for k, v in normalized.items() if k != 'value'})
                continue
            if observed['available'] != source['available'] or normalized['warnings'] != source['warnings']:
                misses.append(index)
            if not observed['available']:
                absent += 1
                continue
            results += 1
            self.assertIs(type(observed['value']), float)
            delta = abs(observed['value'] - source['value'])
            maximum = max(maximum, delta)
            if struct.pack('>d', observed['value']) != struct.pack('>d', source['value']):
                numeric_misses.append(index)
        print(f'solar duration {"Swiss" if swiss else "LEB"} cases={len(CASES)} results={results} '
              f'exact_error_types={matched_errors}/{errors} absent={absent} warnings={warnings_count} '
              f'protocol_misses={len(misses)} numeric_misses={len(numeric_misses)} '
              f'maximum_minutes_delta={maximum:.6e}')
        if misses:
            print('protocol_miss_input_indices', misses)
        if numeric_misses:
            print('numeric_miss_input_indices', numeric_misses)
        self.assertEqual(misses, [], 'complete source/native presence/error/warning protocol mismatch')
        self.assertEqual(numeric_misses, [], 'binary64 duration mismatch at input indices')


@unittest.skipUnless(sdk.ENGINE == 'libephemeris' and sdk.LIB_PYTHON and sdk.SDK_DIGEST,
                     'requires the admitted LibEphemeris SDK')
class OracleSolarDurationTests(SolarDurationMixin, unittest.TestCase):
    def test_complete_central_minutes_and_errors(self):
        self.compare(sdk.LIB_PYTHON, False)


@unittest.skipUnless(sdk.ENGINE == 'swisseph' and sdk.SOURCE and sdk.SWISS_PYTHON and sdk.SDK_DIGEST,
                     'requires the admitted Swiss source')
class OracleSwissSolarDurationTests(SolarDurationMixin, unittest.TestCase):
    def test_optional_duration_getter_absence(self):
        self.compare(sdk.SWISS_PYTHON, True)


if __name__ == '__main__':
    unittest.main()
