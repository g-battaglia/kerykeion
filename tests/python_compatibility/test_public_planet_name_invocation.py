"""Selected body-name invocation keeps original operands and native metadata."""

import importlib.abc
import inspect
from compatibility_paths import LEB_FILE as DATA
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(fullname)


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend



class PublicPlanetNameInvocationTests(unittest.TestCase):
    def tearDown(self):
        backend.ephe.reopen()

    def test_leb_free_binding_preserves_original_hash_failure(self):
        backend.ephe.select_leb(str(DATA))
        self.assertEqual(
            list(inspect.signature(backend.ephe.get_planet_name).parameters), ["planet"]
        )
        with self.assertRaises(TypeError) as caught:
            backend.ephe.get_planet_name()
        self.assertEqual(
            str(caught.exception),
            "get_planet_name() missing 1 required positional argument: 'planet'",
        )
        with self.assertRaises(TypeError) as caught:
            backend.ephe.get_planet_name(planet=0, bad=1)
        self.assertEqual(
            str(caught.exception),
            "get_planet_name() got an unexpected keyword argument 'bad'",
        )
        marker = RuntimeError("original index failure")

        class IndexFailure:
            def __index__(self):
                raise marker

        with self.assertRaises(RuntimeError) as caught:
            backend.ephe.get_planet_name(planet=IndexFailure())
        self.assertIs(caught.exception, marker)
        self.assertEqual(marker.__notes__, ["while processing 'planet'"])

    def test_swiss_binding_precedes_original_index_and_closed_native_body(self):
        backend.ephe.select_analytical()
        with self.assertRaises(TypeError) as caught:
            backend.ephe.get_planet_name(bad=None)
        self.assertEqual(
            str(caught.exception), "function missing required argument 'planet' (pos 1)"
        )
        with self.assertRaises(TypeError) as caught:
            backend.ephe.get_planet_name(planet=None, bad=1)
        self.assertEqual(
            str(caught.exception), "function takes at most 1 keyword argument (2 given)"
        )
        marker = RuntimeError("original index failure")

        class IndexFailure:
            def __index__(self):
                raise marker

        with self.assertRaises(RuntimeError) as caught:
            backend.ephe.get_planet_name(planet=IndexFailure())
        self.assertIs(caught.exception, marker)
        backend.ephe.close()
        self.assertEqual(backend.ephe.get_planet_name(planet=0), "Sun")
        self.assertTrue(backend.ephe.is_closed)
        backend.ephe.reopen()


if __name__ == "__main__":
    unittest.main()
