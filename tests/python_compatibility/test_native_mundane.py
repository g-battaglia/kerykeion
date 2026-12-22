"""Typed public Mundane routes and canonical frozen event construction."""

import dataclasses
import unittest
from unittest.mock import patch

from kerykeion import MundaneAspectFactory, _native
from kerykeion.mundane_aspects.factory import MundaneAspectModel, MundaneAspectsCollectionModel
from kerykeion.mundane_aspects.utils import MundaneAspectEvent, scan_mundane_aspects


class NativeMundane(unittest.TestCase):
    def test_public_routes_call_distinct_typed_entries(self):
        for name, args in [("from_iso_range", ("2000-01-01", "2000-02-01")),
                           ("from_julian_day", (2451544.5, 2451575.5))]:
            marker = object()
            with self.subTest(name=name), patch.object(_native, "mundane_" + name, return_value=marker) as call:
                self.assertIs(getattr(MundaneAspectFactory, name)(*args), marker)
                call.assert_called_once_with(
                    start=args[0], end=args[1], points=None, aspects=None, zodiac="Tropical", mode=None,
                    event_class=MundaneAspectModel, collection_class=MundaneAspectsCollectionModel,
                )
        marker = object()
        bodies = [("Moon", 1), ("Sun", 0)]
        aspects = [("conjunction", 0.0)]
        with patch.object(_native, "mundane_scan", return_value=marker) as call:
            self.assertIs(scan_mundane_aspects(1.0, 2.0, bodies, aspects, 258), marker)
            call.assert_called_once_with(start=1.0, end=2.0, bodies=bodies, aspects=aspects,
                                         flags=258, event_class=MundaneAspectEvent)

    def test_canonical_frozen_event_fields_and_hash(self):
        event = MundaneAspectEvent("Moon", "Sun", "conjunction", 0.0, 2451544.5)
        self.assertEqual([field.name for field in dataclasses.fields(event)],
                         ["point_a", "point_b", "aspect", "degrees", "julian_day"])
        self.assertEqual(event, MundaneAspectEvent("Moon", "Sun", "conjunction", 0.0, 2451544.5))
        self.assertEqual(hash(event), hash(MundaneAspectEvent("Moon", "Sun", "conjunction", 0.0, 2451544.5)))
        with self.assertRaises(dataclasses.FrozenInstanceError):
            event.point_a = "changed"


if __name__ == "__main__":
    unittest.main()
