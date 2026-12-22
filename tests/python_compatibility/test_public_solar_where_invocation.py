"""Public sol_eclipse_where invocation through the selected native owner."""

import unittest

from eclipse_observer_invocation_support import EclipseObserverInvocationChecks, compare_swiss


class PublicSolarWhereInvocationTests(EclipseObserverInvocationChecks, unittest.TestCase):
    operation_name = 'sol_eclipse_where'
    day = 2460310.5
    site = None
    search = False
    date_error = 'original geography day'
    date_note = 'original geography note'

    def test_free_binding_precedes_original_flag_date_order(self):
        self.assert_lib_binding()

    def test_c_real_then_index_then_keyword_order(self):
        self.assert_c_argument_order()

    def test_c_requested_flags_and_original_native_identity(self):
        self.assert_c_full_result()

    def test_actual_native_complete_geography(self):
        compare_swiss(self, self.operation_name, [(self.day, 2)])
        result = self.operation(self.day)
        self.assertEqual((len(result[1]), len(result[2])), (10, 20))


if __name__ == "__main__":
    unittest.main()
