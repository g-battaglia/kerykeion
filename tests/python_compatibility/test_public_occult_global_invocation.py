"""Public global occultation argument order and native result."""

import unittest

from occult_invocation_support import DAY, OccultInvocationChecks, backend


class PublicOccultGlobalInvocationTests(OccultInvocationChecks, unittest.TestCase):
    operation_name = 'lun_occult_when_glob'
    callback_notes = ['original global note']

    def test_free_binding_before_original_moon_guard(self):
        self.assert_free_binding()

    def test_c_real_callback_notes_before_keywords(self):
        failure = RuntimeError('original global day')
        failure.add_note(self.callback_notes[0])
        self.assert_c_callback_before_keyword(failure)

    def test_c_flag_width_and_index_precede_filter_target_admission(self):
        self.assert_c_integer_errors(ecltype=17)

    def test_c_requested_bits_raw_filter_and_native_identity(self):
        self.compare_native(DAY, 'Spica', 258, 4, 32769)

    def test_leb_numeric_target_comparison_precedes_native_integer_transport(self):
        self.assert_lib_invalid_target()

    def test_c_actual_filter_diagnostic_has_no_transport_cause(self):
        with self.assertRaises(backend.Error) as caught:
            self.operation(DAY, 3, ecltype=17)
        error = caught.exception
        self.assertEqual(str(error), 'swisseph.lun_occult_when_glob: central partial eclipses do not exist')
        self.assertIsNone(error.__cause__)
        self.assertIsNone(error.__context__)
        self.assertFalse(error.__suppress_context__)


if __name__ == '__main__':
    unittest.main()
