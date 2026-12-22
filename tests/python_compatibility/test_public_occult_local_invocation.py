"""Public local occultation argument order, observer and native result."""

import unittest

from occult_invocation_support import DAY, SITE, OccultInvocationChecks, backend


class PublicOccultLocalInvocationTests(OccultInvocationChecks, unittest.TestCase):
    operation_name = 'lun_occult_when_loc'
    callback_notes = ['original local note']

    def test_free_binding_before_original_moon_guard(self):
        self.assert_free_binding(SITE)

    def test_c_real_callback_notes_before_keywords(self):
        failure = RuntimeError('original local day')
        failure.add_note(self.callback_notes[0])
        self.assert_c_callback_before_keyword(failure, SITE)

    def test_c_flag_width_and_index_precede_target_and_site_admission(self):
        self.assert_c_integer_errors((None,), (SITE,))

    def test_c_requested_bits_controls_site_and_native_identity(self):
        args = (DAY, 'Spica', SITE, 258, 32769)
        self.assertEqual(self.operation(DAY, 'Spica', (*SITE, object()), 258, 32769), self.operation(*args))
        self.compare_native(*args)

    def test_c_failed_length_uses_original_operation_without_callback_cause(self):
        class Site:
            def __len__(self):
                raise RuntimeError('original local length')

            def __getitem__(self, index):
                raise AssertionError('item admission')

        backend.ephe.close()
        with self.assertRaises(TypeError) as caught:
            self.operation(DAY, 0, Site())
        error = caught.exception
        self.assertEqual(str(error), 'swisseph.lun_occult_when_loc: geopos: is not a sequence of length >= 3')
        self.assertIsNone(error.__cause__)
        self.assertIsNone(error.__context__)
        self.assertFalse(error.__suppress_context__)

    def test_leb_numeric_target_comparison_precedes_native_integer_transport(self):
        self.assert_lib_invalid_target(SITE)


if __name__ == '__main__':
    unittest.main()
