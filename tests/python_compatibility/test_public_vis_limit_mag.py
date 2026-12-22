"""Complete native limiting magnitude, original status and source acquisition order."""
import inspect
from compatibility_paths import LEB_FILE as DATA
import struct
import unittest

from configuration_setter_sdk_support import CONFIGURE, reference, sdk

JD = 2460310.5
SITE = (12.5, 41.9, 0.0)
ATMO = (1013.25, 15.0, 50.0, 0.0)
VIEWER = (36.0, 1.0, 0.0, 0.0, 0.0, 0.0)
DRIVER = sdk.DRIVER + CONFIGURE + """
print(json.dumps([ephe.vis_limit_mag(*args) for args in json.loads(sys.argv[2])]))
"""
backend = sdk.backend


class PublicVisLimitMagTests(unittest.TestCase):
    def setUp(self):
        if backend.BACKEND_NAME == 'libephemeris':
            backend.ephe.select_leb(str(DATA))
        else:
            backend.ephe.select_analytical()

    def tearDown(self):
        backend.reset_ephemeris_session()

    def test_signature_full_native_words_and_below_horizon_policy(self):
        sig = inspect.signature(backend.ephe.vis_limit_mag)
        self.assertEqual(list(sig.parameters), ['tjdut', 'geopos', 'atmo', 'observer', 'objname', 'flags'])
        self.assertEqual(sig.parameters['flags'].default, 2)
        statuses = []
        for jd in (JD, JD + 0.25):
            value = backend.ephe.vis_limit_mag(jd, SITE, ATMO, VIEWER, 'Venus')
            self.assertIs(type(value), tuple)
            self.assertIs(type(value[0]), float)
            self.assertIs(type(value[1]), tuple)
            self.assertEqual(len(value[1]), 10)
            self.assertTrue(all(type(word) is float for word in value[1]))
            statuses.append(value[0])
            if value[0] == -2.0:
                self.assertEqual(value[1][0], -100.0)
                self.assertTrue(all(word == 0.0 for word in value[1][1:]))
        self.assertIn(-2.0, statuses)

    @unittest.skipUnless(sdk.ENGINE == 'libephemeris', 'requires Lib operand notes')
    def test_typed_day_precedes_object_checks_and_sun_refuses(self):
        with self.assertRaises(TypeError) as malformed:
            backend.ephe.vis_limit_mag(None, None, None, None, '')
        self.assertEqual(str(malformed.exception), 'must be real number, not NoneType')
        self.assertEqual(malformed.exception.__notes__, ["while processing 'tjdut'"])
        with self.assertRaises(backend.Error) as caught:
            backend.ephe.vis_limit_mag(JD, SITE, ATMO, VIEWER, '')
        self.assertEqual(str(caught.exception), 'vis_limit_mag: objname cannot be empty')
        with self.assertRaises(backend.Error) as caught:
            backend.ephe.vis_limit_mag(JD, SITE, ATMO, VIEWER, 'Sun')
        self.assertEqual(str(caught.exception), 'vis_limit_mag: it makes no sense to call vis_limit_mag() for the Sun')

    def test_visibility_metadata(self):
        for name, value in [('HELFLAG_VISLIM_DARK', 4096), ('HELFLAG_VISLIM_NOMOON', 8192),
                            ('HELFLAG_VISLIM_PHOTOPIC', 16384), ('HELFLAG_VISLIM_SCOTOPIC', 32768),
                            ('HELFLAG_BELOW_HORIZON', -2), ('HELFLAG_PHOTOPIC', 0), ('HELFLAG_SCOTOPIC', 1)]:
            self.assertIs(type(getattr(backend.ephe, name)), int)
            self.assertEqual(getattr(backend.ephe, name), value)

    @unittest.skipUnless(sdk.ENGINE == 'swisseph' and sdk.SWISS_PYTHON and sdk.SDK_DIGEST,
                         'requires the admitted Swiss SDK interpreter')
    def test_swiss_visibility_has_complete_layout_and_rejects_closed_owner(self):
        cases = [(day, SITE, ATMO, VIEWER, 'Venus', 4) for day in (JD, JD + 0.25)]
        owner, expected = reference(self, 'swisseph', cases, DRIVER)
        owner.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            owner.vis_limit_mag(*cases[0])
        owner.reopen()
        self.assertEqual([status for status, _ in expected], [-2.0, 0.0])
        for args, (expected_status, expected_words) in zip(cases, expected, strict=True):
            result = owner.vis_limit_mag(*args)
            self.assertIs(type(result), tuple)
            status, words = result
            self.assertIs(type(status), float)
            self.assertIs(type(words), tuple)
            self.assertTrue(all(type(word) is float for word in words))
            self.assertTrue(struct.pack('!11d', status, *words) ==
                            struct.pack('!11d', expected_status, *expected_words),
                            'complete native visibility words differ')


if __name__ == '__main__':
    unittest.main()
