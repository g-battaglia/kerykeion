"""Public coverage metadata retains mapping and field/contains projections.

The selected SDK exposes coverage fields and an inclusive contains operation;
its public facade must not lose those views while projecting a dictionary.
Values stay in memory. No private facade constructor/helper is exercised.
"""
import inspect
import math
import unittest

from kerykeion.ephemeris_backend import backend
from compatibility_paths import real_backend, select_real_backend
from failures import assert_raises_public

FIELDS = {"precision_class", "jd_start", "jd_end", "reviewed"}


class PublicNativeCoverageContractTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        backend.ephe.reopen()

    def coverage(self):
        """Keep unsupported Swiss behavior explicit rather than skipping a test."""
        if real_backend() == "swisseph":
            selected = backend.ephe.selected_backend
            assert_raises_public(AttributeError, lambda: backend.ephe.get_body_coverage(0, 2451545.0))
            self.assertEqual(backend.ephe.selected_backend, selected)
            return None
        value = backend.ephe.get_body_coverage(0, 2451545.0)
        self.assertIsNotNone(value)
        return value

    def test_declared_metadata_fields_keep_mapping_and_attribute_views(self):
        self.assertEqual(tuple(inspect.signature(backend.ephe.get_body_coverage).parameters),
                         ("body_id", "julian_day"))
        value = self.coverage()
        if value is None:
            return
        self.assertIsInstance(value, dict)
        self.assertEqual(set(value), FIELDS)
        self.assertIs(type(value["precision_class"]), str)
        self.assertIs(type(value["reviewed"]), bool)
        for name in FIELDS:
            self.assertEqual(getattr(value, name), value[name])
        with self.assertRaises(AttributeError):
            getattr(value, "absent_coverage_field")
        with self.assertRaises(KeyError):
            value["absent_coverage_field"]

    def test_contains_is_inclusive_and_observes_mutated_valid_metadata(self):
        value = self.coverage()
        if value is None:
            return
        start, end = value["jd_start"], value["jd_end"]
        self.assertTrue(value.contains(start))
        self.assertTrue(value.contains(end))
        self.assertFalse(value.contains(math.nextafter(start, -math.inf)))
        self.assertFalse(value.contains(math.nextafter(end, math.inf)))
        self.assertFalse(value.contains(math.nan))
        value["precision_class"] = "caller-metadata"
        self.assertEqual(value.precision_class, "caller-metadata")
        value["jd_end"] = math.nextafter(end, math.inf)
        self.assertTrue(value.contains(value["jd_end"]))
        # This mutates only the returned public projection, not the owner data.
        fresh = backend.ephe.get_body_coverage(0, 2451545.0)
        self.assertEqual(fresh["jd_end"], end)
        self.assertNotEqual(fresh["precision_class"], "caller-metadata")

    def test_coverage_owner_closed_error_and_reopen_are_explicit(self):
        expected = self.coverage()
        backend.ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.get_body_coverage(0, 2451545.0)
        backend.ephe.reopen()
        if expected is not None:
            self.assertEqual(backend.ephe.get_body_coverage(0, 2451545.0), expected)
        else:
            self.coverage()

    def test_invalid_operands_raise_value_error(self):
        for body in (True, "0"):
            with self.subTest(body=body):
                assert_raises_public(ValueError, lambda: backend.ephe.get_body_coverage(body, 2451545.0))
        for day in (True, "date", math.inf):
            with self.subTest(day=day):
                assert_raises_public(ValueError, lambda: backend.ephe.get_body_coverage(0, day))


if __name__ == "__main__":
    unittest.main()
