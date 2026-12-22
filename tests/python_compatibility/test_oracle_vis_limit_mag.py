"""Complete finite limiting-magnitude tuples and source refusal classes."""
import inspect
import json
import math
import os
import struct
import unittest
import warnings

from configuration_setter_sdk_support import CONFIGURE, reference as run_reference, sdk


SEED = 2460310.5
SITE = (12.5, 41.9, 0.0)
ATMO = (1013.25, 15.0, 50.0, 0.0)
OBSERVER = (36.0, 1.0, 0.0, 0.0, 0.0, 0.0)
CASES = [(SEED + shift, SITE, ATMO, OBSERVER, 'Venus', flags)
         for shift in (0.0, 0.25) for flags in (0, 2, 4096, 8192, 16384, 32768, 12288, 49152)]
CASES += [(SEED + 0.25, SITE, ATMO, OBSERVER, name, 2)
          for name in ('Moon', 'Mercury', 'Mars', 'Jupiter', 'Saturn', 'Uranus', 'Neptune', 'Pluto', 14, 'Regulus', 'Reg%', 'Regulus,', '1')]
CASES += [(SEED + 0.25, (), (), (), 'Venus', 2),
          (SEED + 0.25, SITE, ATMO, (36.0, 1.0, True, 7.0, 50.0, 0.9), 'Venus', 512),
          (SEED + 0.25, SITE, ATMO, OBSERVER, 'Venus', (1 << 40) | 4096),
          (None, None, None, None, '', None),
          (SEED, None, ATMO, OBSERVER, 'Venus', 2),
          (SEED, SITE, None, OBSERVER, 'Venus', 2),
          (SEED, SITE, ATMO, None, 'Venus', 2),
          (None, SITE, ATMO, OBSERVER, 'Sun', 2),
          (SEED, SITE, ATMO, OBSERVER, 'Sun', 2),
          (SEED, SITE, ATMO, OBSERVER, '0', 2),
          (SEED, SITE, ATMO, OBSERVER, '999', 2),
          (SEED, SITE, ATMO, OBSERVER, 'unknown-star', 2),
          (SEED, SITE, ATMO, OBSERVER, 'Venus', None)]
def failure_record(error, exception_class):
    record = {"error": exception_class(type(error))}
    if hasattr(error, "star_id") and hasattr(error, "search_type"):
        record["star_id"] = error.star_id
        record["search_type"] = error.search_type
    return record


DRIVER = sdk.DRIVER + CONFIGURE + inspect.getsource(failure_record) + '''
results=[]
for case in json.loads(sys.argv[2]):
 with warnings.catch_warnings(record=True) as records:
  warnings.simplefilter('always')
  try:
   getter=getattr(ephe,'vis_limit_mag',None)
   out={'available':getter is not None}
   if getter is not None:out['value']=getter(*case)
  except Exception as error:
   out = failure_record(error, qualified_exception_class)
 out['warnings']=[(w.category.__name__,str(w.message)) for w in records]
 results.append(out)
print(json.dumps(results,default=repr))
'''


class VisLimitMagMixin:
    def compare(self, swiss):
        cases = CASES
        owner, expected = run_reference(
            self, 'swisseph' if swiss else 'libephemeris', cases, DRIVER, timeout=300,
        )
        results = errors = matched_errors = absent = warnings_count = 0
        misses = []
        numeric_misses = []
        maximum = 0.0
        scalar_words = 0
        for index, (case, source) in enumerate(zip(cases, expected, strict=True)):
            with warnings.catch_warnings(record=True) as records:
                warnings.simplefilter('always')
                try:
                    getter = getattr(owner, 'vis_limit_mag', None)
                    observed = {'available': getter is not None}
                    if getter is not None:
                        observed['value'] = getter(*case)
                except Exception as error:
                    observed = failure_record(error, sdk.qualified_exception_class)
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
            value = observed['value']
            self.assertIs(type(value), tuple)
            self.assertEqual(len(value), 2)
            self.assertIs(type(value[0]), float)
            self.assertIs(type(value[1]), tuple)
            self.assertEqual(len(value[1]), 10)
            self.assertEqual(value[0], source['value'][0], 'actual native vision status differs')
            for word, reference in zip(value[1], source['value'][1], strict=True):
                self.assertIs(type(word), float)
                delta = abs(word - reference)
                if not math.isfinite(delta):
                    delta = math.inf
                maximum = max(maximum, delta)
                scalar_words += 1
                if delta > 1e-9 or struct.pack('>d', word) != struct.pack('>d', reference):
                    numeric_misses.append(index)
        print(f'visual limit mag {"Swiss" if swiss else "LEB"} cases={len(cases)} results={results} '
              f'full_errors={matched_errors}/{errors} absent={absent} warnings={warnings_count} '
              f'protocol_misses={len(misses)} numeric_misses={len(numeric_misses)} '
              f'scalar_words={scalar_words} maximum_delta={maximum:.6e}')
        if misses:
            print('protocol_miss_input_indices', misses)
        if numeric_misses:
            print('numeric_miss_input_indices', numeric_misses)
        self.assertEqual(misses, [], 'complete source/native presence/error/warning protocol mismatch')
        self.assertEqual(numeric_misses, [], 'unchanged strict1e-9 component gate fails at input indices')


@unittest.skipUnless(sdk.ENGINE == "libephemeris", "requires selected LibEphemeris")
class OracleVisLimitMagUtTests(VisLimitMagMixin, unittest.TestCase):
    def test_complete_visibility_words_and_errors(self):
        self.compare(False)


if __name__ == '__main__':
    unittest.main()
