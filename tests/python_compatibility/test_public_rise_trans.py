"""Raw event selectors, native status/time arrays and observer ownership."""

import importlib.abc
import inspect
import sys
import unittest

from compatibility_paths import LEB_FILE as DATA, SWISS_DIR


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402



class PublicRiseTransTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_swiss()
        backend.ephe.set_ephe_path(SWISS_DIR)

    def tearDown(self):
        backend.ephe.select_analytical()

    def test_source_signature_defaults_and_complete_native_time_tuple(self):
        signature = inspect.signature(backend.ephe.rise_trans)
        self.assertEqual(list(signature.parameters),
                         ["tjdut", "body", "rsmi", "geopos", "atpress", "attemp", "flags"])
        self.assertEqual([signature.parameters[key].default for key in ("atpress", "attemp", "flags")],
                         [0.0, 0.0, 2])
        for rsmi in (1, 2, 4, 8):
            value = backend.ephe.rise_trans(2451545, 0, rsmi, (12.5, 41.9, 0))
            self.assertIs(type(value), tuple)
            self.assertEqual(len(value), 2)
            self.assertEqual(value[0], 0)
            self.assertIs(type(value[1]), tuple)
            self.assertEqual(len(value[1]), 10)
            self.assertTrue(all(type(word) is float for word in value[1]))
            self.assertGreater(value[1][0], 2451545)


    def test_explicit_observer_and_lifecycle_are_independent_of_chart_frame(self):
        args = (2451545, 1, 1 | 512, (12.5, 41.9, 1200))
        value = backend.ephe.rise_trans(*args)
        identity = backend.ephe.data_identity()
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI",
                                      perspective_type="Topocentric", topo=(80, -20, 100)):
            self.assertEqual(backend.ephe.rise_trans(*args), value)
        self.assertEqual(backend.ephe.data_identity(), identity)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.rise_trans(*args)
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.rise_trans(*args), value)

    def test_absent_event_retains_native_status_and_stars_have_real_events(self):
        value = backend.ephe.rise_trans(2451545, 0, 1, (12.5, 89, 0))
        self.assertEqual(value[0], -2)
        self.assertEqual(len(value[1]), 10)
        self.assertEqual(value[1][0], 0.0)
        value = backend.ephe.rise_trans(2451545, "Sirius", 1, (12.5, 41.9, 0))
        self.assertEqual(value[0], 0)
        self.assertGreater(value[1][0], 2451545)


    def test_minor_rise_and_transit_require_the_selected_leb_channel(self):
        backend.ephe.select_leb(str(DATA))
        identity = backend.ephe.data_identity()
        for body in (17, 10001):
            for rsmi in (1, 2, 4, 8):
                with self.assertRaises(_native.NativeCalculationError) as caught:
                    backend.ephe.rise_trans(2451545, body, rsmi, (12.5, 41.9, 0))
                self.assertIn("LebBodyNotFound", str(caught.exception))
        self.assertEqual(backend.ephe.data_identity(), identity)
        backend.ephe.select_leb_directory(DATA.parent, "base")
        for rsmi in (1, 2, 4, 8):
            value = backend.ephe.rise_trans(2451545, 17, rsmi, (12.5, 41.9, 0))
            self.assertEqual(value[0], 0)
            self.assertGreater(value[1][0], 2451545)
            with self.assertRaises(_native.NativeCalculationError) as caught:
                backend.ephe.rise_trans(2451545, 10001, rsmi, (12.5, 41.9, 0))
            self.assertIn("LebBodyNotFound { body_id: 10001 }", str(caught.exception))


if __name__ == "__main__":
    unittest.main()
