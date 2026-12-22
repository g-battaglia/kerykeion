"""Original raw lun_eclipse_when_loc cases against each admitted SDK."""
import unittest

import raw_eclipse_sdk_support as eclipse_sdk


SEED=2460310.5
SITE=(12.5,41.9,0.0)
SITES=[(12.5,41.9),(-96.797,32.7767)]
CASES=[(jd,(lon,lat,height),2,direction) for jd in (2451545.0,SEED)
       for lon,lat in SITES for height in (0.0,1250.0) for direction in (False,True)]
CASES += [(SEED,site,2,False) for site in ((360.0,41.9,0.0),(-75.0,0.0,0.0),
                                         (12.5,89.0,0.0),(12.5,41.9,-100.0))]
CASES += [(SEED,SITE,flags,False) for flags in (0,1,4,258,32770,33026)]
CASES += [(SEED,SITE,2,direction) for direction in
          ('forward',' BACKWARDS ','true','false','1','0','',2,-2,32768)]
CASES += [(SEED,site,2,False) for site in ([],[12.0,41.0],None,['east',41.9,0.0],
                                         [12.5,'north',0.0],[12.5,41.9,'height'])]
CASES += [(SEED,SITE,None,False),(SEED,SITE,3.5,False),
          (SEED,SITE,2,'sideways'),(SEED,SITE,2,3.5),(SEED,SITE,2,None)]
CASES += [(jd,SITE,2,direction) for jd in ('invalid-date',None) for direction in (False,True)]


@unittest.skipUnless(eclipse_sdk.LIB_AVAILABLE, 'requires the admitted LibEphemeris SDK')
class OracleLocalLunarTests(unittest.TestCase):
    def test_complete_contacts_circumstances_and_errors(self):
        eclipse_sdk.compare_lib_search(
            self, 'lun_eclipse_when_loc', CASES,
        )


@unittest.skipUnless(eclipse_sdk.AVAILABLE, 'requires the admitted Swiss source')
class OracleSwissLocalLunarTests(unittest.TestCase):
    def test_native_contacts_circumstances_and_horizon_slots(self):
        cases=[(jd,(lon,lat,height),4,direction) for jd in (2451545.0,SEED)
               for lon,lat in SITES for height in (0.0,1250.0) for direction in (False,True)]
        eclipse_sdk.compare_swiss(self, 'lun_eclipse_when_loc', cases)


if __name__ == '__main__':
    unittest.main()
