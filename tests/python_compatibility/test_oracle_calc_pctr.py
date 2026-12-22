"""Original planet-centered TT frames, flags and modes against the Lib SDK."""

import unittest

from tt_position_sdk_support import compare

FLAGS = (2, 258, 258 | 2048, 258 | 4096, 258 | 8192,
         258 | 8, 258 | 16384, 258 | 32768, 258 | 16,
         258 | 64, 258 | 512, 258 | 1024)
CASES = [(jd, planet, center, flags, "FAGAN_BRADLEY")
         for jd in (2451545.0, 2460111.0208333335)
         for planet, center in ((4, 5), (3, 4), (4, 4)) for flags in FLAGS]
CASES += [(jd, 4, 5, flags, mode)
          for jd in (2451545.0, 2460111.0208333335)
          for flags in (258 | 65536, 258 | 65536 | 2048)
          for mode in ("FAGAN_BRADLEY", "LAHIRI", "USER")]

MODES = {"FAGAN_BRADLEY": (0, 0.0, 0.0), "LAHIRI": (1, 0.0, 0.0),
         "USER": (255, 2451545.0, 24.0)}


class OracleCalcPctrTests(unittest.TestCase):
    def test_tt_frames_masks_modes_and_actual_flags_at_unchanged_budget(self):
        compare(self, "libephemeris", "calc_pctr",
                [(row[:4], {}, MODES[row[4]], None) for row in CASES])


if __name__ == "__main__":
    unittest.main()
