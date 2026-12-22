"""Original local occultation inputs against the pinned SDKs."""

import unittest

from occult_oracle_support import OccultInvocationOracle

SEED = 2460310.5
SITE = (12.5, 41.9, 0)
CASES = [(jd, body, SITE, 2, backwards, False)
         for jd in (2451545.0, SEED) for body in (0, 3, "Spica")
         for backwards in (False, True, 32768, 32769)]
CASES += [(SEED, body, site, 2, direction, False)
          for body in (0, 3) for site in ((12.5, 41.9, 1250), (-74, 40.7, 0))
          for direction in (False, 32768)]
CASES += [(SEED, body, SITE, 2, 32768, False)
          for body in (-1, -77, 2, 4, 5, 6, 7, 8, 9, "Regulus", "Sirius",
                       "missing_star_unsupported", "", "10000", 1000001, 1000001.0,
                       99999, 3.0, 3.5, 10000.5, 1, True, [])]
CASES += [(SEED, 3, SITE, flags, 32768, False) for flags in (0, 1, 4, 258, 100002, None)]
CASES += [(SEED, 3, SITE, 2, backwards, False)
          for backwards in ("forward", " BACKWARDS ", "true", "false", "1", "0", "",
                            "sideways", 2, 3, -32768, 3.5, None)]
CASES += [(SEED, 3, site, 2, 32768, False)
          for site in ((1, 2), None, (None, 41.9, 0), (12.5, None, 0),
                       (12.5, 41.9, None), (0, 100, 0), (200, 0, 0),
                       ("12.5", "41.9", "1250", 99))]
CASES += [("invalid-date", 3, SITE, 2, 32768, False)]
CASES += [(SEED, body, SITE, 2, 32768, True) for body in (17, 10001)]


class OracleLocalOccultationTests(OccultInvocationOracle, unittest.TestCase):
    operation = 'lun_occult_when_loc'
    label = 'local occultation'

    def test_all_times_attributes_status_and_complete_errors(self):
        for grouped in (False, True):
            cases = [(list(case[:-1]), {}) for case in CASES if case[-1] == grouped]
            with self.subTest(grouped=grouped):
                self.compare_cases('libephemeris', cases, grouped=grouped)


class OracleSwissLocalOccultationTests(OccultInvocationOracle, unittest.TestCase):
    operation = 'lun_occult_when_loc'
    label = 'local occultation'

    def test_full_native_times_attributes_site_direction_and_one_try(self):
        cases = [(jd, body, site, 4, direction)
                 for jd in (2451545.0, SEED) for body in (0, 3)
                 for site in (SITE, (12.5, 41.9, 1250))
                 for direction in (False, True, 32768, 32769)]
        self.compare_cases("swisseph", [(list(case), {}) for case in cases])


if __name__ == "__main__":
    unittest.main()
