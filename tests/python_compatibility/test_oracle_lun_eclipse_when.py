"""Original raw lun_eclipse_when cases against each admitted SDK."""
import unittest

import raw_eclipse_sdk_support as eclipse_sdk


SEED = 2460310.5
CASES = [(jd,2,mask,direction) for jd in (2451545.0,SEED)
         for direction in (False,True) for mask in (0,4,16,64,20,68,80,84,3)]
CASES += [(SEED,flags,0,False) for flags in (0,1,4,258,32770,33026)]
CASES += [(SEED,2,0,direction) for direction in
          ('forward',' BACKWARDS ','true','false','1','0','',2,-2,32768)]
CASES += [(SEED,2,mask,False) for mask in (8,32,40,43,8|1024,12,40|64,17,34,None,3.5)]
CASES += [(SEED,None,0,False),(SEED,2,0,'sideways'),(SEED,2,0,3.5),
          (SEED,2,0,None),('invalid-date',2,0,False),('invalid-date',2,0,True),
          (None,2,0,False),(None,2,0,True)]


@unittest.skipUnless(eclipse_sdk.LIB_AVAILABLE, 'requires the admitted LibEphemeris SDK')
class OracleLunarGlobalTests(unittest.TestCase):
    def test_full_status_times_filter_direction_and_complete_errors(self):
        eclipse_sdk.compare_lib_search(
            self, 'lun_eclipse_when', CASES,
            filter_errors=(52, 53, 54, 55, 60),
        )


@unittest.skipUnless(eclipse_sdk.AVAILABLE, 'requires the admitted Swiss source')
class OracleSwissLunarGlobalTests(unittest.TestCase):
    def test_full_native_phase_times_and_filters(self):
        cases=[(jd,4,mask,direction) for jd in (2451545.0,SEED)
               for direction in (False,True) for mask in (0,4,16,64)]
        eclipse_sdk.compare_swiss(self, 'lun_eclipse_when', cases)


if __name__ == '__main__':
    unittest.main()
