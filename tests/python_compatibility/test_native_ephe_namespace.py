"""Public penumbral eclipse flag and its consumer."""

import importlib
import unittest


class NativeEpheNamespace(unittest.TestCase):
    def test_penumbral_flag_matches_consumed_native_c_contract(self):
        """Pinned Swiss C9083a12 swephexp.h defines type64; visibility128 differs.

        This checks namespace initialization and the actual Moonutils consumer,
        without calculating an eclipse or selecting a different engine. The
        consumed b758449 Rust binding independently declares the same type bit.
        """
        backend = importlib.import_module("kerykeion.ephemeris_backend.backend")
        utils = importlib.import_module("kerykeion.moon_phase_details.utils")
        self.assertEqual(
            (
                getattr(backend.ephe, "ECL_PENUMBRAL", None),
                utils.ECL_PENUMBRAL,
                utils.describe_lunar_eclipse_type(64),
                utils.describe_lunar_eclipse_type(128),
            ),
            (64, 64, "Penumbral Lunar Eclipse", "Lunar Eclipse"),
        )



if __name__ == "__main__":
    unittest.main()
