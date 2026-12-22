"""Raw phenomena tuple, flags and selected native source transport."""

import importlib.abc
import inspect
import math
import sys
import unittest
from unittest.mock import patch

from compatibility_paths import LEB_FILE as DATA, real_backend
from phenomena_sdk_support import assert_native_phenomena


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion import PlanetaryPhenomenaFactory  # noqa: E402



class PublicPhenoUtTests(unittest.TestCase):
    def setUp(self):
        backend.ephe.select_leb(str(DATA))

    def tearDown(self):
        if real_backend() == "swisseph":
            backend.ephe.select_analytical()
        else:
            backend.ephe.select_leb(str(DATA))

    def test_source_signature_defaults_and_all_twenty_words(self):
        signature = inspect.signature(backend.ephe.pheno_ut)
        self.assertEqual(list(signature.parameters), ["tjdut", "planet", "flags"])
        self.assertEqual(signature.parameters["flags"].default, 2)
        for body in (0, 1, 4):
            result = backend.ephe.pheno_ut(2451545.0, body)
            self.assertIs(type(result), tuple)
            self.assertEqual(len(result), 20)
            self.assertTrue(all(type(word) is float for word in result))

    def test_raw_flag_transport_and_native_error_identity(self):
        assert_native_phenomena(
            self, backend.ephe, backend.Error, "pheno_ut", ("libephemeris",),
            [(2451545., 4, 18), (2451545., 9999, 2)],
        )

    def test_owner_source_and_lifecycle_are_retained(self):
        identity = backend.ephe.data_identity()
        result = backend.ephe.pheno_ut(2451545, 4)
        self.assertEqual(backend.ephe.data_identity(), identity)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.pheno_ut(2451545, 4)
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.pheno_ut(2451545, 4), result)

    def test_factory_uses_patchable_raw_entry_and_source_session_flags(self):
        marker = (10.0, .75, 15.0, .5, -4.0) + (0.0,) * 15
        with patch.object(backend.ephe, "pheno_ut", return_value=marker, create=True) as raw:
            with patch.object(backend.ephe, "phenomena", side_effect=AssertionError("old dict")):
                result = PlanetaryPhenomenaFactory.from_julian_day(2451545.0, planets=["Moon"])
        raw.assert_called_once_with(2451545.0, 1, 258)
        self.assertEqual(result.phenomena[0].phase, .75)
        self.assertEqual(result.phenomena[0].elongation, 15.0)

    def test_moon_parallax_and_native_top_composition_are_preserved(self):
        self.assertGreater(backend.ephe.pheno_ut(2451545, 1)[5], 0.0)
        with backend.ephemeris_session(perspective_type="Topocentric", topo=(12.5, 41.9, 100)):
            top = backend.ephe.pheno_ut(2451545, 1, 32770)
        self.assertEqual(len(top), 20)
        self.assertGreater(top[5], 0.0)
        assert_native_phenomena(
            self, backend.ephe, backend.Error, "pheno_ut", ("libephemeris",),
            [(2451545., 1, 32770), (2451545., 1, 2)],
        )

    def test_source_inert_frame_flags_and_actual_correction_refusal(self):
        plain = backend.ephe.pheno_ut(2451545, 4)
        for flags in (66, 16386, 65538, 2050, 4098, 8194):
            self.assertEqual(backend.ephe.pheno_ut(2451545, 4, flags), plain)
        assert_native_phenomena(
            self, backend.ephe, backend.Error, "pheno_ut", ("libephemeris",),
            [(2451545., 4, flags) for flags in (2, 514, 1026)],
        )
        for flags in (514, 1026):
            self.assertNotEqual(backend.ephe.pheno_ut(2451545, 4, flags), plain)

    def test_point_nan_slots_and_active_user_parameters_use_native_transport(self):
        for body in (21, 22):
            result = backend.ephe.pheno_ut(2451545, body)
            self.assertTrue(math.isnan(result[0]) and math.isnan(result[1]))
            self.assertGreater(result[2], 0.0)
            self.assertEqual(result[3:], (0.0,) * 17)
        assert_native_phenomena(
            self, backend.ephe, backend.Error, "pheno_ut", ("libephemeris",),
            [(2451545., body, 2) for body in (21, 22)],
        )
        assert_native_phenomena(
            self, backend.ephe, backend.Error, "pheno_ut", ("libephemeris",),
            [(2460111.0208333335, 1, 65538)], user_mode=(2451545., 24.),
        )

    def test_explicit_analytical_observer_and_inert_chart_perspective(self):
        backend.ephe.select_analytical()
        plain = backend.ephe.pheno_ut(2451545, 1)
        with backend.ephemeris_session(perspective_type="Topocentric", topo=(12.5, 41.9, 100)):
            self.assertEqual(backend.ephe.pheno_ut(2451545, 1), plain)
            top = backend.ephe.pheno_ut(2451545, 1, 32770)
        self.assertEqual(len(top), 20)
        self.assertNotEqual(top[3], plain[3])
        with self.assertRaises(backend.Error) as caught:
            backend.ephe.pheno_ut(2451545, 1, 32770)
        self.assertEqual(
            str(caught.exception),
            "swisseph.pheno_ut: geographic position has not been set",
        )
        self.assertEqual(vars(caught.exception), {})
        self.assertEqual(backend.ephe.pheno_ut(2451545, 1), plain)


if __name__ == "__main__":
    unittest.main()
