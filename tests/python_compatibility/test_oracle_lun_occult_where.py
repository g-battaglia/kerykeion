"""Original where occultation inputs against the pinned SDKs."""

import unittest

from occult_oracle_support import OccultInvocationOracle

DATE=2460409.26
CASES=[(jd,body,2,False) for jd in (2451545.,2460310.5,DATE,2461038.7)
       for body in (0,3,'Spica',1000001,'Sirius')]
CASES += [(DATE,body,2,False) for body in (-77,-1,2,4,5,6,7,8,9,'missing_star_unsupported','',
                                         '10000',99999,3.0,3.5,1000001.0,10000.5,1,True,[])]
CASES += [(DATE,3,flags,False) for flags in (0,1,4,258,100002,None)]
CASES += [('invalid-date',3,2,False)]
CASES += [(DATE,body,2,True) for body in (17,10001)]
CASES += [(text,3,2,False) for text in ('2451545','','💫')]
CASES += [('invalid-date',[],2,False)]


class OracleOccultationWhereTests(OccultInvocationOracle, unittest.TestCase):
    operation = 'lun_occult_where'
    label = 'where occultation'

    def test_full_geography_circumstances_status_and_complete_errors(self):
        for grouped in (False, True):
            cases = [(list(case[:-1]), {}) for case in CASES if case[-1] == grouped]
            with self.subTest(grouped=grouped):
                self.compare_cases('libephemeris', cases, grouped=grouped)


if __name__ == "__main__":
    unittest.main()
