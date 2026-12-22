"""Public global lunar argument admission and exact SDK outcomes."""

import unittest

from raw_eclipse_sdk_support import compare_swiss
from test_public_solar_global_invocation import DAY, GlobalInvocationChecks, backend


class PublicLunarGlobalInvocationTests(GlobalInvocationChecks, unittest.TestCase):
    operation_name = 'lun_eclipse_when'
    eclipse_kind = 'lunar'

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

    def test_c_annular_filter_uses_actual_diagnostic_without_transport_context(self):
        with self.assertRaises(backend.Error) as caught:
            self.operation(DAY, ecltype=8)
        self.assertEqual(str(caught.exception), "swisseph.lun_eclipse_when: annular lunar eclipses don't exist")
        self.assertIsNone(caught.exception.__context__)
        self.assertIsNone(caught.exception.__cause__)
        self.assertFalse(caught.exception.__suppress_context__)


if __name__ == '__main__':
    unittest.main()
