"""Finite original solar-extension invocation outcomes; event vectors in RAM."""

import json
import math
import unittest
import warnings

from configuration_setter_sdk_support import CONFIGURE, reference, sdk

DAY = 2451545.0
MAXIMUM_CASES = [
    ([], {}), ([], {'bad': 0}), ([DAY], {'jd_approx': DAY}),
    ([DAY, None, None, 0.0, 0.125, 2, 0], {}), ([DAY], {'bad': 0}),
    ([], {'lat': None}), ([None, 32.7], {'lat': None}),
    ([], {'jd': DAY}), ([], {'jd_approx': None, 'bad': 0}),
    ([None], {}), ([DAY], {'lat': 32.7}), ([DAY], {'lon': -96.8}),
    (['date'], {}), ([DAY], {'search_range': None}),
    ([DAY], {'search_range': 'range'}),
    ([{'kind': 'subtract_error'}], {}),
    ([None], {'altitude': {'kind': 'unused'}, 'flags': {'kind': 'unused'}}),
    ([DAY, 32.7, -96.8], {'altitude': 'height'}),
    ([DAY, 32.7, -96.8], {'altitude': None}),
    ([DAY, 32.7, -96.8], {'altitude': {'kind': 'float_error'}}),
    ([], {'jd_approx': DAY}),
    ([DAY], {'altitude': {'kind': 'unused'}, 'flags': {'kind': 'unused'}}),
    ([], {'jd_approx': DAY, 'lat': 32.7, 'lon': -96.8, 'altitude': 1250.0, 'search_range': 0.0, 'flags': None}),
]
DURATION_CASES = [
    ([], {}), ([], {'bad': 0}), ([DAY], {'jd_max': DAY}),
    ([DAY, 2, 0], {}), ([DAY], {'bad': 0}),
    ([], {'flags': 2}), ([None, None], {'flags': 2}),
    ([], {'jd': DAY}), ([], {'jd_max': None, 'bad': 0}),
    ([None], {'flags': None}), ([None], {'flags': 'flags'}),
    ([None], {'flags': {'kind': 'and_error'}}),
    (['date'], {}), ([None], {}), ([None], {}),
    ([], {'jd_max': DAY}), ([DAY], {'flags': 2**40 | 2}),
    ([], {'jd_max': DAY, 'flags': 32768 | 2}),
]
CASES = {'sol_eclipse_max_time': MAXIMUM_CASES, 'calc_solar_eclipse_duration': DURATION_CASES}

DECODE = '''
def decode(value):
 """Create original scalar callbacks or unused objects from input descriptors."""
 if not isinstance(value,dict):return value
 tag=value['kind']
 if tag=='unused':return object()
 class Operand:
  def fail(self):
   error=RuntimeError('original solar failure');error.add_note('original solar note');raise error
  def __sub__(self,other):self.fail()
  def __and__(self,other):self.fail()
  def __float__(self):self.fail()
 return Operand()
'''
OBSERVE = DECODE + """
def observe(owner, name, args, kwargs):
    with warnings.catch_warnings(record=True) as emitted:
        warnings.simplefilter('always')
        try:
            value = getattr(owner, name)(*[decode(x) for x in args],
                                         **{k: decode(v) for k, v in kwargs.items()})
            result = {'value': value, 'type': type(value).__name__}
            if isinstance(value, tuple):
                result['word_types'] = [type(word).__name__ for word in value]
        except BaseException as error:
            result = {'error': qualified_exception_class(type(error))}
    result['warnings'] = [[w.category.__name__, str(w.message)] for w in emitted]
    return result
"""
DRIVER = sdk.DRIVER + CONFIGURE + OBSERVE + """
name = sys.argv[6]
print(json.dumps([observe(ephe, name, args, kwargs)
                  for args, kwargs in json.loads(sys.argv[2])]))
"""
_context = {'warnings': warnings, 'qualified_exception_class': sdk.qualified_exception_class}
exec(OBSERVE, _context)
observe = _context['observe']


class OracleSolarExtensionInvocationTests(unittest.TestCase):
    def compare_cases(self, engine, name):
        cases = CASES[name]
        lib_maximum = engine == 'libephemeris' and name == 'sol_eclipse_max_time'
        projected_requests = (
            [([DAY], {}), ([], {**MAXIMUM_CASES[22][1], 'flags': 2})]
            if lib_maximum else []
        )
        owner, expected = reference(self, engine, cases + projected_requests, DRIVER, name)
        projections = dict(zip((21, 22), expected[len(cases):])) if lib_maximum else {}
        expected = expected[:len(cases)]
        for index, ((args, kwargs), wanted) in enumerate(zip(cases, expected, strict=True)):
            with self.subTest(engine=engine, operation=name, case=index):
                actual = json.loads(json.dumps(observe(owner, name, args, kwargs)))
                if engine == "swisseph":
                    self.assertEqual(wanted, {"error": "builtins.AttributeError", "warnings": []})
                if index in projections:
                    self.assertEqual(wanted, {"error": "builtins.TypeError", "warnings": []})
                    wanted = projections[index]
                if 'value' in actual and 'value' in wanted:
                    self.assertEqual(actual.keys(), wanted.keys())
                    observed, reference_value = actual.pop('value'), wanted.pop('value')
                    self.assertEqual(actual, wanted)
                    left = observed if isinstance(observed, list) else [observed]
                    right = reference_value if isinstance(reference_value, list) else [reference_value]
                    for value, target in zip(left, right, strict=True):
                        self.assertTrue(math.isfinite(value))
                        self.assertLessEqual(abs(value - target), 1e-9)
                else:
                    self.assertEqual(actual, wanted)
        print(f'{engine} {name} cases={len(cases)}')

    def test_selected_leb_maximum_invocation(self):
        self.compare_cases('libephemeris', 'sol_eclipse_max_time')

    def test_selected_leb_duration_invocation(self):
        self.compare_cases('libephemeris', 'calc_solar_eclipse_duration')

    def test_selected_swiss_maximum_invocation(self):
        self.compare_cases('swisseph', 'sol_eclipse_max_time')

    def test_selected_swiss_duration_invocation(self):
        self.compare_cases('swisseph', 'calc_solar_eclipse_duration')


if __name__ == '__main__':
    unittest.main()
