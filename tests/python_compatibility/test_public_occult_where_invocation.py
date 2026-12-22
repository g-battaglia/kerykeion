"""Public occultation geography argument order and native result."""

import unittest

from occult_invocation_support import DAY, OccultInvocationChecks, backend


class PublicOccultWhereInvocationTests(OccultInvocationChecks, unittest.TestCase):
    operation_name = 'lun_occult_where'
    callback_notes = ['original occultation geography note']

    def test_free_binding_precedes_original_moon_guard(self):
        self.assert_free_binding()

    def test_c_body_is_required_before_native_acquisition(self):
        backend.ephe.close()
        with self.assertRaises(TypeError) as caught:
            self.operation(DAY)
        self.assertEqual(str(caught.exception), "function missing required argument 'body' (pos 2)")
        self.assert_body_id_limits()

    def test_c_real_callback_and_original_notes_precede_keyword_error(self):
        failure = RuntimeError('original occultation geography day')
        failure.add_note(self.callback_notes[0])
        self.assert_c_callback_before_keyword(failure)

    def test_c_requested_bits_and_native_return_identity(self):
        self.assertEqual(self.operation(tjdut=DAY, body=0, flags=32770), self.operation(DAY, 0, 32770))
        self.compare_native(DAY, 0, 32770)
        # The low 32 bits of both invalid IDs would select the Sun.
        for body in (2**32, -(2**32)):
            with self.subTest(body=body), self.assertRaises(OverflowError):
                self.operation(DAY, body)


if __name__ == '__main__':
    unittest.main()
