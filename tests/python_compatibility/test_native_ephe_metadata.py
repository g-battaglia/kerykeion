"""Read-only public ephemeris metadata and lifecycle."""

import inspect
import os
import unittest
from unittest.mock import patch

from compatibility_paths import real_backend, select_real_backend
from failures import expect_public_failure
from kerykeion.ephemeris_backend import backend


class NativeEpheMetadataTests(unittest.TestCase):
    """Public reads share the selected native owner and preserve lifecycle."""

    def setUp(self):
        select_real_backend(backend.ephe)
        backend.ephe.set_ephe_path(backend.EPHE_DATA_PATH)

    def tearDown(self):
        select_real_backend(backend.ephe)
        backend.ephe.set_ephe_path(backend.EPHE_DATA_PATH)

    def test_metadata_methods_expose_typed_signatures_and_docs(self):
        for name, parameters in (
            ("get_precision_tier", "()"),
            ("data_identity", "()"),
            ("get_body_coverage", "(body_id, julian_day)"),
        ):
            with self.subTest(name=name):
                operation = getattr(backend.ephe, name)
                self.assertEqual(str(inspect.signature(operation)), parameters)
                self.assertTrue(operation.__doc__.strip())

    def test_selection_and_closed_metadata_need_no_live_calculation(self):
        selection = "swiss" if real_backend() == "swisseph" else "leb"
        self.assertEqual(backend.ephe.selected_backend, selection)
        self.assertIs(backend.ephe.is_closed, False)
        backend.ephe.close()
        self.assertEqual(backend.ephe.selected_backend, selection)
        self.assertIs(backend.ephe.is_closed, True)
        backend.ephe.reopen()
        self.assertIs(backend.ephe.is_closed, False)
        if selection == "swiss":
            backend.ephe.select_analytical()
            self.assertEqual(backend.ephe.selected_backend, "analytical")
            self.assertIs(backend.ephe.is_closed, False)

    def test_effective_path_reads_public_default_or_retained_override(self):
        backend.ephe.set_ephe_path(None)
        with patch.object(backend, "EPHE_DATA_PATH", "/synthetic/public-default"):
            self.assertEqual(backend.ephe.ephe_path, "/synthetic/public-default")
            backend.ephe.set_ephe_path("/synthetic/explicit-path")
            self.assertEqual(backend.ephe.ephe_path, "/synthetic/explicit-path")
            backend.ephe.close()
            self.assertEqual(backend.ephe.ephe_path, "/synthetic/explicit-path")
            backend.ephe.set_ephe_path(None)
            self.assertTrue(backend.ephe.is_closed)
            self.assertEqual(backend.ephe.ephe_path, "/synthetic/public-default")
            with self.assertRaises(backend.EpheSessionClosedError):
                backend.ephe.data_identity()
            backend.ephe.reopen()
            self.assertEqual(backend.ephe.ephe_path, "/synthetic/public-default")

    def test_identity_is_the_actual_selected_service_and_a_detached_mapping(self):
        selections = (backend.ephe.select_swiss, backend.ephe.select_analytical)
        if real_backend() == "libephemeris":
            selections = (backend.ephe.reopen,)
        for select in selections:
            with self.subTest(selection=select.__name__):
                select()
                identity = backend.ephe.data_identity()
                self.assertEqual(list(identity), ["engine", "source", "data_path",
                                                 "source_is_requested", "requested_source",
                                                 "requested_data_path"])
                self.assertEqual(identity["engine"], "libephemeris" if real_backend() == "libephemeris" else "swiss")
                self.assertIsInstance(identity["source"], str)
                self.assertIs(type(identity["source_is_requested"]), bool)
                if backend.ephe.selected_backend == "analytical":
                    self.assertEqual(identity["source"], "other")
                    self.assertEqual(identity["requested_source"], "analytical")
                    self.assertIs(identity["source_is_requested"], False)
                before = dict(identity)
                identity["source"] = "caller-owned-edit"
                self.assertEqual(backend.ephe.data_identity(), before)

    def test_absent_optional_capabilities_refuse_without_fabricated_metadata(self):
        if real_backend() == "libephemeris":
            if image := os.environ.get("KERYKEION_TEST_METADATA_BASE_LEB"):
                backend.ephe.select_leb(image)
            self.assertEqual(backend.ephe.get_calc_mode(), "leb")
            self.assertEqual(backend.ephe.get_network_policy(), "sealed")
            self.assertEqual(backend.ephe.get_precision_tier(), "base")
            self.assertIsNotNone(backend.ephe.get_leb_inventory())
            self.assertIsNotNone(backend.ephe.get_body_coverage(0, 2451545.0))
            return
        for select in (backend.ephe.select_swiss, backend.ephe.select_analytical):
            select()
            with self.subTest(selection=backend.ephe.selected_backend):
                for operation in (backend.ephe.get_calc_mode, backend.ephe.get_network_policy,
                                  backend.ephe.get_precision_tier, backend.ephe.get_leb_inventory):
                    with self.assertRaises(AttributeError):
                        operation()
                with expect_public_failure(self, AttributeError):
                    backend.ephe.get_body_coverage(0, 2451545.0)
                self.assertIs(backend.ephe.is_closed, False)

    def test_closed_owner_refuses_before_optional_capability_check(self):
        backend.ephe.close()
        for operation in (backend.ephe.data_identity, backend.ephe.get_calc_mode,
                          backend.ephe.get_network_policy, backend.ephe.get_precision_tier,
                          backend.ephe.get_leb_inventory):
            with self.subTest(operation=operation.__name__):
                with self.assertRaises(backend.EpheSessionClosedError) as error:
                    operation()
                self.assertEqual(str(error.exception),
                                 "The shared ephemeris handle is closed; call ephe.reopen() before calculating again.")
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.get_body_coverage(0, 2451545.0)

    def test_coverage_declared_type_errors_precede_closed_state(self):
        backend.ephe.close()
        for body in (True, "0", 0.0, None):
            with self.subTest(body=body):
                with self.assertRaises(ValueError) as error:
                    backend.ephe.get_body_coverage(body, 2451545.0)
                self.assertEqual(str(error.exception),
                                 f"body_id must be a native backend body id int, got {body!r}.")
        for day in (True, "2451545.0", None, float("nan"), float("inf")):
            with self.subTest(day=day):
                with self.assertRaises(ValueError) as error:
                    backend.ephe.get_body_coverage(0, day)
                self.assertEqual(str(error.exception),
                                 f"julian_day must be a finite Julian Day number, got {day!r}.")

    def test_metadata_does_not_end_or_rewrite_an_active_chart_context(self):
        with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
            before = backend.ephe.current_config
            backend.ephe.data_identity()
            if real_backend() == "swisseph":
                with self.assertRaises(AttributeError):
                    backend.ephe.get_calc_mode()
            else:
                self.assertEqual(backend.ephe.get_calc_mode(), "leb")
            self.assertEqual(backend.ephe.current_config, before)
        self.assertIsNone(backend.ephe.current_config)

    def test_cache_release_is_an_actual_optional_channel_with_closed_guard_first(self):
        before = backend.ephe.data_identity()
        if real_backend() == "swisseph":
            with self.assertRaises(AttributeError) as error:
                backend.ephe.release_data_cache()
            self.assertTrue(str(error.exception))
        else:
            self.assertIsNone(backend.ephe.release_data_cache())
        self.assertEqual(backend.ephe.data_identity(), before)
        self.assertIs(backend.ephe.is_closed, False)
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.release_data_cache()
        self.assertIs(backend.ephe.is_closed, True)


if __name__ == "__main__":
    unittest.main()
