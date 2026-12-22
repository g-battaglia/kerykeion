"""Original finite house arrays against the selected pinned SDK."""

import unittest

from house_sdk_support import observe, reference
from utc_sdk_support import backend

JD = 2460111.0208333335
CASES = [(system,flags) for system in ('P','G','g','i')
         for flags in (8192,65536|8192)]


class OracleSwissHouseRadiansTests(unittest.TestCase):
    def test_complete_arrays_match_source_for_finite_house_cases(self):
        calls = [([JD, 41.9, 12.5, ("bytes", system), flags], {}) for system, flags in CASES]
        owner, records = reference(self, "swisseph", "houses_ex2", calls, lahiri=True)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            for (args, kwargs), expected in zip(calls, records, strict=True):
                with self.subTest(args=args):
                    self.assertEqual(observe(owner, "houses_ex2", args, kwargs), expected)
                    if "value" in expected:
                        pair = observe(owner, "houses_ex", args, kwargs)
                        self.assertEqual(pair, {"value": ["tuple", expected["value"][1][:2]],
                                                "warnings": expected["warnings"]})
        print(f"swisseph houses_ex2 exact cases={len(calls)}")


if __name__ == "__main__":
    unittest.main()
