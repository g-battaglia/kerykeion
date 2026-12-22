"""Typed public star discovery: provider callbacks and canonical projection."""
import unittest
from unittest.mock import patch

from kerykeion import AstrologicalSubjectFactory, _native
from kerykeion.ephemeris_backend import backend
from kerykeion.fixed_stars.catalog import FixedStarCatalog
from kerykeion.fixed_stars.factory import FixedStarDiscoveryFactory


class NativeStarDiscovery(unittest.TestCase):
    def subject(self):
        return AstrologicalSubjectFactory.from_birth_data(
            name="Synthetic discovery", year=2026, month=6, day=4,
            hour=12, minute=0, lat=41.9, lng=12.5,
            tz_str="Europe/Rome", online=False, active_points=["Sun"])

    def test_public_entry_is_a_typed_native_delegate(self):
        marker = object()
        with patch.object(_native, "fixed_star_discovery", return_value=marker):
            self.assertIs(FixedStarDiscoveryFactory.find_prominent_stars(object()), marker)

    def test_complete_synthetic_catalog_scan_is_native_and_nonempty(self):
        subject = self.subject()
        catalog = FixedStarCatalog.list_all()
        calls = []
        def provider(name, jd, flags):
            calls.append((name, jd, flags))
            return ((subject.sun.abs_pos, 2.0, 1.0, 0.01), name, flags)
        with patch.object(backend.ephe, "fixstar_ut", side_effect=provider):
            result = FixedStarDiscoveryFactory.find_prominent_stars(subject, 1.0)
        names = list(dict.fromkeys(entry.name for entry in catalog))
        self.assertEqual(len(result), len(names))
        self.assertEqual([call[0] for call in calls], [name for name in names for _ in range(2)])
        self.assertTrue(all(call[2] == (258 if index % 2 == 0 else 2306)
                            for index, call in enumerate(calls)))
        expected = sorted({entry.name: entry for entry in catalog}.values(),
                          key=lambda entry: 99 if entry.magnitude is None else entry.magnitude)
        self.assertEqual([point.name for point in result], [entry.name for entry in expected])
        for point, entry in zip(result, expected):
            self.assertEqual(point.magnitude, entry.magnitude)
            self.assertIsNone(point.source)
            self.assertIsNone(point.precision_class)
            self.assertIsNone(point.ecliptic_latitude)
            self.assertEqual(point.latitude, 2.0)
            self.assertEqual(point.declination, 2.0)
            self.assertEqual(point.near_point, "Sun")

    def test_outside_orb_never_reads_equatorial_positions(self):
        subject = self.subject()
        calls = []
        def provider(name, jd, flags):
            calls.append(flags)
            return (((subject.sun.abs_pos + 180.0) % 360.0,), name, flags)
        with patch.object(backend.ephe, "fixstar_ut", side_effect=provider):
            self.assertEqual(FixedStarDiscoveryFactory.find_prominent_stars(subject, 0.0), [])
        self.assertEqual(calls, [258] * len({entry.name for entry in FixedStarCatalog.list_all()}))

    def test_base_exception_from_documented_provider_is_not_swallowed(self):
        subject = self.subject()
        marker = KeyboardInterrupt("caller interruption")
        with patch.object(backend.ephe, "fixstar_ut", side_effect=marker):
            with self.assertRaises(KeyboardInterrupt) as caught:
                FixedStarDiscoveryFactory.find_prominent_stars(subject, 1.0)
        self.assertIs(caught.exception, marker)


if __name__ == "__main__":
    unittest.main()
