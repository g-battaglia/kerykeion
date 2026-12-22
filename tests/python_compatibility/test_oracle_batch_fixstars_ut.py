"""Replay the historical batch matrix against the pinned native SDK."""
import json
import math
import unittest
import warnings

from configuration_setter_sdk_support import CONFIGURE, reference, sdk
from fixed_star_matrix_support import (
    STAR_FAILURE, compare_missing_site, compare_star_error, star_failure,
)

CASES = [dict(stars=['Spica', 'Sirius', 'Spica'], jd=2451545.0, flags=flag)
         for flag in (0, 2, 258, 130, 2050, 2306, 8194, 4098, 6146, 10, 16386, 18, 514, 1026)]
CASES += [dict(stars=['Spica', 'Sirius'], jd=2460111.0208333335, flags=flag, mode=mode)
          for mode, flag in (([0], 65538), ([1], 67842), ([18], 65538), ([19], 65538),
                             ([20], 67842), ([34], 65538), ([256], 65538),
                             ([512], 67842), ([283], 65538),
                             ([255, 2451545.0, 23.0], 65538))]
CASES += [
    dict(stars=['Siri', 'Dog Star', 'Sirius,wrong', ',alCMa', list('Sirius')]),
    dict(stars=['unknown', 'Spica', '', 'Sirius'], skip=True),
    dict(stars=['Spica', 'unknown'], warm=True),
    dict(stars=['Spica', '²'], skip=True),
    dict(stars=['Spica', {'bytes': '5370696361'}], skip=True),
    dict(stars=[list('unknown')]),
    dict(stars=[], jd=float('nan')),
    dict(stars=['unknown', ''], jd=float('nan'), skip=True),
    dict(stars=['Spica', 'unknown'], jd=float('nan')),
    dict(stars=[], flags='2'),
    dict(stars=['Spica'], generator=True),
    dict(stars=['Spica', 'Sirius'], flags=32770, generator=True),
    dict(stars=['Spica', 'Sirius'], flags=32770, site=False),
    dict(stars=['Spica', 'Sirius'], flags=32770, site=False, skip=True),
    dict(stars=['unknown', 'Spica'], skip=1),
    dict(stars=['Spica'], skip='bomb'),
    dict(stars=['unknown'], skip='bomb'),
    dict(stars=['Spica', 'Sirius'], flags=32770, callback='error', skip=True),
    dict(stars=['Spica', 'Sirius'], flags=32770, callback='error', warm=True),
    dict(stars=['Spica', 'Sirius'], flags=32770, callback='cancel', skip=True),
    dict(stars=['Spica', 'unknown'], flags=32770, callback='other_body'),
    dict(stars=['Spica'], flags=32770, callback='substitute'),
    dict(stars=['Spica', 'unknown'], flags=32770, callback='substitute_unknown', skip=True),
    dict(stars=['Spica', 'Sirius'], flags=32770, generator_failure='cancel', skip=True),
    dict(stars=['Spica', 'Sirius'], flags=32770, generator_failure='error', skip=True),
    dict(stars=['Spica', 'Sirius'], flags=65538, mode=[20], callback='metadata'),
]
COMMON = '''
class BoolBomb:
 def __bool__(self):raise AssertionError('skip truth was requested')
def decode(value):
 if isinstance(value,dict) and 'bytes' in value:return bytes.fromhex(value['bytes'])
 return value
def run_case(spec):
 reset()
 ephe.set_sid_mode(*spec.get('mode',[0]))
 if spec.get('site',True):ephe.set_topo(12.5,41.9,100)
 token=ephe.start_tracing();calls=[];original=ephe.fixstar_ut;original_mode=getattr(ephe,'get_sid_mode',None)
 def acquire(query,jd,flags):
  calls.append(query)
  kind=spec.get('callback')
  if kind=='other_body':ephe.calc_ut(jd,0,2)
  if kind=='error' and query=='Sirius':raise Error('injected star failure')
  if kind=='cancel' and query=='Sirius':raise KeyboardInterrupt('batch cancellation')
  if kind=='substitute' or (kind=='substitute_unknown' and query=='unknown'):
   return original('Sirius',jd,flags)
  return original(query,jd,flags)
 try:
  if spec.get('warm'):original('Sirius',2451545.0,2)
  if spec.get('callback'):ephe.fixstar_ut=acquire
  if spec.get('callback')=='metadata':
   def changed_mode():raise AssertionError('public mode alias used')
   ephe.get_sid_mode=changed_mode
  stars=[decode(value) for value in spec['stars']]
  if spec.get('generator'):stars=iter(stars)
  if spec.get('generator_failure'):
   items=stars
   def failed_iteration():
    ephe.calc_ut(spec.get('jd',2451545.0),0,2)
    yield items[0]
    if spec['generator_failure']=='cancel':raise KeyboardInterrupt('batch cancellation')
    raise Error('batch iteration failure')
   stars=failed_iteration()
  skip=spec.get('skip',False)
  if skip=='bomb':skip=BoolBomb()
  try:
   result=ephe.batch_fixstars_ut(stars,spec.get('jd',2451545.0),spec.get('flags',2),skip_errors=skip)
   error=None
  except BaseException as exc:
   result=None;error=star_failure(exc)
  return [result,error,ephe.get_trace_results(),calls]
 finally:
  ephe.fixstar_ut=original
  if original_mode is None:
   if hasattr(ephe,'get_sid_mode'):del ephe.get_sid_mode
  else:ephe.get_sid_mode=original_mode
  reset_trace(token)

def observe(spec):
 with warnings.catch_warnings(record=True) as emitted:
  warnings.simplefilter('always')
  result,error,trace,calls=run_case(spec)
 return result,error,trace,calls,[(item.category.__name__,str(item.message)) for item in emitted]
'''
DRIVER = sdk.DRIVER + CONFIGURE + '''
Error=ephe.Error
def reset():
 ephe.reset_session()
def reset_trace(token):token.reset()
''' + STAR_FAILURE + COMMON + '''
print(json.dumps([observe(case) for case in json.loads(sys.argv[2])]))
'''


class BatchStarOracle(unittest.TestCase):
    def compare_errors(self, index, actual, expected):
        if index == 36:
            compare_missing_site(self, actual, expected)
        elif expected == {'class': 'libephemeris.exceptions.Error'}:
            self.assertEqual(actual, {'class': sdk.qualified_exception_class(sdk.backend.Error)})
        else:
            compare_star_error(self, actual, expected)

    def test_new_batch_branches_results_errors_and_actual_traces(self):
        owner, expected = reference(self, 'libephemeris', CASES, DRIVER)
        namespace = dict(ephe=owner, Error=sdk.backend.Error, warnings=warnings,
                         reset=sdk.backend.reset_ephemeris_session, star_failure=star_failure,
                         reset_trace=owner.reset_tracing)
        exec(COMMON, namespace)
        words = result_cases = error_cases = 0
        maximum = 0.0
        for index, (case, record) in enumerate(zip(CASES, expected, strict=True)):
            with self.subTest(case=index, request=case):
                result, error, trace, calls, emitted = json.loads(json.dumps(namespace['observe'](case)))
                ref_result, ref_error, ref_trace, ref_calls, ref_emitted = record
                self.assertEqual(calls, ref_calls)
                self.assertEqual(emitted, ref_emitted)
                if index == 44:
                    # A failed batch preserves the caller's trace. The SDK
                    # records the successful first slot before the second fails.
                    self.assertEqual(trace, {})
                    self.assertEqual(ref_trace, {'1000002': 'LEB'})
                else:
                    self.assertEqual(trace, ref_trace)
                self.compare_errors(index, error, ref_error)
                if ref_error is not None:
                    error_cases += 1
                    self.assertIsNone(result)
                    self.assertIsNone(ref_result)
                    continue
                result_cases += 1
                for slot, ref_slot in zip(result, ref_result, strict=True):
                    if slot is None or ref_slot is None:
                        self.assertEqual(slot, ref_slot)
                        continue
                    self.assertEqual(slot[1:], ref_slot[1:])
                    self.assertEqual(len(slot[0]), 6)
                    for value, ref_value in zip(slot[0], ref_slot[0], strict=True):
                        delta = abs(value - ref_value)
                        maximum = max(maximum, delta)
                        words += 1
                        self.assertTrue(math.isfinite(delta))
                        self.assertLessEqual(delta, 1e-9)
        print(f'batch UT: cases={len(CASES)}, result_cases={result_cases}, error_cases={error_cases}, '
              f'words={words}, max_abs={maximum:.12e}', flush=True)


if __name__ == '__main__':
    unittest.main()
