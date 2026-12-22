"""Raw planet-centric TT boundary, actual flags and owner error identity."""

import inspect
import os
from pathlib import Path
import struct
import tempfile
import unittest

from compatibility_paths import SOURCE_PYTHON
from failures import expect_public_failure
from utc_sdk_support import DATA, LIB_PYTHON, backend, run_lib_oracle


class PublicCalcPctrTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(str(DATA))

    def tearDown(self):
        backend.ephe.select_leb(str(DATA))

    def test_source_signature_and_six_word_actual_flag_result(self):
        signature = inspect.signature(backend.ephe.calc_pctr)
        self.assertEqual(list(signature.parameters), ["tjdet", "planet", "center", "flags"])
        self.assertEqual(signature.parameters["flags"].default, 258)
        value = backend.ephe.calc_pctr(tjdet=2451545.0, planet=4, center=5)
        self.assertIs(type(value), tuple)
        self.assertEqual(len(value), 2)
        self.assertIs(type(value[0]), tuple)
        self.assertEqual(len(value[0]), 6)
        self.assertTrue(all(type(word) is float for word in value[0]))
        self.assertIs(type(value[1]), int)
        self.assertTrue(0 <= value[0][0] < 360)
        self.assertGreater(value[0][2], 0)

    def test_closed_lifecycle_requires_explicit_reopen(self):
        backend.ephe.close()
        with expect_public_failure(self, backend.EpheSessionClosedError):
            backend.ephe.calc_pctr(2451545.0, 4, 5)
        backend.ephe.reopen()

    def test_analytical_barycentric_requirement_refuses_without_fallback(self):
        initial = backend.ephe.data_identity()
        try:
            backend.ephe.select_analytical()
        except RuntimeError as error:
            self.assertIs(type(error), RuntimeError)
            self.assertEqual(backend.ephe.data_identity(), initial)
            return
        identity = backend.ephe.data_identity()
        with expect_public_failure(self, backend.Error):
            backend.ephe.calc_pctr(2451545.0, 4, 5)
        self.assertEqual(backend.ephe.data_identity(), identity)

    def test_raw_sidereal_projections_reach_the_selected_native_session(self):
        # Compare the facade to the separately installed SDK's raw TT entry.
        # Its named convenience argument would discard the raw projection bits.
        worker = """
import struct

ephe.set_calc_mode("leb")
ephe.set_network_policy("sealed")
ephe.set_leb_file(sys.argv[2])
assert [row["path"] for row in ephe.get_leb_inventory()["files"]] == [sys.argv[2]]
result = []
for projection in (256, 512, 2048):
    ephe.set_sid_mode(1 | projection)
    values, flags = ephe.calc_pctr(2451545.0, 4, 5, 258 | 65536)
    result.append([[struct.pack(">d", word).hex() for word in values], flags])
print(json.dumps(result))
"""
        python = (os.environ.get("KERYKEION_LIB_ORACLE_PYTHON")
                  or os.environ.get("KERYKEION_TEST_SDK_PYTHON")
                  or LIB_PYTHON or str(SOURCE_PYTHON))
        # select_leb binds one image. Keep adjacent groups out of SDK discovery.
        image = DATA.resolve(strict=True)
        with tempfile.TemporaryDirectory() as directory:
            isolated = Path(directory) / image.name
            isolated.symlink_to(image)
            expected = run_lib_oracle(python, worker, str(isolated), timeout=60)
        self.assertEqual([Path(path).resolve() for path in backend.ephe.get_leb_inventory()["files"]], [image])
        actual = []
        try:
            for projection in (256, 512, 2048):
                backend.ephe.set_sid_mode(1 | projection)
                result = backend.ephe.calc_pctr(2451545.0, 4, 5, 258 | 65536)
                self.assertIs(type(result), tuple)
                self.assertEqual(len(result), 2)
                self.assertIs(type(result[0]), tuple)
                self.assertEqual(len(result[0]), 6)
                self.assertTrue(all(type(word) is float for word in result[0]))
                self.assertIs(type(result[1]), int)
                actual.append([[struct.pack(">d", word).hex() for word in result[0]], result[1]])
        finally:
            backend.reset_ephemeris_session()
        self.assertTrue(actual == expected, "native raw Session words or returned flags differ")


if __name__ == "__main__":
    unittest.main()
