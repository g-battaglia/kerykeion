"""Subject construction must use the same live anchors as public house reads."""

import unittest
from typing import get_args

from kerykeion import AstrologicalSubjectFactory
from kerykeion.ephemeris_backend import backend
from kerykeion.schemas.literals import SiderealMode


@unittest.skipUnless(backend.BACKEND_NAME == "libephemeris", "requires LibEphemeris")
class SiderealHouseTests(unittest.TestCase):
    def test_subject_cusps_angles_and_rates_match_public_reader(self):
        for mode in get_args(SiderealMode):
            if mode == "USER":  # Not a named mode: requires an explicit epoch and offset.
                continue
            with self.subTest(mode=mode):
                options = {"zodiac_type": "Sidereal", "sidereal_mode": mode}
                with backend.ephemeris_session(**options) as flags:
                    cusps, angles, rates, angle_rates = backend.houses_ex2_with_polar_fallback(
                        2448058.0208333335, 51.5074, 0.0, b"P", flags
                    )
                subject = AstrologicalSubjectFactory.from_birth_data(
                    name="Ada",
                    year=1990,
                    month=6,
                    day=15,
                    hour=12,
                    minute=30,
                    seconds=0,
                    lat=51.5074,
                    lng=0.0,
                    tz_str="Etc/UTC",
                    online=False,
                    houses_system_identifier="P",
                    **options,
                )
                houses = [getattr(subject, name.lower()) for name in subject.houses_names_list]
                self.assertEqual(len(houses), 12)
                self.assertEqual([house.abs_pos for house in houses], list(cusps))
                self.assertEqual([house.speed for house in houses], list(rates))
                self.assertEqual(subject.ascendant.abs_pos, angles[0])
                self.assertEqual(subject.ascendant.speed, angle_rates[0])
