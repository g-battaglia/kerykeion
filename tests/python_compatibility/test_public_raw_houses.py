"""Installed raw house ABI: complete native arrays, not scientific acceptance.

Only shape/status/scalar proof is retained. Astronomy stays in the selected
native adapter; chart polar fallback is deliberately not applied to raw calls.
"""

import importlib.abc
import inspect
import math
from pathlib import Path
import sys
import unittest
from unittest.mock import patch


sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import LEB_FILE as DATA, real_backend, select_real_backend


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402

JD = 2460111.0208333335
SYSTEMS = "ABCD FHIiKLMNOPQRSTUV WXY".replace(" ", "")


class PublicRawHousesTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        select_real_backend(backend.ephe, analytical=True)

    def test_source_signature_and_defaults(self):
        for name in ("houses_ex", "houses_ex2"):
            signature = inspect.signature(getattr(backend.ephe, name))
            self.assertEqual(list(signature.parameters), ["tjdut", "lat", "lon", "hsys", "flags"])
            self.assertEqual(signature.parameters["hsys"].default, 80)
            self.assertEqual(signature.parameters["flags"].default, 0)

    def assert_raw_house_selector(self, system, result):
        selector = ord(system)
        if real_backend() == "libephemeris":
            self.assertEqual(backend.ephe.houses_ex(JD, 41.9, 12.5, selector), result[:2])
        else:
            with self.assertRaises(TypeError) as caught:
                backend.ephe.houses_ex(JD, 41.9, 12.5, selector)
            self.assertEqual(str(caught.exception), "argument 4 must be a byte string of length 1, not int")
        self.assertEqual(backend.ephe.houses_ex(JD, 41.9, 12.5, system.encode()), result[:2])

    def test_complete_arrays_and_native_ring_agreement(self):
        for system in SYSTEMS:
            with self.subTest(system=system):
                result = backend.ephe.houses_ex2(JD, 41.9, 12.5, system.encode())
                self.assertEqual(tuple(map(len, result)), (12, 8, 12, 8))
                self.assertTrue(all(type(part) is tuple for part in result))
                self.assertTrue(all(math.isfinite(x) for part in result for x in part))
                self.assert_raw_house_selector(system, result)
                ring = backend.ephe.houses_ring(JD, 41.9, 12.5, house_system=system)
                self.assertEqual(result[0], tuple(ring["cusps"]))
                self.assertEqual(result[2], tuple(ring["cusp_speeds"]))
                self.assertEqual(result[1][0], ring["ascendant"])
                self.assertEqual(result[1][1], ring["medium_coeli"])
                self.assertEqual(result[1][3], ring["vertex"])
                self.assertEqual(result[3][0], ring["ascendant_speed"])
                self.assertEqual(result[3][1], ring["medium_coeli_speed"])

    def test_gauquelin_is_not_truncated(self):
        result = backend.ephe.houses_ex2(JD, 41.9, 12.5, b"G")
        self.assertEqual(tuple(map(len, result)), (36, 8, 36, 8))
        self.assert_raw_house_selector("G", result)

    def test_raw_flags_override_inherited_zodiac_without_mutating_block(self):
        tropical = backend.ephe.houses_ex2(JD, 41.9, 12.5)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            self.assertEqual(backend.ephe.houses_ex2(JD, 41.9, 12.5), tropical)
            sidereal = backend.ephe.houses_ex2(JD, 41.9, 12.5, flags=65536)
            ring = backend.ephe.houses_ring(JD, 41.9, 12.5)
            self.assertEqual(sidereal[0], tuple(ring["cusps"]))
            self.assertEqual(sidereal[2], tuple(ring["cusp_speeds"]))
            self.assertEqual(backend.ephe.current_config.zodiac_type, "Sidereal")
        self.assertNotEqual(sidereal[0], tropical[0])

    def test_radians_bit_retains_source_degree_arrays_and_rates(self):
        degrees = backend.ephe.houses_ex2(JD, 41.9, 12.5)
        flagged = backend.ephe.houses_ex2(JD, 41.9, 12.5, flags=4096)
        self.assertEqual(flagged, degrees)
        self.assertEqual(backend.ephe.houses_ex2(JD, 41.9, 12.5, flags=258), degrees)

    def test_raw_polar_failure_does_not_apply_chart_fallback(self):
        with self.assertRaises(_native.NativeCalculationError):
            backend.ephe.houses_ex2(JD, 78.0, 15.0, b"P")
        ring = backend.ephe.houses_ring(JD, 78.0, 15.0, house_system="P")
        self.assertIsNotNone(ring["polar_fallback"])

    def test_source_selector_aliases_unknowns_and_lowercase_g_shape(self):
        backend.ephe.select_leb(str(DATA))
        default = backend.ephe.houses_ex2(JD, 41.9, 12.5)
        for system in (999, -1, b"Z", b"\xdf", "ß", "p"):
            with self.subTest(system=system):
                self.assertEqual(backend.ephe.houses_ex2(JD, 41.9, 12.5, system), default)
        equal = backend.ephe.houses_ex2(JD, 41.9, 12.5, "A")
        for system in ("E", "e", "a"):
            self.assertEqual(backend.ephe.houses_ex2(JD, 41.9, 12.5, system), equal)
        full = backend.ephe.houses_ex2(JD, 41.9, 12.5, "G")
        lower = backend.ephe.houses_ex2(JD, 41.9, 12.5, "g")
        self.assertEqual(lower, (full[0][:12], full[1], full[2][:12], full[3]))
        for system, message in (
            (b"", 'house-system identifier must be a single character, not ""'),
            (b"PP", 'house-system identifier must be a single character, not "PP"'),
            (None, "'NoneType' object cannot be interpreted as an integer"),
        ):
            with self.assertRaises(TypeError) as caught:
                backend.ephe.houses_ex2(JD, 41.9, 12.5, system)
            self.assertEqual(str(caught.exception), message)
            self.assertEqual(caught.exception.__notes__, ["while processing 'hsys'"])

    def test_validation_and_closed_handle(self):
        for system in (b"", b"PP", "PP", None):
            with self.subTest(system=system), self.assertRaises((TypeError, ValueError)):
                backend.ephe.houses_ex2(JD, 41.9, 12.5, system)
        result = backend.ephe.houses_ex2(JD,41.9,12.5,flags=512)
        self.assertEqual([len(row) for row in result],[12,8,12,8])
        self.assertTrue(all(math.isfinite(value) for row in result for value in row))
        with self.assertRaises(_native.NativeCalculationError):
            backend.ephe.houses_ex2(float("nan"), 41.9, 12.5)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.houses_ex(JD, 41.9, 12.5)
        backend.ephe.reopen()
        self.assertEqual(len(backend.ephe.houses_ex(JD, 41.9, 12.5)[1]), 8)


    def test_explicit_leb_selection_full_arrays(self):
        self.assertTrue(DATA.is_file(), "explicit existing LEB image required")
        backend.ephe.select_leb(str(DATA))
        for system in (b"P", b"i", b"G"):
            result = backend.ephe.houses_ex2(JD, 41.9, 12.5, system)
            size = 36 if system == b"G" else 12
            self.assertEqual(tuple(map(len, result)), (size, 8, size, 8))
            self.assertEqual(backend.ephe.data_identity()["engine"], "libephemeris")


if __name__ == "__main__":
    unittest.main()
