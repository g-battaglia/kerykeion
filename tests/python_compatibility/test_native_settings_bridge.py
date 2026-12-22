"""Typed settings preserve ordered public data, independent copies and aliases."""
import unittest
import warnings
from unittest.mock import patch
from kerykeion import _native
from kerykeion.settings import chart_defaults, loader, translations


class NativeSettingsBridgeTests(unittest.TestCase):
    def test_public_routes_remain_native_delegates(self):
        for route,helper,args in [
            ('settings_load_language_settings',translations.load_language_settings,()),
            ('settings_load_language_pair',translations.load_language_pair,('EN',)),
            ('settings_get_translations',translations.get_translations,('info','?')),
            ('settings_load_settings_mapping',loader.load_settings_mapping,()),
            ('settings_resolve_glyph_id',chart_defaults.resolve_glyph_id,('Sun',)),
            ('settings_dynamic_fixed_stars',chart_defaults.build_dynamic_fixed_star_settings,(['Sirius'],[])),
            ('settings_dynamic_midpoints',chart_defaults.build_dynamic_midpoint_settings,(['Sun_Moon_Midpoint'],[])),
        ]:
            with self.subTest(route=route),patch.object(_native,route,side_effect=RuntimeError('native path')):
                with self.assertRaisesRegex(RuntimeError,'native path'):helper(*args)

    def test_builtin_translation_values_and_explicit_leaf_identity(self):
        leaf = []
        table = {'EN': {'info': 'Edited'}, 'XX': {'info': leaf}}
        with patch.object(translations, 'LANGUAGE_SETTINGS', table):
            self.assertEqual(translations.get_translations('info', '?', language='XX'), 'Info')
            self.assertEqual(translations.load_language_settings()['EN']['info'], 'Info')
        self.assertIs(translations.get_translations('info', None, language_dict={'info': leaf}), leaf)
        self.assertEqual(translations.get_translations('info', '?', language_dict={'info': None}), 'Info')
        self.assertIs(translations.get_translations(
            'info', '?', language_dict={}, fallback_dict={'info': False},
        ), False)
        default = object()
        self.assertIs(translations.get_translations('missing', default), default)

    def test_merge_order_sequence_types_and_independent_selected_copies(self):
        custom = {'a': {'x': 4, 'z': 5}, 'tuple': ([1], 2), 'last': 6}
        result = translations.load_language_settings({'XX': custom})
        self.assertEqual(list(result['XX']), ['a', 'tuple', 'last'])
        self.assertEqual(list(result['XX']['a']), ['x', 'z'])
        self.assertIsInstance(result['XX']['tuple'], tuple)
        result['XX']['tuple'][0].append(9)
        self.assertEqual(custom['tuple'][0], [1])
        selected, english = translations.load_language_pair('missing', {'EN': custom})
        self.assertEqual(selected, english)
        self.assertIsNot(selected, english)
        self.assertIsNot(selected['a'], english['a'])
        selected['a']['x'] = 8
        self.assertEqual(english['a']['x'], 4)

    def test_returned_builtin_translation_mappings_are_independent(self):
        baseline = translations.load_language_settings()
        edited = translations.load_language_settings()
        edited["IT"]["celestial_points"]["Sun"] = "Caller-local value"
        self.assertEqual(translations.load_language_settings(), baseline)

        selected, fallback = translations.load_language_pair("EN")
        original = fallback["celestial_points"]["Sun"]
        selected["celestial_points"]["Sun"] = "Only this mapping changed"
        self.assertEqual(fallback["celestial_points"]["Sun"], original)
        self.assertEqual(translations.load_language_pair("EN")[0]["celestial_points"]["Sun"],
                         original)

    def test_deprecated_loader_warns_and_uses_builtin_defaults(self):
        with patch.object(loader, 'LANGUAGE_SETTINGS', {'EN': {'info': 'Edited'}}):
            with warnings.catch_warnings(record=True) as records:
                warnings.simplefilter('always')
                result = loader.load_settings_mapping({'EN': {'info': 'merged'}})
            self.assertEqual(result['language_settings']['EN']['info'], 'merged')
            self.assertEqual(result['language_settings']['EN']['cusp'], 'Cusp')
            self.assertEqual(
                [str(record.message) for record in records],
                ['load_settings_mapping is deprecated and will be removed in kerykeion 7.0.0; use kerykeion.settings.translations.load_language_settings instead'],
            )
            self.assertIs(records[0].category, DeprecationWarning)

    def test_dynamic_public_configuration_order_gaps_duplicates_and_unicode(self):
        with patch.object(chart_defaults,'DYNAMIC_FIXED_STAR_SETTING_ID_BASE',3000),patch.object(chart_defaults,'DEFAULT_FIXED_STAR_COLOR','custom'):
            rows=chart_defaults.build_dynamic_fixed_star_settings(['Sun','Alpha_Star','Alpha_Star','\ud800_星'],[{'name':'Sun'}])
        self.assertEqual([row['id'] for row in rows],[3001,3002,3003])
        self.assertEqual([row['label'] for row in rows],['Alpha Star','Alpha Star','\ud800 星'])
        self.assertEqual([list(row) for row in rows],[['id','name','color','element_points','label','glyph_id']]*3)
        self.assertTrue(all(row['color']=='custom' and row['glyph_id']=='FixedStar' for row in rows))
        rows=chart_defaults.build_dynamic_midpoint_settings(['Sun_Moon_Midpoint','Midpoint','\ud800_星_Midpoint'],())
        self.assertEqual([row['label'] for row in rows],['Sun/Moon','Midpoint','\ud800/星'])
        with patch.object(chart_defaults,'KNOWN_GLYPH_NAMES',frozenset({'Custom'})):
            self.assertEqual(chart_defaults.resolve_glyph_id('Custom'),'Custom')
            self.assertEqual(chart_defaults.resolve_glyph_id('Sun'),'FixedStar')
            self.assertEqual(chart_defaults.resolve_glyph_id('Sun_Moon_Midpoint'),'Midpoint')


if __name__=='__main__':unittest.main()
