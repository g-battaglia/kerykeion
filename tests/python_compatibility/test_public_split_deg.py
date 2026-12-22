"""Selected native degree splitting preserves complete tuples and closed metadata."""
import inspect
import unittest

from compatibility_paths import real_backend, select_real_backend
from failures import expect_public_failure
from kerykeion.ephemeris_backend import backend


class PublicSplitDegTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        backend.ephe.reopen()

    def test_signature_complete_source_tuple_and_formats(self):
        split = backend.ephe.split_deg
        signature = inspect.signature(split)
        self.assertEqual(tuple(signature.parameters), ("degree", "roundflag"))
        self.assertEqual(signature.parameters["roundflag"].default, 0)
        self.assertEqual(split(45.5), (45, 30, 0, 0.0, 1))
        self.assertEqual(split(degree=-30.5, roundflag=8), (0, 30, 0, 0.0, 1))
        self.assertEqual(split(450.0, 8), (0, 0, 0, 0.0, 15))
        self.assertEqual(tuple(type(value) for value in split(12.5, 1024)),
                         (int, int, int, float, int))

    def test_selected_native_boundary_identity_and_closed_metadata(self):
        ephe = backend.ephe
        selected = ephe.selected_backend
        identity = ephe.data_identity()
        self.assertEqual(ephe.split_deg(12.5, 8), (12, 30, 0, 0.0, 0))
        self.assertEqual(ephe.data_identity(), identity)
        ephe.close()
        self.assertEqual(ephe.split_deg(45.5), (45, 30, 0, 0.0, 1))
        with expect_public_failure(self, backend.EpheSessionClosedError):
            ephe.calc_ut(2451545.0, 0)
        self.assertEqual(ephe.selected_backend, selected)
        ephe.reopen()
        self.assertEqual(ephe.data_identity(), identity)

    @unittest.skipUnless(real_backend() == "swisseph", "requires selected Swiss")
    def test_sidereal_split_uses_selected_mode_and_tropical_split_does_not(self):
        ephe = backend.ephe
        ephe.set_sid_mode(0)
        tropical = ephe.split_deg(0.0)
        try:
            self.assertEqual(ephe.split_deg(0.0, 1024), (0, 0, 0, 0.0, 0))
            ephe.set_sid_mode(39)
            sheoran = ephe.split_deg(0.0, 1024)
            self.assertEqual(sheoran[:3], (3, 19, 59))
            self.assertEqual(ephe.split_deg(0.0, 1024), sheoran)
            self.assertEqual(ephe.split_deg(0.0), tropical)
        finally:
            ephe.set_sid_mode(0)
        self.assertEqual(ephe.split_deg(0.0, 1024), (0, 0, 0, 0.0, 0))

    def test_rounding_keep_and_large_flag_native_semantics(self):
        split = backend.ephe.split_deg
        self.assertEqual(split(29.9, 4 | 8)[4], 1)
        self.assertEqual(split(29.9, 4 | 8 | 16)[4], 0)
        # The SDK accepts a signed 32-bit mask, not an arbitrary-width bitset.
        for flags in (1 << 31, -(1 << 31) - 1, (1 << 80) | 8, -(1 << 80) | 8):
            with self.subTest(flags=flags), expect_public_failure(self, OverflowError):
                split(45.5, flags)
        for flags in (-(1 << 31), (1 << 31) - 1):
            with self.subTest(flags=flags):
                self.assertEqual(len(split(45.5, flags)), 5)
        with expect_public_failure(self, TypeError):
            split(45.5, None)
        if real_backend() == "libephemeris":
            with expect_public_failure(self, ValueError):
                split(float("nan"))
            for degree in (float("inf"), -float("inf"), float(1 << 63), -float(1 << 63), 1e20):
                for flags in (0, 8, 1024):
                    with self.subTest(degree=degree, flags=flags), expect_public_failure(self, OverflowError):
                        split(degree, flags)


if __name__ == "__main__":
    unittest.main()
