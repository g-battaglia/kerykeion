"""Complete finite heliacal visibility tuples and source error protocols."""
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
CASES = [(SEED, SITE, ATMO, OBSERVER, 'Venus', 1, flags) for flags in (0, 2, 1024)]
CASES += [(SEED, SITE, ATMO, OBSERVER, name, event, 0)
          for name, event in (('Venus', 3), ('Mercury', 2), ('Regulus', 1))]
CASES += [(SEED, SITE, ATMO, (36.0, 1.0, 1.0, 7.0, 50.0, 0.9), 'Venus', 1, 512)]
CASES += [(SEED, (), (), (), 'Venus', 1, 1024)]
CASES += [(None, None, None, None, 'Venus', 0, None),
          (SEED, None, ATMO, OBSERVER, 'Venus', 1, 2),
          (SEED, SITE, None, OBSERVER, 'Venus', 1, 2),
          (SEED, SITE, ATMO, None, 'Venus', 1, 2)]
CASES += [(SEED, SITE, ATMO, OBSERVER, name, event, 2)
          for name, event in (('Sun', 1), ('Moon', 1), ('Moon', 2),
                              ('unknown-body', 1), ('Regulus', 3), ('Mars', 4))]
CASES += [(None, SITE, ATMO, OBSERVER, 'Venus', 1, 2),
          (SEED, SITE, ATMO, OBSERVER, 'Venus', 1, None)]
SWISS_CASES = [(SEED, SITE, ATMO, OBSERVER, 'Venus', 1, 4)]
DRIVER = sdk.DRIVER + CONFIGURE + '''
results=[]
for case in json.loads(sys.argv[2]):
 with warnings.catch_warnings(record=True) as records:
  warnings.simplefilter('always')
  try:
   getter=getattr(ephe,'heliacal_ut',None)
   out={'available':getter is not None}
   if getter is not None:out['value']=getter(*case)
  except Exception as error:
   out={'error':qualified_exception_class(type(error))}
 out['warnings']=[(w.category.__name__,str(w.message)) for w in records]
 results.append(out)
print(json.dumps(results,default=repr))
'''
SWISS_ARRAY_OBSERVATION = '''
import struct

def observe_arrays(owner, operation, args):
    with warnings.catch_warnings(record=True) as emitted:
        warnings.simplefilter("always")
        try:
            value = getattr(owner, operation)(*args)
        except Exception as error:
            result = {"error": qualified_exception_class(type(error))}
        else:
            assert type(value) is tuple
            if operation == "vis_limit_mag":
                status, result_words = value
                assert type(result_words) is tuple and len(result_words) == 10
                value = (status, *result_words)
            else:
                assert len(value) == (3 if operation == "heliacal_ut" else 50)
            assert all(type(word) is float for word in value)
            result = {"words": [struct.pack(">d", word).hex() for word in value]}
    result["warnings"] = [[item.category.__name__, str(item.message)] for item in emitted]
    return result
'''
_array_namespace = {"warnings": warnings, "qualified_exception_class": sdk.qualified_exception_class}
exec(SWISS_ARRAY_OBSERVATION, _array_namespace)
observe_arrays = _array_namespace["observe_arrays"]
SWISS_ARRAY_DRIVER = sdk.DRIVER + CONFIGURE + SWISS_ARRAY_OBSERVATION + '''
cases = json.loads(sys.argv[2])
print(json.dumps([observe_arrays(ephe, operation, args) for operation, args in cases]))
'''


def swiss_array_cases():
    cases = []
    for operation in ("heliacal_ut", "heliacal_pheno_ut", "vis_limit_mag"):
        # An invalid target/event also guards these malformed shapes from
        # entering a calculation on the earlier consumer.
        invalid = (2,) if operation == "vis_limit_mag" else (0, 2)
        for site, atmosphere, observer in (
            (SITE[:2], ATMO, OBSERVER),
            (SITE, ATMO[:3], OBSERVER),
            (SITE, ATMO, OBSERVER[:5]),
        ):
            cases.append((operation, (SEED, site, atmosphere, observer, "Sun", *invalid)))
        flags = (4,) if operation == "vis_limit_mag" else (1, 4)
        cases.append((operation, (SEED, SITE, ATMO, OBSERVER, "Venus", *flags)))
        cases.append((operation, (
            SEED, (*SITE, None), (*ATMO, None), (*OBSERVER, None), "Venus", *flags,
        )))
    return cases


class HeliacalUtMixin:
    def compare(self, swiss):
        cases = SWISS_CASES if swiss else CASES
        owner, expected = run_reference(
            self, 'swisseph' if swiss else 'libephemeris', cases, DRIVER, timeout=300,
        )
        results = errors = matched_errors = absent = warnings_count = 0
        misses = []
        numeric_misses = []
        maximum = 0.0
        time_words = 0
        for index, (case, source) in enumerate(zip(cases, expected, strict=True)):
            with warnings.catch_warnings(record=True) as records:
                warnings.simplefilter('always')
                try:
                    getter = getattr(owner, 'heliacal_ut', None)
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
            self.assertEqual(len(value), 3)
            for word, reference in zip(value, source['value'], strict=True):
                self.assertIs(type(word), float)
                delta = abs(word - reference)
                if not math.isfinite(delta):
                    delta = math.inf
                maximum = max(maximum, delta)
                time_words += 1
                if delta > 1e-9 or struct.pack('>d', word) != struct.pack('>d', reference):
                    numeric_misses.append(index)
        print(f'heliacal ut {"Swiss" if swiss else "LEB"} cases={len(cases)} results={results} '
              f'exact_error_types={matched_errors}/{errors} absent={absent} warnings={warnings_count} '
              f'protocol_misses={len(misses)} numeric_misses={len(numeric_misses)} '
              f'time_words={time_words} maximum_ut_delta={maximum:.6e}')
        if misses:
            print('protocol_miss_input_indices', misses)
        if numeric_misses:
            print('numeric_miss_input_indices', numeric_misses)
        self.assertEqual(misses, [], 'source/native presence, exception class or warnings differ')
        self.assertEqual(numeric_misses, [], 'unchanged strict1e-9 UT-day gate fails at input indices')


class OracleHeliacalUtTests(HeliacalUtMixin, unittest.TestCase):
    def test_complete_visibility_words_and_errors(self):
        self.compare(False)


class OracleSwissHeliacalUtTests(HeliacalUtMixin, unittest.TestCase):
    def test_actual_native_swiss_visibility_words(self):
        self.compare(True)
        cases = swiss_array_cases()
        owner, expected = run_reference(self, "swisseph", cases, SWISS_ARRAY_DRIVER)
        self.assertEqual(len(expected), 15)
        for (operation, args), record in zip(cases, expected, strict=True):
            with self.subTest(operation=operation, lengths=tuple(map(len, args[1:4]))):
                self.assertEqual(observe_arrays(owner, operation, args), record)


if __name__ == '__main__':
    unittest.main()
