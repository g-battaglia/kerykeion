"""Original raw sol_eclipse_when_glob cases against each admitted SDK."""
import unittest

import raw_eclipse_sdk_support as eclipse_sdk


SEED = 2460310.5
CASES = [(jd,2,mask,direction) for jd in (2451545.0,SEED)
         for direction in (False,True) for mask in (0,4,8,16,32,7,11,18)]
CASES += [(SEED,flags,0,False) for flags in (0,1,4,258,32770,33026)]
CASES += [(SEED,2,0,direction) for direction in
          ('forward',' BACKWARDS ','true','false','1','0','',2,-2,32768)]
CASES += [(SEED,2,mask,False) for mask in (17,34,17|1024,34|1024,None,3.5)]
CASES += [(SEED,None,0,False),(SEED,2,0,'sideways'),(SEED,2,0,3.5),
          (SEED,2,0,None),('invalid-date',2,0,False),(None,2,0,False)]


@unittest.skipUnless(eclipse_sdk.LIB_AVAILABLE, 'requires the admitted LibEphemeris SDK')
class OracleSolarGlobalTests(unittest.TestCase):
    def test_full_status_times_filter_direction_and_complete_errors(self):
        eclipse_sdk.compare_lib_search(
            self, 'sol_eclipse_when_glob', CASES,
            filter_errors=(48, 49, 50, 51),
        )


@unittest.skipUnless(eclipse_sdk.AVAILABLE, 'requires the admitted Swiss source')
class OracleSwissSolarGlobalTests(unittest.TestCase):
    def test_full_native_phase_times_and_filters(self):
        cases=[(jd,4,mask,direction) for jd in (2451545.0,SEED)
               for direction in (False,True) for mask in (0,4,8,16,32)]
        eclipse_sdk.compare_swiss(self, 'sol_eclipse_when_glob', cases)


if __name__ == '__main__':
    unittest.main()
