"""Original global occultation inputs against the pinned SDKs."""

import unittest

from occult_oracle_support import OccultInvocationOracle

SEED = 2460310.5
CASES = [(jd, body, 2, 0, backwards, False)
         for jd in (2451545.0, SEED) for body in (0, 3, "Spica")
         for backwards in (False, True, 32768, 32769)]
CASES += [(SEED, body, 2, 0, 32768, False)
          for body in (-1, -77, 2, 4, 5, 6, 7, 8, 9, "Regulus", "Sirius",
                       "missing_star_unsupported", "", "10000", 99999, 3.0, 3.5)]
CASES += [(SEED, 3, flags, mask, 32768, False)
          for flags, mask in ((0, 0), (1, 0), (4, 0), (258, 0), (100002, 0),
                              (2, 4), (2, 16), (2, 44), (2, 8), (2, 32), (2, 17))]
CASES += [(SEED, 3, 2, 0, backwards, False)
          for backwards in ("forward", " BACKWARDS ", "true", "false", "1", "0", "",
                            "sideways", 2, 3, -32768, 3.5, None)]
CASES += [(SEED, body, 2, mask, 32768, False)
          for body, mask in ((1, 0), (True, 17), ("Spica", 8), ("Spica", 32), (0, 17))]
CASES += [("invalid-date", 3, 2, 0, 32768, False),
          (SEED, 3, None, 0, 32768, False), (SEED, 3, 2, None, 32768, False)]
CASES += [(SEED, body, 2, 0, 32768, True) for body in (17, 10001)]
CASES += [(SEED, 10000.5, 2, 0, 32768, False)]


class OracleGlobalOccultationTests(OccultInvocationOracle, unittest.TestCase):
    operation = 'lun_occult_when_glob'
    label = 'global occultation'

    def test_status_full_times_and_complete_errors_at_unchanged_gate(self):
        for grouped in (False, True):
            cases = [(list(case[:-1]), {}) for case in CASES if case[-1] == grouped]
            with self.subTest(grouped=grouped):
                self.compare_cases('libephemeris', cases, grouped=grouped)


class OracleSwissGlobalOccultationTests(OccultInvocationOracle, unittest.TestCase):
    operation = 'lun_occult_when_glob'
    label = 'global occultation'

    def test_full_native_times_status_direction_and_one_try(self):
        cases = [(jd, body, 4, 0, direction) for jd in (2451545.0, SEED)
                 for body in (0, 3) for direction in (False, True, 32768, 32769)]
        self.compare_cases("swisseph", [(list(case), {}) for case in cases])


if __name__ == "__main__":
    unittest.main()
