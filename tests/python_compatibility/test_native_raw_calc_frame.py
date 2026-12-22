"""Explicit raw UT flags keep their frame inside a configured native session."""
import inspect
import unittest
from datetime import datetime

from kerykeion.ephemeris_backend import backend
from kerykeion.utilities import datetime_to_julian


class NativeRawCalcFrameEssentials(unittest.TestCase):
    """Real native flag observations and unchanged binder/callback operands."""

    def setUp(self):
        backend.ephe.select_analytical()
        self.day = datetime_to_julian(datetime(2026, 1, 1))
        self.flags = backend.ephe.FLG_SWIEPH | backend.ephe.FLG_SPEED
        self.sidereal = backend.ephe.FLG_SIDEREAL

    def tearDown(self):
        backend.ephe.select_analytical()

    def assert_frame(self, result, sidereal):
        self.assertEqual(bool(result[1] & self.sidereal), sidereal)
        self.assertEqual(result[1] & 7, 4, "explicit analytical source changed")

    def test_explicit_raw_masks_override_session_but_omission_and_keywords_keep_convenience(self):
        tropical = backend.ephe.calc_ut(self.day, 2, self.flags)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            positional = backend.ephe.calc_ut(self.day, 2, self.flags)
            keyword = backend.ephe.calc_ut(self.day, 2, flags=self.flags)
            self.assert_frame(positional, False)
            self.assert_frame(keyword, False)
            self.assertTrue(positional[0] == tropical[0], "raw frame inherited session rotation")
            self.assertTrue(keyword[0] == tropical[0], "keyword raw frame inherited session rotation")
            self.assert_frame(backend.ephe.calc_ut(self.day, 2), True)
            self.assert_frame(backend.ephe.calc_ut(self.day, 2, self.flags | self.sidereal), True)
            self.assert_frame(
                backend.ephe.calc_ut(self.day, 2, self.flags,
                                     zodiac_type="Sidereal", sidereal_mode="LAHIRI"), True
            )
            self.assert_frame(backend.ephe.calc_ut(self.day, 2, zodiac_type="Tropical"), False)


    def test_explicit_raw_center_masks_do_not_inherit_heliocentric_or_true_session(self):
        helio = backend.ephe.FLG_HELCTR
        true = backend.ephe.FLG_TRUEPOS
        centers = helio | true | backend.ephe.FLG_BARYCTR | backend.ephe.FLG_TOPOCTR
        apparent = backend.ephe.calc_ut(self.day, 2, self.flags)
        for perspective, selected in (("Heliocentric", helio), ("True Geocentric", true)):
            with self.subTest(perspective=perspective):
                with backend.ephemeris_session(perspective_type=perspective):
                    for raw in (backend.ephe.calc_ut(self.day, 2, self.flags),
                                backend.ephe.calc_ut(self.day, 2, flags=self.flags)):
                        self.assertEqual(raw[1] & centers, 0)
                        self.assertTrue(raw[0] == apparent[0], "raw center inherited session perspective")
                        self.assert_frame(raw, False)
                    self.assertTrue(backend.ephe.calc_ut(self.day, 2)[1] & selected)
                    self.assertTrue(backend.ephe.calc_ut(self.day, 2, self.flags | selected)[1] & selected)
                    self.assertTrue(backend.ephe.calc_ut(
                        self.day, 2, self.flags, perspective_type=perspective)[1] & selected)
                    opposite = true if selected == helio else helio
                    explicit = backend.ephe.calc_ut(self.day, 2, self.flags | opposite)
                    self.assertTrue(explicit[1] & opposite)
                    self.assertEqual(explicit[1] & selected, 0)
                    self.assertEqual(backend.ephe.calc_ut(
                        self.day, 2, perspective_type="Apparent Geocentric")[1] & centers, 0)

    def test_source_public_signature_and_defaults(self):
        parameters = inspect.signature(backend.ephe.calc_ut).parameters
        self.assertEqual(parameters["flags"].default, 258)
        self.assertEqual(parameters["flags"].kind, inspect.Parameter.POSITIONAL_OR_KEYWORD)
        self.assertIsNone(parameters["zodiac_type"].default)


if __name__ == "__main__":
    unittest.main()
