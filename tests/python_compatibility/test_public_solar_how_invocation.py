"""Public sol_eclipse_how invocation through the selected native owner."""

import unittest

from eclipse_observer_invocation_support import EclipseObserverInvocationChecks, compare_swiss


class PublicSolarHowInvocationTests(EclipseObserverInvocationChecks, unittest.TestCase):
    operation_name = 'sol_eclipse_how'
    day = 2460310.5
    site = (12.5, 41.9, 0.0)
    search = False
    date_error = 'original circumstance day'
    date_note = 'original circumstance note'
    site_kind = 'circumstance'

    def test_free_binding_precedes_original_masks_and_site(self):
        self.assert_lib_binding()

    def test_c_real_then_flags_then_keywords_then_site(self):
        self.assert_c_argument_order()

    def test_c_site_rejects_custom_real_without_callback(self):
        self.assert_c_custom_coordinate_rejected()

    def test_c_original_requested_flags_and_native_identity(self):
        self.assert_c_full_result()

    def test_c_length_replacement_and_original_item_error(self):
        self.assert_c_site_errors()

    def test_requested_jpl_preserves_actual_native_outcome(self):
        self.assert_c_jpl_outcome()


if __name__ == "__main__":
    unittest.main()
