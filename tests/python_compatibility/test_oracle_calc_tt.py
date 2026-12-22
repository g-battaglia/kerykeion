"""Complete original TT position words, flags and errors."""

import unittest

from tt_position_sdk_support import compare

CASES = [(2451545.0, 0, 258 | 32768, (0,0.0,0.0), None)]
CASES += [(jd, body, flags, (0,0.0,0.0), None)
          for jd in (2451545.0,2460310.75) for body in (0,1) for flags in (0,2,258)]
CASES += [(2451545.0,-1,flags,(0,0.0,0.0),None) for flags in (0,2,258,64)]
CASES += [(jd,body,258|flags,(0,0.0,0.0),None)
          for jd in (2451545.0,2460310.75) for body in (0,1)
          for flags in (8,16,2048,4096,8192)]
CASES += [(2451545.0,body,258|65536,mode,None)
          for body in (0,1) for mode in ((0,0.0,0.0),(1,0.0,0.0),(255,2451545.0,24.0),(0|256,2451545.0,0.0))]
CASES += [(None,0,258,(0,0.0,0.0),None),
          (2451545.0,None,258,(0,0.0,0.0),None),
          (2451545.0,0,None,(0,0.0,0.0),None),
          (2451545.0,999999,258,(0,0.0,0.0),None)]
CASES += [(2451545.0,body,258|32768,(0,0.0,0.0),site)
          for body in (0,1) for site in ((12.5,41.9,0.0),(-74.0,40.7,1000.0))]

class OracleCalcTtTests(unittest.TestCase):
    def test_complete_tt_words_and_errors(self):
        compare(self, "libephemeris", "calc", [(row[:3], {}, row[3], row[4]) for row in CASES])


class OracleSwissCalcTtTests(unittest.TestCase):
    def test_complete_tt_words_and_errors(self):
        compare(self, "swisseph", "calc", [(row[:3], {}, row[3], row[4]) for row in CASES])


if __name__ == "__main__":
    unittest.main()
