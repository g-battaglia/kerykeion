"""Finite geometric/event Gauquelin source parity with in-memory references."""

import math
import unittest

from configuration_setter_sdk_support import CONFIGURE, reference, sdk
from kerykeion import _native


CASES = [(jd, body, method, site, 0, 0, 32770, "FAGAN_BRADLEY")
         for jd in (2451545.0, 2460111.0208333335)
         for body in (0, 1, 4, "Sirius") for method in range(6)
         for site in ((12.5, 41.9, 0), (-70, -33, 1200))]
CASES += [(2460111.0208333335, body, method, (12.5, 41.9, 5000), 800, -5, 2, "FAGAN_BRADLEY")
          for body in (0, "Sirius") for method in range(6)]
CASES += [(2451545.0, body, method, (12.5, 41.9, 1200), 0, 0, flags, mode)
          for body in (1, "Sirius") for method in (0, 1)
          for flags, mode in ((2, "FAGAN_BRADLEY"), (32770 | 65536, "LAHIRI"),
                              (32770 | 65536, "USER"))]
CASES += [(2451545.0, 0, method, (12.5, 89, 0), 0, 0, 32770, "FAGAN_BRADLEY")
          for method in range(2, 6)]
CASES += [(2451545.0, "missing_star_unsupported", method, (12.5, 41.9, 0), 0, 0, 32770, "FAGAN_BRADLEY")
          for method in (0, 2)]
DRIVER = sdk.DRIVER + CONFIGURE + """
results=[]
for jd,body,method,site,pressure,temp,flags,mode in json.loads(sys.argv[2]):
    if mode=='USER': ephe.set_sid_mode(255,2451545.0,24.0)
    else: ephe.set_sid_mode({'FAGAN_BRADLEY':0,'LAHIRI':1}[mode])
    try: results.append({'value':ephe.gauquelin_sector(jd,body,method,site,pressure,temp,flags)})
    except Exception as error: results.append({'error':type(error).__name__})
print(json.dumps(results))
"""


class OracleGauquelinTests(unittest.TestCase):
    def test_geometric_and_real_event_methods_at_unchanged_sector_budget(self):
        owner, expected = reference(self, 'libephemeris', CASES, DRIVER)
        maximum = 0.0
        misses = []
        errors = []
        numeric = 0
        absent = 0
        for index, (case, source) in enumerate(zip(CASES, expected, strict=True)):
            jd, body, method, site, pressure, temp, flags, mode = case
            params = {"zodiac_type": "Sidereal", "sidereal_mode": mode}
            if mode == "USER":
                params.update(custom_ayanamsa_t0=2451545.0, custom_ayanamsa_ayan_t0=24.0)
            try:
                with sdk.backend.ephemeris_session(**params):
                    actual = owner.gauquelin_sector(jd, body, method, site, pressure, temp, flags)
            except _native.NativeCalculationError:
                if "error" in source:
                    absent += 1
                else:
                    errors.append(index)
                continue
            if "error" in source:
                errors.append(index)
                continue
            numeric += 1
            self.assertIs(type(actual), float)
            delta = abs(actual - source["value"])
            self.assertTrue(math.isfinite(delta))
            maximum = max(maximum, delta)
            if delta > 1e-9:
                misses.append(index)
        print(f"Gauquelin LEB source: cases={len(CASES)} numeric={numeric} "
              f"error_matches={absent} error_misses={len(errors)} "
              f"numeric_misses={len(misses)} maximum_sector_delta={maximum:.6e}")
        self.assertEqual(errors, [], "source/native numeric versus failure shape differs at input indices")
        self.assertEqual(misses, [], "unchanged 1e-9 sector gate failed at input indices")


if __name__ == "__main__":
    unittest.main()
