"""Raw geometric/event Gauquelin boundary, observer and source ownership."""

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
from kerykeion import AstrologicalSubjectFactory  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402



class PublicGauquelinTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_swiss()
        backend.ephe.set_ephe_path(SWISS_DIR)

    def tearDown(self):
        backend.ephe.select_analytical()

    def test_source_signature_defaults_and_fractional_sector(self):
        signature = inspect.signature(backend.ephe.gauquelin_sector)
        self.assertEqual(list(signature.parameters),
                         ["tjdut", "body", "method", "geopos", "atpress", "attemp", "flags"])
        self.assertEqual([signature.parameters[key].default for key in ("atpress", "attemp", "flags")],
                         [0.0, 0.0, 32770])
        for method in range(6):
            value = backend.ephe.gauquelin_sector(2451545.0, 0, method, (12.5, 41.9, 0))
            self.assertIs(type(value), float)
            self.assertTrue(1 <= value < 37)

    def test_all_methods_and_fixed_star_names_use_selected_native_owner(self):
        for body in (1, 4, "Sirius"):
            for method in range(6):
                value = backend.ephe.gauquelin_sector(2460111.0208333335, body, method,
                                                      (-70, -33, 1200), 900, -5)
                self.assertTrue(1 <= value < 37)


    def test_owner_config_lifecycle_and_source_identity_are_retained(self):
        args = (2451545, 0, 3, (12.5, 41.9, 1200))
        identity = backend.ephe.data_identity()
        value = backend.ephe.gauquelin_sector(*args)
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI",
                                      perspective_type="Topocentric", topo=(80, -20, 100)):
            self.assertEqual(backend.ephe.gauquelin_sector(*args), value)
        self.assertEqual(backend.ephe.data_identity(), identity)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.gauquelin_sector(*args)
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.gauquelin_sector(*args), value)

    def test_geopos_unpack_and_absent_event_errors_do_not_substitute_geometry(self):
        for geopos in ((), (12.5, 41.9)):
            with self.assertRaises(ValueError):
                backend.ephe.gauquelin_sector(2451545, 0, 0, geopos)
        with self.assertRaises(_native.NativeCalculationError):
            backend.ephe.gauquelin_sector(2451545, "missing_star_unsupported", 0, (12.5, 41.9, 0))
        for method in range(2, 6):
            with self.assertRaises(_native.NativeCalculationError):
                backend.ephe.gauquelin_sector(2451545, 0, method, (12.5, 89, 0))

    def test_analytical_default_installs_its_explicit_geographic_observer(self):
        backend.ephe.select_analytical()
        identity = backend.ephe.data_identity()
        for method in range(6):
            value = backend.ephe.gauquelin_sector(2451545, 1, method, (12.5, 41.9, 1200))
            self.assertTrue(1 <= value < 37)
        self.assertEqual(backend.ephe.data_identity(), identity)

    def test_minor_events_require_a_channel_in_the_selected_leb_image(self):
        backend.ephe.select_leb(str(DATA))
        identity = backend.ephe.data_identity()
        for body in (17, 10001):
            self.assertIsNone(backend.ephe.get_body_coverage(body, 2451545.0))
            for method in range(2, 6):
                with self.assertRaises(_native.NativeCalculationError) as caught:
                    backend.ephe.gauquelin_sector(2451545, body, method, (12.5, 41.9, 0))
                self.assertIn("LebBodyNotFound", str(caught.exception))
        self.assertEqual(backend.ephe.data_identity(), identity)

        backend.ephe.select_leb_directory(DATA.parent, "base")
        self.assertIsNotNone(backend.ephe.get_body_coverage(17, 2451545.0))
        for method in range(2, 6):
            sector = backend.ephe.gauquelin_sector(2451545, 17, method, (12.5, 41.9, 0))
            self.assertTrue(1 <= sector < 37)
            with self.assertRaises(_native.NativeCalculationError) as caught:
                backend.ephe.gauquelin_sector(2451545, 10001, method, (12.5, 41.9, 0))
            self.assertIn("LebBodyNotFound { body_id: 10001 }", str(caught.exception))

    def test_subject_sector_matches_source_raw_topocentric_default(self):
        subject = AstrologicalSubjectFactory.from_birth_data(
            name="Gauquelin default", year=2000, month=1, day=1, hour=12, minute=0,
            lng=12.5, lat=41.9, altitude=1200, tz_str="Etc/UTC", online=False,
            active_points=["Sun", "Moon"], calculate_gauquelin=True,
        )
        expected = backend.ephe.gauquelin_sector(subject.julian_day, 1, 0, (12.5, 41.9, 1200))
        self.assertEqual(subject.moon.gauquelin_sector, round(expected, 4))


if __name__ == "__main__":
    unittest.main()
