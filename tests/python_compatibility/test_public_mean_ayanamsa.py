"""Public mean UT ayanamsa and handle lifecycle."""

import inspect
import unittest

from compatibility_paths import real_backend
from configuration_setter_sdk_support import CONFIGURE, reference, sdk
from failures import expect_public_failure
from kerykeion import _native

backend = sdk.backend

MEAN_DRIVER = sdk.DRIVER + CONFIGURE + """
day = float(sys.argv[6])
rows = []
for mode in json.loads(sys.argv[2]):
    ephe.set_sid_mode(*mode)
    rows.append([ephe.get_ayanamsa_ut(day).hex(),
                 ephe.get_ayanamsa_ex_ut(day, 64)[1].hex(),
                 ephe.get_ayanamsa_ex_ut(day, 0)[1].hex()])
print(json.dumps(rows))
"""

JD = 2460111.0208333335


class PublicMeanAyanamsaTests(unittest.TestCase):
    def test_source_signature_mean_float_and_active_user_mode(self):
        modes = [(0,), (1,), (255, 2451545.0, 24.0)]
        owner, expected = reference(self, real_backend(), modes, MEAN_DRIVER, str(JD))
        self.assertEqual(list(inspect.signature(owner.get_ayanamsa_ut).parameters), ["tjdut"])
        options = ({}, {"zodiac_type": "Sidereal", "sidereal_mode": "LAHIRI"}, {
            "zodiac_type": "Sidereal", "sidereal_mode": "USER",
            "custom_ayanamsa_t0": 2451545.0, "custom_ayanamsa_ayan_t0": 24.0,
        })
        for config, words in zip(options, expected, strict=True):
            with self.subTest(config=config), backend.ephemeris_session(**config):
                result = owner.get_ayanamsa_ut(JD)
                self.assertIs(type(result), float)
                self.assertEqual([result.hex(), owner.get_ayanamsa_ex_ut(JD, 64)[1].hex(),
                                  owner.get_ayanamsa_ex_ut(JD, 0)[1].hex()], words)
                self.assertNotEqual(result, owner.get_ayanamsa_ex_ut(JD, 0)[1])

    def test_invalid_day_and_closed_owner(self):
        owner, expected = reference(self, real_backend(), [(0,)], MEAN_DRIVER, str(JD))
        with expect_public_failure(self, TypeError):
            owner.get_ayanamsa_ut(None)
        with expect_public_failure(self, _native.NativeCalculationError):
            owner.get_ayanamsa_ut(float("nan"))
        owner.close()
        with expect_public_failure(self, backend.EpheSessionClosedError):
            owner.get_ayanamsa_ut(JD)
        owner.reopen()
        self.assertEqual(owner.get_ayanamsa_ut(JD).hex(), expected[0][0])


if __name__ == "__main__":
    unittest.main()
