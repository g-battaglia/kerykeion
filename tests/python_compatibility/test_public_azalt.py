"""Complete raw horizon triples with source atmosphere and input layout."""

import importlib.abc
import inspect
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from compatibility_paths import select_real_backend
from kerykeion.ephemeris_backend import backend  # noqa: E402

class PublicAzaltTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)

    def tearDown(self):
        backend.ephe.reopen()

    def test_source_signature_constants_and_complete_float_tuple(self):
        self.assertEqual(
            list(inspect.signature(backend.ephe.azalt).parameters),
            ["tjdut", "flag", "geopos", "atpress", "attemp", "xin"],
        )
        self.assertEqual((backend.ephe.ECL2HOR, backend.ephe.EQU2HOR), (0, 1))
        value = backend.ephe.azalt(
            tjdut=2451545,
            flag=0,
            geopos=(12.5, 41.9, 0),
            atpress=1013.25,
            attemp=15,
            xin=(270, 10, 1),
        )
        self.assertIs(type(value), tuple)
        self.assertEqual(len(value), 3)
        self.assertTrue(all(type(word) is float for word in value))
        self.assertTrue(0 <= value[0] <= 360)
        self.assertTrue(-90 <= value[1] <= 90)


    def test_engine_identity_config_independence_and_closed_error(self):
        identity = backend.ephe.data_identity()
        args = (2451545, 0, (12.5, 41.9, 0), 0, 0, (270, 10, 1))
        expected = backend.ephe.azalt(*args)
        with backend.ephemeris_session(
            zodiac_type="Sidereal",
            sidereal_mode="LAHIRI",
            perspective_type="Heliocentric",
        ):
            self.assertEqual(backend.ephe.azalt(*args), expected)
        self.assertEqual(backend.ephe.data_identity(), identity)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.azalt(*args)
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.azalt(*args), expected)



if __name__ == "__main__":
    unittest.main()
