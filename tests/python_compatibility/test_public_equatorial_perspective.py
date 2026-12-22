"""Physical equatorial coordinates on the selected installed owner."""

import unittest

from kerykeion import _native
from kerykeion.ephemeris_backend import backend


class PublicEquatorialPerspectiveTests(unittest.TestCase):
    def test_rejected_equatorial_requests_preserve_active_frame_and_owner(self):
        ephe = backend.ephe
        day = 2460111.0208333335
        default = ephe.equatorial(day, 1)
        identity = ephe.data_identity()
        with backend.ephemeris_session(perspective_type="True Geocentric"):
            frame = ephe.current_config
            active = ephe.equatorial(day, 1)
            self.assertNotEqual(active, default)
            for args, options, category, message in (
                ((float("nan"), 1), {}, _native.NativeCalculationError, "julian_day must be finite|julian_day must be a finite number"),
                ((day, 99999), {}, _native.NativeCalculationError, "unknown body id 99999"),
                ((day, 1), {"perspective_type": "bogus"}, ValueError, "Unknown perspective_type 'bogus'"),
                ((day, 1), {"perspective_type": "Topocentric"}, _native.NativeCalculationError, "requires the topo"),
                ((day, 1), {"perspective_type": "Topocentric", "topo": (11.0, 91.0, 0.0)},
                 _native.NativeCalculationError, "latitude must be within"),
                ((day, 1), {"perspective_type": "Topocentric", "topo": (11.0, 46.0, float("inf"))},
                 _native.NativeCalculationError, "altitude must be a finite number"),
            ):
                with self.subTest(args=args, options=options):
                    with self.assertRaisesRegex(category, message):
                        ephe.equatorial(*args, **options)
                    self.assertEqual(ephe.current_config, frame)
                    self.assertEqual(ephe.equatorial(day, 1), active)
        self.assertIsNone(ephe.current_config)
        self.assertEqual(ephe.equatorial(day, 1), default)
        self.assertEqual(ephe.data_identity(), identity)

    def test_physical_equatorial_honors_explicit_and_inherited_perspectives(self):
        ephe = backend.ephe
        day = 2460111.0208333335
        apparent = ephe.equatorial(day, 1)
        for perspective, flag, topo in (
            ("True Geocentric", ephe.FLG_TRUEPOS, None),
            ("Heliocentric", ephe.FLG_HELCTR, None),
            ("Topocentric", ephe.FLG_TOPOCTR, (11.0, 46.0, 100.0)),
        ):
            with self.subTest(perspective=perspective):
                flags = ephe.FLG_SWIEPH | ephe.FLG_SPEED | ephe.FLG_EQUATORIAL | flag
                words, _ = ephe.calc_ut(day, 1, flags, topo=topo)
                view = ephe.equatorial(day, 1, perspective_type=perspective, topo=topo)
                self.assertEqual(list(view), ["right_ascension", "declination"])
                self.assertTrue(tuple(float.hex(value) for value in view.values())
                                == tuple(float.hex(value) for value in words[:2]),
                                "explicit perspective differs from raw equatorial words")
                self.assertTrue(view != apparent, "test input must distinguish the frames")
                with backend.ephemeris_session(
                        zodiac_type="Sidereal", perspective_type=perspective, topo=topo):
                    self.assertTrue(ephe.equatorial(day, 1) == view,
                                    "active perspective or observer was not inherited")
                    self.assertTrue(ephe.equatorial(day, 1, perspective_type="Apparent Geocentric") == apparent,
                                    "explicit perspective did not override the active frame")
                self.assertTrue(ephe.equatorial(day, 1) == apparent,
                                "session cleanup changed the default frame")
