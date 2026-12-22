"""Original raw lun_eclipse_how cases against each admitted SDK."""
import unittest

import raw_eclipse_sdk_support as eclipse_sdk


SEED=2460310.5
SITE=(12.5,41.9,0.0)
SITES=[(12.5,41.9),(-96.797,32.7767)]
EPOCHS=[2451545.0,SEED,2460394.5]
CASES=[(jd,(lon,lat,height),2) for jd in EPOCHS for lon,lat in SITES for height in (0.0,1250.0)]
CASES += [(SEED,SITE,flags) for flags in (0,1,4,258,32770,33026,65538,66)]
CASES += [(SEED,site,2) for site in ([],[12.0,41.0],None,['east',41.9,0.0],
                                   [12.5,'north',0.0],[12.5,41.9,'height'])]
CASES += [(SEED,SITE,None),(SEED,SITE,3.5),('invalid-date',SITE,2),(None,SITE,2)]

@unittest.skipUnless(eclipse_sdk.LIB_AVAILABLE, 'requires the admitted LibEphemeris SDK')
class OracleLunarHowTests(unittest.TestCase):
    def test_complete_contacts_circumstances_and_errors(self):
        eclipse_sdk.compare_lib_instant(self, 'lun_eclipse_how', CASES)



@unittest.skipUnless(eclipse_sdk.AVAILABLE, 'requires the admitted Swiss source')
class OracleSwissLunarHowTests(unittest.TestCase):
    def test_native_contacts_circumstances_and_horizon_slots(self):
        cases=[(jd,(lon,lat,height),4) for jd in EPOCHS
               for lon,lat in SITES for height in (0.0,1250.0)]
        cases += [(jd,SITE,4) for jd in (None,'invalid-date')]
        eclipse_sdk.compare_swiss(self, 'lun_eclipse_how', cases)


if __name__ == '__main__':
    unittest.main()
