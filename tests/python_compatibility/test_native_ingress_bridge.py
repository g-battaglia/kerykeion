"""Public typed ingress callbacks, canonical outputs and error cleanup.

Synthetic callbacks test application effects only. The normal path is checked
separately against direct consumed Swiss calls, without saving position vectors.
"""

import sys
import unittest
from pathlib import Path
from unittest.mock import patch

from compatibility_paths import select_real_backend

from kerykeion import SignIngressFactory, _native
from kerykeion.ephemeris_backend import backend
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.sign_ingresses import factory

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from tools.rust_core.differential import SyntheticEphe

START, END = 2451544.5, 2451550.5


class NativeIngressBridgeTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        select_real_backend(backend.ephe)

    def search(self, **kwargs):
        return SignIngressFactory.from_julian_day(
            START, END, planets=["Mercury"], **kwargs
        )

    def test_all_four_native_routes_are_required(self):
        for public, native, args in (
            ("from_julian_day", "sign_ingresses_from_julian_day", (START, END)),
            (
                "sign_periods_from_julian_day",
                "sign_periods_from_julian_day",
                (START, END),
            ),
            (
                "from_iso_range",
                "sign_ingresses_from_iso_range",
                ("2000-01-01", "2000-01-06"),
            ),
            (
                "sign_periods_from_iso_range",
                "sign_periods_from_iso_range",
                ("2000-01-01", "2000-01-06"),
            ),
        ):
            error = RuntimeError("native route disabled")
            with (
                self.subTest(public=public),
                patch.object(_native, native, side_effect=error),
            ):
                with self.assertRaises(RuntimeError) as raised:
                    getattr(SignIngressFactory, public)(*args, planets=[])
                self.assertIs(raised.exception, error)

    def test_all_exception_callback_types_keep_cause_and_notes(self):
        for error in (
            ValueError("callback"),
            KeyError("key"),
            _native.NativeCalculationError("native"),
        ):
            error.add_note("caller note")
            with (
                self.subTest(error=type(error)),
                patch.object(factory.ephe, "calc_ut", side_effect=error),
            ):
                with self.assertRaises(KerykeionException) as raised:
                    self.search()
                self.assertIs(raised.exception.__cause__, error)
                self.assertIs(raised.exception.__context__, error)
                self.assertTrue(raised.exception.__suppress_context__)
                self.assertEqual(error.__notes__, ["caller note"])
                self.assertIn(str(error), str(raised.exception))

    def test_base_exception_is_not_wrapped_and_cleans_session(self):
        error = KeyboardInterrupt("cancel")
        with (
            patch.object(factory.ephe, "calc_ut", side_effect=error),
            self.assertRaises(KeyboardInterrupt) as raised,
        ):
            self.search()
        self.assertIs(raised.exception, error)
        provider = SyntheticEphe(factory.ephe, {})
        with patch.object(factory.ephe, "calc_ut", provider.calc_ut), patch.object(backend.ephe, "revjul", provider.revjul):
            self.assertEqual(len(self.search().ingresses), 3)

    def test_ordinary_application_error_does_not_suppress_context(self):
        with self.assertRaises(KerykeionException) as raised:
            self.search(zodiac_type="invalid")
        self.assertIsNone(raised.exception.__cause__)
        self.assertIsNone(raised.exception.__context__)
        self.assertFalse(raised.exception.__suppress_context__)

    def test_reentrant_search_refuses_and_cleans_outer_session(self):
        error = None

        def callback(*args):
            nonlocal error
            try:
                self.search()
            except RuntimeError as caught:
                error = caught
                raise

        with (
            patch.object(factory.ephe, "calc_ut", callback),
            self.assertRaises(KerykeionException) as raised,
        ):
            self.search()
        self.assertIs(raised.exception.__cause__, error)
        self.assertIn("Nested", str(error))
        provider = SyntheticEphe(factory.ephe, {})
        with patch.object(factory.ephe, "calc_ut", provider.calc_ut), patch.object(backend.ephe, "revjul", provider.revjul):
            self.assertEqual(len(self.search().ingresses), 3)

    def test_callback_reentry_into_native_metadata_needs_no_borrow(self):
        provider = SyntheticEphe(factory.ephe, {})

        def callback(*args):
            self.assertEqual(backend.ephe.get_planet_name(2), "Mercury")
            return provider.calc_ut(*args)

        with (
            patch.object(factory.ephe, "calc_ut", callback),
            patch.object(backend.ephe, "revjul", provider.revjul),
        ):
            self.assertEqual(len(self.search().ingresses), 3)

    def test_calendar_callback_errors_are_raw(self):
        provider = SyntheticEphe(factory.ephe, {})
        error = ValueError("calendar failure")
        with (
            patch.object(factory.ephe, "calc_ut", provider.calc_ut),
            patch.object(backend.ephe, "revjul", side_effect=error),
            self.assertRaises(ValueError) as raised,
        ):
            self.search()
        self.assertIs(raised.exception, error)

    def test_model_classes_and_mutability(self):
        provider = SyntheticEphe(factory.ephe, {})
        with (
            patch.object(factory.ephe, "calc_ut", provider.calc_ut),
            patch.object(backend.ephe, "revjul", provider.revjul),
        ):
            result = self.search()
            periods = SignIngressFactory.sign_periods_from_julian_day(
                START, END, planets=["Mercury"]
            )
        self.assertIs(type(result.ingresses[0]), factory.IngressModel)
        self.assertIs(type(periods.periods[0]), factory.SignPeriodModel)
        result.ingresses[0].sign = "edited"
        self.assertEqual(result.ingresses[0].sign, "edited")


if __name__ == '__main__':
    unittest.main()
