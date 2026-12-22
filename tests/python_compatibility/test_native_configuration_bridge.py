"""Public configuration rules with typed strings and documented input fields."""
import unittest
from types import SimpleNamespace
from unittest.mock import patch
from kerykeion import _native
from kerykeion.settings import config_constants as constants


class NativeConfigurationBridgeTests(unittest.TestCase):
    def test_all_three_public_helpers_require_native_routes(self):
        for route,helper,args in [('settings_has_visible_text',constants.has_visible_text,('Name',)),('settings_return_label_keys',constants.return_label_keys,(object(),)),('settings_subject_diurnality',constants.subject_states_a_diurnality,(object(),))]:
            with self.subTest(route=route),patch.object(_native,route,side_effect=RuntimeError('native path')):
                with self.assertRaisesRegex(RuntimeError,'native path'):helper(*args)

    def test_visible_text_unicode_categories_are_not_glyph_width(self):
        for text in ['', ' \t\n','\x1c\x1d\x1e\x1f','\u200b\u200d\u2060\ufeff','\u0301','\u20dd','\u00ad','\x00\x7f']:
            with self.subTest(text=ascii(text)):self.assertFalse(constants.has_visible_text(text))
        for text in ['\ue000','\u0378','\ud800','\u0903','\u115f','é星','\u0301Visible']:
            with self.subTest(text=ascii(text)):self.assertTrue(constants.has_visible_text(text))

    def test_return_labels_keep_neutral_unknown_and_missing_cases(self):
        for kind,expected in [('Solar',('solar_return','Solar Return')),('Lunar',('lunar_return','Lunar Return')),('Heliocentric',('heliocentric_return','Heliocentric Return')),('Lunar_Node_Crossing',('node_return','Node Return')),('unknown',('Return','Return')),(None,('Return','Return'))]:
            self.assertEqual(constants.return_label_keys(SimpleNamespace(return_type=kind)),expected)
        self.assertEqual(constants.return_label_keys(object()),('Return','Return'))

    def test_diurnality_uses_present_value_and_public_perspective_configuration(self):
        for perspective in ['Apparent Geocentric','True Geocentric','Topocentric','Heliocentric','unknown']:
            for value in [None,False,True]:
                subject=SimpleNamespace(perspective_type=perspective,is_diurnal=value)
                self.assertEqual(constants.subject_states_a_diurnality(subject),perspective in constants.EARTH_CENTRED_PERSPECTIVES and value is not None)
        with patch.object(constants,'EARTH_CENTRED_PERSPECTIVES',frozenset({'Custom'})):
            self.assertTrue(constants.subject_states_a_diurnality(SimpleNamespace(perspective_type='Custom',is_diurnal=False)))
            self.assertFalse(constants.subject_states_a_diurnality(SimpleNamespace(perspective_type='Topocentric',is_diurnal=True)))


if __name__=='__main__':unittest.main()
