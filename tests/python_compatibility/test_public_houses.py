"""Plain houses preserves tropical raw arrays and source iflag semantics."""

import importlib.abc
import inspect
import sys
import unittest
from compatibility_paths import LEB_FILE, real_backend, select_real_backend


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402

JD = 2460111.0208333335


class PublicHousesTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        backend.ephe.reopen()

    def test_source_signature_defaults_keywords_and_complete_arrays(self):
        signature = inspect.signature(backend.ephe.houses)
        self.assertEqual(list(signature.parameters), ["tjdut", "lat", "lon", "hsys", "iflag"])
        self.assertEqual(signature.parameters["hsys"].default, 80)
        self.assertEqual(signature.parameters["iflag"].default, 0)
        result = backend.ephe.houses(tjdut=2451545.0, lat=51.5, lon=-0.12)
        self.assertIs(type(result), tuple)
        self.assertEqual([len(a) for a in result], [12, 8])
        for array in result:
            self.assertIs(type(array), tuple)
            self.assertTrue(all(type(word) is float for word in array))
        self.assertEqual(result, backend.ephe.houses_ex(2451545.0, 51.5, -0.12))

    def test_sidereal_radians_speed_bits_remain_tropical_and_owned(self):
        backend.ephe.select_leb(str(LEB_FILE))
        tropical = backend.ephe.houses(JD, 41.9, 12.5)
        identity = backend.ephe.data_identity()
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            for flags in (0, 2, 4, 258, 4096, 65536, 65536 | 4096 | 256 | 2):
                self.assertEqual(backend.ephe.houses(JD, 41.9, 12.5, iflag=flags), tropical)
            self.assertNotEqual(backend.ephe.houses_ex(JD, 41.9, 12.5, flags=65536), tropical)
            self.assertEqual(backend.ephe.current_config.sidereal_mode, "LAHIRI")
            self.assertEqual(backend.ephe.data_identity(), identity)
        self.assertEqual(backend.ephe.selected_backend, "leb")

    def test_source_selectors_gauquelin_shapes_and_sunshine_variants(self):
        backend.ephe.select_leb(str(LEB_FILE))
        for selector in (80, "p", b"P", "E", "?", "I", "i", "G", "g"):
            result = backend.ephe.houses(JD, 41.9, 12.5, selector)
            self.assertEqual(result, backend.ephe.houses_ex(JD, 41.9, 12.5, selector))
            self.assertEqual(len(result[0]), 36 if selector == "G" else 12)
            self.assertEqual(len(result[1]), 8)
        for selector, message in (
            ("PP", 'house-system identifier must be a single character, not "PP"'),
            (None, "'NoneType' object cannot be interpreted as an integer"),
        ):
            with self.assertRaises(TypeError) as caught:
                backend.ephe.houses(JD, 41.9, 12.5, selector)
            self.assertEqual(str(caught.exception), message)
            self.assertEqual(caught.exception.__notes__, ["while processing 'hsys'"])

    def test_native_error_identity_raw_polar_and_closed_owner(self):
        for latitude in (78.0, 91.0):
            with self.assertRaises(_native.NativeCalculationError):
                backend.ephe.houses(JD, latitude, 12.5)
        with self.assertRaises(_native.NativeCalculationError):
            backend.ephe.houses(float("nan"), 41.9, 12.5)
        if real_backend() == "swisseph":
            with self.assertRaises(TypeError):
                backend.ephe.houses(JD, 41.9, 12.5, iflag=512)
        with self.assertRaises(TypeError):
            backend.ephe.houses(JD, 41.9, 12.5, iflag="2")
        backend.ephe.select_leb(str(LEB_FILE))
        ordinary = backend.ephe.houses(JD, 41.9, 12.5)
        for ignored in (512,):
            self.assertEqual(backend.ephe.houses(JD, 41.9, 12.5, iflag=ignored), ordinary)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.houses(JD, 41.9, 12.5)
        backend.ephe.reopen()
        self.assertEqual(len(backend.ephe.houses(JD, 41.9, 12.5)[1]), 8)


if __name__ == "__main__":
    unittest.main()
