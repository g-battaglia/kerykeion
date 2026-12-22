"""Finite raw UT event parity; reference arrays live only in subprocess memory."""

import math
import os
import struct
from pathlib import Path
import unittest

from configuration_setter_sdk_support import leb_reference, sdk
from kerykeion import _native


CASES = [(jd, body, rsmi, site, 0, 0, 2, False)
         for jd in (2451545.0, 2460111.0208333335)
         for body in (0, 1, 4, "Sirius") for rsmi in (1, 2, 4, 8)
         for site in ((12.5, 41.9, 0), (-70, -33, 1200))]
CASES += [(2460111.0208333335, body, rsmi, (12.5, 41.9, 5000), 800, -5, 2, False)
          for body in (0, 1, "Sirius")
          for rsmi in (1 | 256, 2 | 512, 1 | 8192, 2 | 16384, 1 | 896,
                       2 | 1024, 1 | 2048, 2 | 4096)]
CASES += [(2451545.0, 0, rsmi, (12.5, 41.9, 0), 0, 0, 2, False)
          for rsmi in (0, 512, 3, 12, 15, 1 | 4, 2 | 8, 1 | 1024 | 4096)]
CASES += [(2451545.0, body, rsmi, (12.5, 41.9, 0), 0, 0, 2, False)
          for body in (10, 11, 12, 13) for rsmi in (1, 2, 4, 8)]
CASES += [(2451545.0, body, rsmi, (12.5, 41.9, 0), 0, 0, 2, True)
          for body in (17, 10001) for rsmi in (1, 2, 4, 8)]
CASES += [(2451545.0, 0, rsmi, (12.5, 89, 0), 0, 0, 2, False)
          for rsmi in (1, 2, 4, 8)]
CASES += [(2451545.0, body, 1, (12.5, 41.9, 0), 0, 0, 2, False)
          for body in ("missing_star_unsupported", 14, -1)]
CASES += [(2451545.0, 1, 1, (12.5, 41.9, 1200), 0, 0, flags, False)
          for flags in (0, 2 | 256, 2 | 32768, 2 | 65536, 2 | 2048)]

BASE = """
ephe.set_calc_mode('leb')
ephe.set_network_policy('sealed')
ephe.set_precision_tier('base')
selected = False
select_images(selected)
"""
DRIVER = BASE + """
results = []
for jd, body, rsmi, site, pressure, temp, flags, grouped in json.loads(sys.argv[2]):
    if selected != grouped:
        select_images(grouped)
        selected = grouped
    try:
        results.append({'value': ephe.rise_trans(jd, body, rsmi, site, pressure, temp, flags)})
    except Exception as error:
        results.append({'error': type(error).__name__})
print(json.dumps(results))
"""
CHANNEL_DRIVER = BASE + """
rows = []
for grouped, operation, body, mode, flags in json.loads(sys.argv[2]):
    if grouped != selected:
        select_images(grouped)
        selected = grouped
    try:
        result = getattr(ephe, operation)(2451545.0, body, mode, (12.5, 41.9, 0.0), 0.0, 0.0, flags)
    except Exception as error:
        rows.append({'error': [type(error).__name__, str(error)]})
    else:
        rows.append({'result': result})
print(json.dumps(rows))
"""


class OracleRiseTransTests(unittest.TestCase):
    def test_minor_event_channels_match_pinned_sdk_for_single_image_and_directory(self):
        operations = (("rise_trans", (1, 2, 4, 8), 2),
                      ("gauquelin_sector", range(2, 6), 32770))
        cases = [(grouped, operation, body, mode, flags)
                 for grouped in (False, True) for operation, modes, flags in operations
                 for body in (17, 10001) for mode in modes]
        owner, expected = leb_reference(self, cases, CHANNEL_DRIVER)
        data = Path(os.environ.get('KERYKEION_LEB_FILE', str(sdk.DATA)))
        selected = False
        single_identity = owner.data_identity()
        for body in (17, 10001):
            self.assertIsNone(owner.get_body_coverage(body, 2451545.0))
        for (grouped, operation, body, mode, flags), result in zip(cases, expected, strict=True):
            if grouped != selected:
                self.assertEqual(owner.data_identity(), single_identity)
                owner.select_leb_directory(data.parent, "base")
                self.assertIsNotNone(owner.get_body_coverage(17, 2451545.0))
                selected = grouped
            with self.subTest(grouped=grouped, operation=operation, body=body, mode=mode):
                args = (2451545.0, body, mode, (12.5, 41.9, 0.0), 0.0, 0.0, flags)
                operation_call = getattr(owner, operation)
                if not grouped or body == 10001:
                    self.assertEqual(result.get('error'), ['UnknownBodyError', f'body {body} not in LEB file'])
                    with self.assertRaises(_native.NativeCalculationError) as caught:
                        operation_call(*args)
                    self.assertIn(f"LebBodyNotFound {{ body_id: {body} }}", str(caught.exception))
                elif operation == "rise_trans":
                    status, words = operation_call(*args)
                    expected_status, expected_words = result['result']
                    self.assertEqual(status, expected_status)
                    self.assertTrue(struct.pack('!10d', *words) == struct.pack('!10d', *expected_words),
                                    "complete native rise/transit words differ")
                else:
                    self.assertTrue(struct.pack('!d', operation_call(*args)) == struct.pack('!d', result['result']),
                                    "native sector word differs")

    def test_actual_status_and_all_time_words_at_strict_source_budget(self):
        owner, expected = leb_reference(self, CASES, DRIVER)
        data = Path(os.environ.get('KERYKEION_LEB_FILE', str(sdk.DATA)))
        selected = False
        maximum = 0.0
        misses = []
        errors = []
        numeric = 0
        absent = 0
        failures = 0
        for index, (case, source) in enumerate(zip(CASES, expected, strict=True)):
            jd, body, rsmi, site, pressure, temp, flags, grouped = case
            if selected is not grouped:
                if grouped:
                    owner.select_leb_directory(data.parent, "base")
                else:
                    owner.select_leb(str(data))
                selected = grouped
            try:
                actual = owner.rise_trans(jd, body, rsmi, site, pressure, temp, flags)
            except _native.NativeCalculationError:
                if "error" in source:
                    failures += 1
                else:
                    errors.append(index)
                continue
            if "error" in source:
                errors.append(index)
                continue
            numeric += 1
            self.assertIs(type(actual), tuple)
            self.assertIs(type(actual[0]), int)
            self.assertIs(type(actual[1]), tuple)
            self.assertEqual(len(actual[1]), 10)
            self.assertEqual(len(source["value"][1]), 10)
            if actual[0] != source["value"][0]:
                errors.append(index)
            absent += int(actual[0] == -2)
            for word, reference in zip(actual[1], source["value"][1], strict=True):
                self.assertIs(type(word), float)
                delta = abs(word - reference)
                self.assertTrue(math.isfinite(delta))
                maximum = max(maximum, delta)
                if delta > 1e-9 or struct.pack('>d', word) != struct.pack('>d', reference):
                    misses.append(index)
        print(f"rise_trans LEB source: cases={len(CASES)} numeric={numeric} "
              f"absent={absent} error_matches={failures} shape_misses={len(errors)} "
              f"word_misses={len(misses)} maximum_jd_delta={maximum:.6e}")
        self.assertEqual(errors, [], "source/native status or failure shape differs at input indices")
        self.assertEqual(misses, [], "binary64 or original 1e-9-day gate failed at input indices")


if __name__ == "__main__":
    unittest.main()
