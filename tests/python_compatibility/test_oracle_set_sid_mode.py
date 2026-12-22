"""Finite complete setter matrix, retaining the strict defining-epoch failure.

Reference vectors exist only in subprocess memory. The enabled oracle compares
all inputs; no expected failure, skipped mode or relaxed angular gate is used.
"""
import json
import math
import unittest
import warnings

from configuration_setter_sdk_support import CONFIGURE, reference as sdk_reference, sdk

JDS = (2451545.0, 2460111.0208333335)
MODES = [(m, 0.0, 0.0) for m in range(47)]
MODES += [(255, 2451545.0, 24.0), (255, 2460111.0, 17.5)]
MODES += [(base | bit, 2451545.0, 24.0) for base in (0, 1, 255)
          for bit in (256, 512, 1024, 2048, 4096, 8192)]
MODES += [(m, 0.0, 0.0) for m in (-1, -2, -255, -(1 << 80), 47, 48, 254,
                                  (1 << 80) | 1, (1 << 80) | 255)]
OPERATIONS = (('get_ayanamsa_ut', ()), ('get_ayanamsa', ()),
              ('get_ayanamsa_ex_ut', (0,)), ('get_ayanamsa_ex_ut', (64,)),
              ('get_ayanamsa_ex', (0,)), ('get_ayanamsa_ex', (64,)),
              ('calc_ut', (0, 65538)), ('calc_ut', (1, 65538)),
              ('houses_ex', (41.9, 12.5, b'P', 65536)))
DRIVER = sdk.DRIVER + CONFIGURE + """
def capture(fn,*args):
 with warnings.catch_warnings(record=True) as seen:
  warnings.simplefilter('always')
  try: value=fn(*args);error=None
  except Exception as exc: value=None;error=[type(exc).__name__,str(exc)]
  return [value,error,[[type(w.message).__name__,str(w.message)] for w in seen]]
output=[]
for mode,t0,offset in json.loads(sys.argv[2]):
 entry=[capture(ephe.set_sid_mode,mode,t0,offset),[]]
 for jd in json.loads(sys.argv[6]):
  for operation,args in json.loads(sys.argv[7]):
   if operation=='houses_ex':args[2]=args[2].encode()
   entry[1].append(capture(getattr(ephe,operation),jd,*args))
 output.append(entry)
ephe.reset_session()
print(json.dumps(output))
"""


def capture(fn, *args):
    with warnings.catch_warnings(record=True) as seen:
        warnings.simplefilter('always')
        try:
            value = fn(*args)
            error = None
        except Exception as exc:
            value = None
            error = [type(exc).__name__, str(exc)]
        return [value, error, [[type(w.message).__name__, str(w.message)] for w in seen]]


def words(value):
    if isinstance(value, (list, tuple)):
        return [word for row in value for word in words(row)]
    return [value]


class OracleSetSidModeTests(unittest.TestCase):
    def test_all_modes_bits_getters_positions_and_houses_at_unchanged_gate(self):
        operations = [(op, [v.decode() if isinstance(v, bytes) else v for v in args])
                      for op, args in OPERATIONS]
        owner, expected = sdk_reference(
            self, 'libephemeris', MODES, DRIVER, json.dumps(JDS), json.dumps(operations),
        )
        self.assertEqual(len(expected), len(MODES))
        failures = []
        total = count_words = matched = 0
        maximum = maximum_matched = 0.0
        for (mode, t0, offset), (reference_setter, references) in zip(MODES, expected):
            self.assertEqual(capture(owner.set_sid_mode, mode, t0, offset), reference_setter)
            self.assertEqual(len(references), len(JDS) * len(OPERATIONS))
            index = 0
            for jd in JDS:
                for operation, args in OPERATIONS:
                    actual, error, seen = capture(getattr(owner, operation), jd, *args)
                    reference, ref_error, ref_seen = references[index]
                    index += 1
                    total += 1
                    okay = error == ref_error and seen == ref_seen
                    case_maximum = 0.0
                    if error is None and ref_error is None:
                        a, b = words(actual), words(reference)
                        count_words += len(b)
                        okay &= len(a) == len(b)
                        for native, source in zip(a, b):
                            if type(native) is int or type(source) is int:
                                okay &= type(native) is type(source) and native == source
                            else:
                                delta = abs(native - source)
                                okay &= (math.isnan(native) and math.isnan(source)) or delta <= 1e-9
                                if math.isfinite(delta):
                                    case_maximum = max(case_maximum, delta)
                    maximum = max(maximum, case_maximum)
                    if okay:
                        matched += 1
                        maximum_matched = max(maximum_matched, case_maximum)
                    else:
                        failures.append((mode, jd, operation))
        print(f'setter oracle: {matched}/{total} cases, {count_words} words; '
              f'max_absolute={maximum:.6e}; max_matching_case={maximum_matched:.6e}; '
              f'failed_inputs={failures}')
        self.assertEqual(failures, [], 'complete strict setter compatibility remains open')


if __name__ == '__main__':
    unittest.main()
