"""Public global solar argument admission and exact SDK outcomes."""

import unittest

from compatibility_paths import EPHE_DIR, real_backend
from raw_eclipse_sdk_support import compare_swiss
from utc_sdk_support import DATA, backend

DAY = 2460310.5


class GlobalInvocationChecks:
    def setUp(self):
        owner = backend.ephe
        if real_backend() == 'libephemeris':
            owner.select_leb(DATA)
        else:
            owner.select_swiss()
            owner.set_ephe_path(EPHE_DIR)
        self.addCleanup(owner.reopen)
        self.operation = getattr(owner, self.operation_name)

    def assert_leb_binding_precedence(self):
        backend.ephe.close()
        with self.assertRaises(TypeError) as caught:
            self.operation(tjdut=None, bad=0)
        self.assertEqual(
            str(caught.exception), f"{self.operation_name}() got an unexpected keyword argument 'bad'"
        )

    def assert_swiss_conversion_precedence(self):
        error = RuntimeError('original real failure')
        note = f'original {self.eclipse_kind} note'
        error.add_note(note)

        class Date:
            def __float__(self):
                raise error

        backend.ephe.close()
        with self.assertRaises(RuntimeError) as caught:
            self.operation(Date(), bad=0)
        self.assertIs(caught.exception, error)
        self.assertEqual(error.__notes__, [note])
        self.assertIsNone(error.__context__)
        self.assertIsNone(error.__cause__)
        with self.assertRaises(TypeError) as caught:
            self.operation(DAY, backwards=None)
        self.assertEqual(str(caught.exception), "'NoneType' object cannot be interpreted as an integer")
        with self.assertRaises(OverflowError) as caught:
            self.operation(DAY, flags=2**31)
        self.assertEqual(str(caught.exception), 'signed integer is greater than maximum')


class PublicSolarGlobalInvocationTests(GlobalInvocationChecks, unittest.TestCase):
    operation_name = 'sol_eclipse_when_glob'
    eclipse_kind = 'solar'

    def test_leb_free_binding_precedes_original_operand_validation(self):
        self.assert_leb_binding_precedence()

    def test_swiss_real_then_index_then_keyword_order_and_original_errors(self):
        self.assert_swiss_conversion_precedence()

    def test_selected_c_original_requested_bits_and_native_return_identity(self):
        case = (DAY, 32770, 0, 2)
        self.assertEqual(self.operation(tjdut=DAY, flags=32770, backwards=2), self.operation(*case))
        compare_swiss(self, self.operation_name, [case])

    def test_requested_jpl_preserves_actual_native_outcome(self):
        # This search result does not identify which data source served it.
        compare_swiss(self, self.operation_name, [(DAY, 1, 0, False)])


if __name__ == '__main__':
    unittest.main()
