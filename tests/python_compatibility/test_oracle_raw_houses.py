"""Original finite house arrays against the selected pinned SDK."""

import unittest

from house_sdk_support import observe, reference
from utc_sdk_support import backend

JD = 2460111.0208333335
SYSTEMS = "ABCD FHIiKLMNOPQRSTUV WXY".replace(" ", "")
CASES = [(system, 0) for system in SYSTEMS + "G"] + [
    ("P", 65536), ("i", 65536), ("W", 65536), ("G", 65536),
    ("P", 4096), ("G", 4096), ("P", 65536 | 4096), ("P", 258),
    ("P", 8192), ("G", 8192), ("g", 8192), ("P", 65536 | 8192),
    ("E", 0), ("e", 0), ("a", 0), ("p", 0), ("g", 0),
    ("g", 65536), ("Z", 0), ("ß", 0), (999, 0), (-1, 0), (2**80, 0),
]


class OracleRawHousesTests(unittest.TestCase):
    def test_complete_arrays_match_source_for_finite_house_cases(self):
        calls = [([JD, 41.9, 12.5, system, flags], {}) for system, flags in CASES]
        owner, records = reference(self, "libephemeris", "houses_ex2", calls, lahiri=True)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            for (args, kwargs), expected in zip(calls, records, strict=True):
                with self.subTest(args=args):
                    self.assertEqual(observe(owner, "houses_ex2", args, kwargs), expected)
                    if "value" in expected:
                        pair = observe(owner, "houses_ex", args, kwargs)
                        self.assertEqual(pair, {"value": ["tuple", expected["value"][1][:2]],
                                                "warnings": expected["warnings"]})
        print(f"libephemeris houses_ex2 exact cases={len(calls)}")


if __name__ == "__main__":
    unittest.main()
