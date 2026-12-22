"""Typed public VOC routes and canonical result declarations."""

import dataclasses
import unittest
from datetime import datetime, timezone
from unittest.mock import patch

from kerykeion import VoidOfCourseMoonFactory, _native
from kerykeion.void_of_course_moon import utils


class NativeVoidOfCourseTests(unittest.TestCase):
    def test_public_factory_routes_are_typed(self):
        marker = object()
        with patch.object(_native, "voc_from_datetime", return_value=marker) as call:
            self.assertIs(VoidOfCourseMoonFactory.from_datetime(2000, 1, 3, 12, tz_str="UTC"), marker)
            call.assert_called_once_with(year=2000, month=1, day=3, hour=12, minute=0, zone="UTC", zodiac="Tropical",
                                         mode=None, bodies=utils.VOC_BODIES, aspects=utils.PTOLEMAIC_ASPECTS)
        with patch.object(_native, "voc_from_iso_range", return_value=marker) as call:
            self.assertIs(VoidOfCourseMoonFactory.from_iso_range("2000-01-01", "2000-02-01"), marker)
            call.assert_called_once_with(start="2000-01-01", end="2000-02-01", zodiac="Tropical", mode=None,
                                         bodies=utils.VOC_BODIES, aspects=utils.PTOLEMAIC_ASPECTS)

    def test_public_raw_routes_pass_explicit_settings_and_classes(self):
        marker = object()
        moment = datetime(2000, 1, 3, tzinfo=timezone.utc)
        with patch.object(_native, "voc_compute_moment", return_value=marker) as call:
            self.assertIs(utils.compute_void_of_course(moment, 258), marker)
            call.assert_called_once_with(value=moment, flags=258, bodies=utils.VOC_BODIES,
                                         aspects=utils.PTOLEMAIC_ASPECTS, event_class=utils.AspectEvent,
                                         result_class=utils.VoidOfCourseResult)
        with patch.object(_native, "voc_compute_windows", return_value=marker) as call:
            self.assertIs(utils.compute_void_windows(2451544.5, 2451549.5, 258), marker)
            call.assert_called_once_with(start=2451544.5, end=2451549.5, flags=258, bodies=utils.VOC_BODIES,
                                         aspects=utils.PTOLEMAIC_ASPECTS, event_class=utils.AspectEvent,
                                         window_class=utils.VoidWindow)

    def test_public_event_is_frozen_and_retains_datetime(self):
        instant = datetime(2000, 1, 3, tzinfo=timezone.utc)
        event = utils.AspectEvent("Sun", "conjunction", 0.0, instant)
        self.assertIs(event.exact_time, instant)
        self.assertEqual([field.name for field in dataclasses.fields(event)], ["planet", "aspect", "degrees", "exact_time"])
        with self.assertRaises(dataclasses.FrozenInstanceError):
            event.planet = "Saturn"


if __name__ == "__main__":
    unittest.main()
