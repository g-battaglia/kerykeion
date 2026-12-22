"""Complete finite heliacal phenomena tuples and source refusal classes."""
import json
import math
import os
import struct
import unittest
import warnings

from configuration_setter_sdk_support import CONFIGURE, reference as run_reference, sdk


SEED = 2460310.5
SITE = (12.5, 41.9, 0.0)
ATMO = (1013.25, 15.0, 40.0, 0.0)
OBSERVER = (36.0, 1.0, 0.0, 0.0, 0.0, 0.0)
CASES = [(SEED, SITE, ATMO, OBSERVER, name, event, flags)
         for name, event, flags in [('Venus', 1, 2), ('Venus', 1, 0),
                                   ('Venus', 3, 2), ('Moon', 3, 2),
                                   ('Sun', 1, 2), ('Regulus', 1, 2), ('Mars', 4, 2)]]
CASES += [(SEED, SITE, ATMO, (36.0, 1.0, 1.0, 7.0, 50.0, 0.9), 'Venus', 1, 512),
          (SEED, (), (), (), 'Venus', 1, 2),
          (None, None, None, None, 'Venus', 0, None),
          (SEED, SITE, None, OBSERVER, 'Venus', 1, 2),
          (SEED, SITE, ATMO, OBSERVER, 'unknown-body', 0, 2),
          (SEED, SITE, ATMO, OBSERVER, 'Venus', 0, 2),
          (None, SITE, ATMO, OBSERVER, 'Venus', 1, 2),
          (SEED, SITE, ATMO, None, 'Venus', 1, 2),
          (SEED, SITE, ATMO, OBSERVER, 'Venus', 1, None)]
DRIVER = sdk.DRIVER + CONFIGURE + '''
results=[]
for case in json.loads(sys.argv[2]):
 with warnings.catch_warnings(record=True) as records:
  warnings.simplefilter('always')
  try:
   getter=getattr(ephe,'heliacal_pheno_ut',None)
   out={'available':getter is not None}
   if getter is not None:out['value']=getter(*case)
  except Exception as error:
   out = {'error': qualified_exception_class(type(error))}
 out['warnings']=[(w.category.__name__,str(w.message)) for w in records]
 results.append(out)
print(json.dumps(results,default=repr))
'''


class HeliacalPhenoMixin:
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
                    getter = getattr(owner, 'heliacal_pheno_ut', None)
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
            value = observed['value']
            self.assertIs(type(value), tuple)
            self.assertEqual(len(value), 50)
            for word, reference in zip(value, source['value'], strict=True):
                self.assertIs(type(word), float)
                delta = abs(word - reference)
                if not math.isfinite(delta):
                    delta = math.inf
                maximum = max(maximum, delta)
                scalar_words += 1
                if delta > 1e-9 or struct.pack('>d', word) != struct.pack('>d', reference):
                    numeric_misses.append(index)
        print(f'heliacal pheno ut {"Swiss" if swiss else "LEB"} cases={len(cases)} results={results} '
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
class OracleHeliacalPhenoUtTests(HeliacalPhenoMixin, unittest.TestCase):
    def test_complete_phenomena_words_and_errors(self):
        self.compare(False)


if __name__ == '__main__':
    unittest.main()
