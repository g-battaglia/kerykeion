"""Compare four prenatal syzygies and full Almuten models using matched Base LEB data.

The pinned application and installed wheel cover Full/day, Full/night, New
and Lahiri sidereal cases. Only comparison outcomes leave the test process.
"""

import unittest

from configuration_setter_sdk_support import CONFIGURE, reference, sdk
from kerykeion import AstrologicalSubjectFactory, DominantsFactory
from kerykeion.dominants.utils import prenatal_syzygy

PIN_UTILS_SHA256 = "3a0125d743836ddba0827bcac555ccaf9c3552fba76d5c16305871e36508c7cb"
BASE = dict(name="Syzygy contract", year=1990, month=6, day=15,
            hour=14, minute=30, lng=12.5, lat=41.9,
            tz_str="Europe/Rome", online=False)
CASES = (
    ("full_day", dict(BASE), "Full"),
    ("full_night", dict(BASE, hour=23), "Full"),
    ("new", dict(BASE, day=25), "New"),
    ("sidereal", dict(BASE, zodiac_type="Sidereal", sidereal_mode="LAHIRI"), "Full"),
)

ORACLE_DRIVER = sdk.DRIVER + CONFIGURE + """
source = Path(sys.argv[1]).resolve()
assert hashlib.sha256((source / 'kerykeion/dominants/utils.py').read_bytes()).hexdigest() == sys.argv[6]
sys.path.insert(0, str(source))
from kerykeion import AstrologicalSubjectFactory, DominantsFactory
from kerykeion.dominants.utils import prenatal_syzygy
from kerykeion.ephemeris_backend.backend import BACKEND_NAME
assert BACKEND_NAME == 'libephemeris'
subject = AstrologicalSubjectFactory.from_birth_data(**json.loads(sys.argv[2]))
syzygy = prenatal_syzygy(subject)
assert syzygy is not None
model = DominantsFactory.from_subject(subject, strategy='almuten_figuris')
print(json.dumps({'kind': syzygy.kind, 'julian_day': syzygy.julian_day,
                  'degree': syzygy.degree, 'is_diurnal': subject.is_diurnal,
                  'almuten': model.model_dump(mode='json')}))
"""


class OracleSyzygyTests(unittest.TestCase):
    def test_four_source_cases_match_native_syzygy_and_almuten(self):
        for name, birth, expected_kind in CASES:
            with self.subTest(case=name):
                _, oracle = reference(self, 'libephemeris', birth, ORACLE_DRIVER, PIN_UTILS_SHA256)
                subject = AstrologicalSubjectFactory.from_birth_data(**birth)
                syzygy = prenatal_syzygy(subject)
                self.assertIsNotNone(syzygy, f"{name}: native syzygy absent")
                self.assertEqual(syzygy.kind, expected_kind)
                self.assertEqual(syzygy.kind, oracle["kind"])
                self.assertTrue(syzygy.julian_day == oracle["julian_day"],
                                f"{name}: UT search instant differs")
                self.assertTrue(abs(syzygy.degree - oracle["degree"]) <= 1e-9,
                                f"{name}: longitude misses the unchanged 1e-9 degree gate")
                self.assertEqual(subject.is_diurnal, oracle["is_diurnal"])
                self.assertEqual(subject.is_diurnal, name != "full_night")
                model = DominantsFactory.from_subject(subject, strategy="almuten_figuris")
                self.assertTrue(model.model_dump(mode="json") == oracle["almuten"],
                                f"{name}: full Almuten model differs")


if __name__ == "__main__":
    unittest.main()
