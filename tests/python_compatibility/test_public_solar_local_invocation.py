"""Public sol_eclipse_when_loc invocation through the selected native owner."""

import unittest

from eclipse_observer_invocation_support import EclipseObserverInvocationChecks, compare_swiss


class PublicSolarLocalInvocationTests(EclipseObserverInvocationChecks, unittest.TestCase):
    operation_name = 'sol_eclipse_when_loc'
    day = 2460310.5
    site = (12.5, 41.9, 0.0)
    search = True
    date_error = 'original local day failure'
    date_note = 'original local day note'
    site_kind = 'local'

    def test_free_binding_precedes_original_masks_and_site(self):
        self.assert_lib_binding()

    def test_c_real_then_integer_then_keyword_then_site_order(self):
        self.assert_c_argument_order()

    def test_c_site_does_not_call_custom_real_protocol(self):
        self.assert_c_custom_coordinate_rejected()

    def test_c_original_requested_flags_and_native_return_identity(self):
        self.assert_c_full_result()

    def test_c_length_failure_replaced_but_item_failure_identity_retained(self):
        self.assert_c_site_errors()

    def test_requested_jpl_preserves_actual_native_outcome(self):
        self.assert_c_jpl_outcome()


if __name__ == "__main__":
    unittest.main()
