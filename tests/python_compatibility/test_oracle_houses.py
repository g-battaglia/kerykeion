"""Original finite house arrays against the selected pinned SDK."""

import unittest

from house_sdk_support import observe, reference
from utc_sdk_support import backend

CASES = [(jd, system, flags) for jd in (2451545.0, 2460111.0208333335)
         for system in ("P", "I", "i", "G", "g")
         for flags in (0, 2, 65536, 65536 | 4096 | 256 | 2)]


class OracleHousesTests(unittest.TestCase):
    def test_raw_tropical_arrays_and_inert_flags_at_unchanged_degree_budget(self):
        calls = [([jd, 41.9, 12.5, system, flags], {}) for jd, system, flags in CASES]
        owner, records = reference(self, "libephemeris", "houses", calls, lahiri=True)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            for (args, kwargs), expected in zip(calls, records, strict=True):
                with self.subTest(args=args):
                    self.assertEqual(observe(owner, "houses", args, kwargs), expected)
        print(f"libephemeris houses exact cases={len(calls)}")


if __name__ == "__main__":
    unittest.main()
