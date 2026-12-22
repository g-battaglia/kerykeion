"""Strict global-site matrix; reference arrays stay only in subprocess memory."""
import json
import math
import unittest
import warnings

from configuration_setter_sdk_support import CONFIGURE, reference as sdk_reference, sdk

SITES = [(12.5, 41.9, 100), (-74, 40.7, 10), (181, 0, 0), (200, 10, 0),
         (360, 0, 0), (-180, -90, -500), (180, 90, 0), (0, 0, 0),
         (0, 45, 100000), (0, 0, float('nan')), (0, 0, float('inf'))]
INVALID = [(361, 91, 0), (361, 0, 0), (-181, 0, 0), (0, float('nan'), 0),
           (float('nan'), 0, 0), (0, 0, None), (0, 0, '10'),
           ('1', 0, 0), (0, '1', 0), (0, 0, b'10')]
JDS = (2451545.0, 2460111.0208333335)
FLAGS = (32768 | 2, 32768 | 2 | 256, 32768 | 2 | 2048,
         32768 | 2 | 2048 | 256, 32768 | 2 | 65536,
         32768 | 2 | 65536 | 256, 98818)
# Retain the initial accidental NOGDEFL512 input as an explicit known refusal;
# it does not reopen the inherited exhausted input-bit compatibility card.
DRIVER = sdk.DRIVER + CONFIGURE + """
def capture(fn,*args):
 with warnings.catch_warnings(record=True) as seen:
  warnings.simplefilter('always')
  try: value=fn(*args);error=None
  except Exception as exc:value=None;error=[type(exc).__name__,str(exc),vars(exc)]
  return [value,error,[[type(w.message).__name__,str(w.message)] for w in seen]]
rows=[]
for site in json.loads(sys.argv[2]):
 ephe.reset_session()
 rows.append([capture(ephe.set_topo,*site),[capture(ephe.calc_ut,jd,body,flag)
    for jd in json.loads(sys.argv[7]) for body in (0,1) for flag in json.loads(sys.argv[8])]])
errors=[]
for site in json.loads(sys.argv[6]):
 if isinstance(site[2],dict):site[2]=bytes.fromhex(site[2]['bytes'])
 errors.append(capture(ephe.set_topo,*site))
ephe.reset_session()
print(json.dumps([rows,errors]))
"""


def capture(fn, *args):
    with warnings.catch_warnings(record=True) as seen:
        warnings.simplefilter('always')
        try:
            value, error = fn(*args), None
        except Exception as exc:
            value, error = None, [type(exc).__name__, str(exc), vars(exc)]
        return [value, error, [[type(w.message).__name__, str(w.message)] for w in seen]]


def canonical(value):
    if isinstance(value, float) and math.isnan(value):
        return 'NaN'
    if isinstance(value, (list, tuple)):
        return [canonical(v) for v in value]
    if isinstance(value, dict):
        return {k: canonical(v) for k, v in value.items()}
    return value


class OracleSetTopoTests(unittest.TestCase):
    def test_all_sites_frames_speeds_and_invalid_protocols_at_absolute_gate(self):
        invalid = [[lon, lat, {'bytes': alt.hex()} if isinstance(alt, bytes) else alt]
                   for lon, lat, alt in INVALID]
        owner, (rows, errors) = sdk_reference(
            self, 'libephemeris', SITES, DRIVER, json.dumps(invalid),
            json.dumps(JDS), json.dumps(FLAGS),
        )
        self.assertEqual(len(rows), len(SITES))
        self.assertEqual(len(errors), len(invalid))
        total = matched = words = 0
        maximum = maximum_matched = 0.0
        failed = []
        setter_matches = 0
        for index, (site, (setter, positions)) in enumerate(zip(SITES, rows)):
            sdk.backend.reset_ephemeris_session()
            actual_setter = capture(owner.set_topo, *site)
            if canonical(actual_setter) == canonical(setter):
                setter_matches += 1
            else:
                failed.append(('setter', index))
            self.assertEqual(len(positions), len(JDS) * 2 * len(FLAGS))
            at = 0
            for jd in JDS:
                for body in (0, 1):
                    for flag in FLAGS:
                        actual, error, seen = capture(owner.calc_ut, jd, body, flag)
                        reference, ref_error, ref_seen = positions[at]
                        at += 1
                        total += 1
                        okay = canonical(error) == canonical(ref_error) and seen == ref_seen
                        case_max = 0.0
                        if error is None and ref_error is None:
                            a, b = actual[0], reference[0]
                            words += len(b)
                            okay &= actual[1] == reference[1] and len(a) == len(b)
                            for native, source in zip(a, b):
                                delta = abs(native - source)
                                okay &= (math.isnan(native) and math.isnan(source)) or delta <= 1e-9
                                if math.isfinite(delta):
                                    case_max = max(case_max, delta)
                        maximum = max(maximum, case_max)
                        if okay:
                            matched += 1
                            maximum_matched = max(maximum_matched, case_max)
                        else:
                            failed.append(('position', index, jd, body, flag))
        error_matches = sum(canonical(capture(owner.set_topo, *site)) == canonical(ref)
                            for site, ref in zip(INVALID, errors))
        print(f'observer oracle: positions={matched}/{total}, words={words}, '
              f'setters={setter_matches}/{len(SITES)}, errors={error_matches}/{len(errors)}, '
              f'max_absolute={maximum:.6e}, max_matching={maximum_matched:.6e}, failed_inputs={failed}')
        self.assertEqual(error_matches, len(errors), 'source coordinate/type protocols remain open')
        self.assertEqual(failed, [], 'complete observer compatibility remains open')


if __name__ == '__main__':
    unittest.main()
