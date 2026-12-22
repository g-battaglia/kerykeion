"""Ordinary public raw configuration on the Rust-owned Swiss facade."""
import unittest
from kerykeion.ephemeris_backend import backend


class NativeConfigurationTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_swiss()
        backend.reset_ephemeris_session()

    def tearDown(self):
        backend.ephe.select_swiss()
        backend.reset_ephemeris_session()

    def test_raw_mode_and_reference_metadata(self):
        self.assertEqual(backend.ephe.get_sid_mode(full=True), (0, 0.0, 0.0))
        for mode in (0, 1, 255, 0x3101, -1):
            with self.subTest(mode=mode):
                self.assertIsNone(backend.ephe.set_sid_mode(mode, 2451545.0, 23.5))
                expected = mode & ~0x3f00 if mode >= 0 else mode
                self.assertEqual(backend.ephe.get_sid_mode(), expected)
                self.assertEqual(backend.ephe.get_sid_mode(full=True),
                                 (expected, 2451545.0, 23.5))

    def test_closed_configuration_does_not_reopen_the_owner(self):
        backend.ephe.close()
        self.assertIsNone(backend.ephe.set_topo(12.5, 41.9))
        self.assertIsNone(backend.ephe.set_sid_mode(1))
        self.assertIs(backend.ephe.is_closed, True)
        self.assertEqual(backend.ephe.get_sid_mode(full=True), (1, 0.0, 0.0))
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.set_jpl_file("ordinary-unused.eph")
        self.assertIs(backend.ephe.is_closed, True)

    def test_invalid_declared_setter_inputs_do_not_mutate_accepted_mode(self):
        backend.ephe.set_sid_mode(1, 123.0, 4.0)
        for values in ((1.5,), (1, object()), (1, 0.0, object())):
            with self.subTest(values=tuple(type(v).__name__ for v in values)):
                with self.assertRaises((TypeError, ValueError)):
                    backend.ephe.set_sid_mode(*values)
                self.assertEqual(backend.ephe.get_sid_mode(full=True), (1, 123.0, 4.0))

    def test_reset_clears_raw_mode_without_changing_selection(self):
        backend.ephe.set_sid_mode(1, 123.0, 4.0)
        backend.ephe.set_topo(12.5, 41.9, 100.0)
        backend.reset_ephemeris_session()
        self.assertEqual(backend.ephe.selected_backend, "swiss")
        self.assertEqual(backend.ephe.get_sid_mode(full=True), (0, 0.0, 0.0))

    def test_bad_filename_retains_native_error_and_open_state(self):
        with self.assertRaises(Exception) as error:
            backend.ephe.set_jpl_file("bad\0file.eph")
        self.assertTrue(str(error.exception))
        self.assertIs(backend.ephe.is_closed, False)
        self.assertEqual(backend.ephe.get_sid_mode(), 0)


if __name__ == "__main__":
    unittest.main()
