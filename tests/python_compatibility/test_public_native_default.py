"""Public import selection and explicit Swiss provider changes."""

import os
import json
from pathlib import Path
import subprocess
import sys
import unittest

from kerykeion.ephemeris_backend import backend
from position_sdk_support import LEB_FILE, SWISS_PATH, assert_sdk_position, sdk_positions

DAY = 2451545.0
FILE_FLAGS = (258, 260, 258 | 64, 258 | 512, 258 | 1024, 258 | 4096,
              258 | 8192, 258 | 16 | 8, 258 | 2048 | 65536)
ANALYTICAL_FLAGS = (258, 258 | 64, 258 | 512, 258 | 1024, 258 | 4096, 258 | 8192)
JPL_FILE = Path(os.environ.get(
    "KERYKEION_TEST_SWISS_JPL_FILE",
    Path.home() / ".libephemeris/assist/linux_p1550p2650.440",
))


class NativeDefaultTests(unittest.TestCase):
    def test_fresh_default_uses_native_swiss_file_source(self):
        lib = backend.BACKEND_NAME == "libephemeris"
        code = """
import json
from kerykeion.ephemeris_backend.backend import ephe
selection = ephe.selected_backend
position = ephe.calc_ut(2451545.0, 0)
print(json.dumps((selection, position, ephe.data_identity(), ephe.last_diagnostic)))
"""
        result = subprocess.run([sys.executable, "-I", "-B", "-c", code],
                                capture_output=True, text=True, check=True, timeout=30)
        selection, position, identity, diagnostic = json.loads(result.stdout)
        self.assertEqual(selection, "leb" if lib else "swiss")
        key = (0, 258, None)
        expected = sdk_positions(DAY, [key])
        assert_sdk_position(self, expected[key], lambda: position)
        self.assertEqual(identity["source"], "leb" if lib else "swiss_files")
        self.assertTrue(identity["source_is_requested"])
        if lib:
            self.assertEqual(Path(identity["data_path"]), Path(LEB_FILE))
        self.assertIs(type(diagnostic), str)

    @unittest.skipUnless(backend.BACKEND_NAME == "swisseph", "requires selected Swiss")
    def test_source_and_frame_flags_are_served_by_native_calls(self):
        backend.ephe.select_swiss()
        backend.ephe.set_ephe_path(SWISS_PATH)
        expected = sdk_positions(DAY, [(1, flags, None) for flags in FILE_FLAGS])
        for flags in FILE_FLAGS:
            with self.subTest(flags=flags):
                result = backend.ephe.calc_ut(DAY, 1, flags)
                assert_sdk_position(self, expected[1, flags, None], lambda: result)
                self.assertEqual(len(result[0]), 6)
                self.assertIs(type(result[1]), int)
                self.assertEqual(result[1] & 7, 4 if flags & 4 else 2)

    @unittest.skipUnless(backend.BACKEND_NAME == "swisseph", "requires selected Swiss")
    def test_explicit_moshier_keeps_native_frames_and_actual_analytical_source(self):
        backend.ephe.select_analytical()
        expected = sdk_positions(DAY, [(1, flags, None) for flags in ANALYTICAL_FLAGS],
                                 analytical=True)
        for flags in ANALYTICAL_FLAGS:
            with self.subTest(flags=flags):
                result = backend.ephe.calc_ut(DAY, 1, flags)
                assert_sdk_position(self, expected[1, flags, None], lambda: result)
                self.assertEqual(result[1] & 7, 4)
        self.assertEqual(backend.ephe.data_identity()["source"], "analytical")

    @unittest.skipUnless(backend.BACKEND_NAME == "swisseph", "requires selected Swiss")
    def test_native_pseudo_body_has_no_fabricated_physical_source(self):
        backend.ephe.select_swiss()
        backend.ephe.set_ephe_path(SWISS_PATH)
        key = (-1, 258, None)
        expected = sdk_positions(DAY, [key])
        result = backend.ephe.calc_ut(DAY, -1)
        self.assertEqual(len(result[0]), 6)
        assert_sdk_position(self, expected[key], lambda: result)
        identity = backend.ephe.data_identity()
        self.assertEqual(identity["source"], "other")
        self.assertIsNone(identity["data_path"])
        self.assertFalse(identity["source_is_requested"])

    @unittest.skipUnless(backend.BACKEND_NAME == "swisseph", "requires selected Swiss")
    def test_real_jpl_and_fallback_are_distinguished_by_actual_flags(self):
        self.assertTrue(JPL_FILE.is_file(), "the identified local JPL file is required")
        backend.ephe.select_swiss()
        search_path = os.pathsep.join((SWISS_PATH, str(JPL_FILE.parent)))
        backend.ephe.set_ephe_path(search_path)
        key = (0, 257, None)
        sequence = ((JPL_FILE.name, 1, "jpl"),
                    ("missing-selected-jpl.eph", 2, "swiss_files"),
                    (JPL_FILE.name, 1, "jpl"))
        for filename, native_flag, source in sequence:
            with self.subTest(filename=filename):
                expected = sdk_positions(DAY, [key], swiss_path=search_path, jpl_file=filename)
                backend.ephe.set_jpl_file(filename)
                result = backend.ephe.calc_ut(DAY, 0, 257)
                assert_sdk_position(self, expected[key], lambda: result)
                self.assertEqual(result[1] & 7, native_flag)
                identity = backend.ephe.data_identity()
                self.assertEqual(identity["source"], source)
                self.assertEqual(identity["requested_source"], "jpl")
                self.assertIs(identity["source_is_requested"], source == "jpl")
                self.assertIs(type(backend.ephe.last_diagnostic), str)


if __name__ == "__main__":
    unittest.main()
