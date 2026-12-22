"""Public birth positions use the selected Swiss source and callback flags."""

import unittest
from unittest.mock import patch

from compatibility_paths import EPHE_DIR, real_backend, select_real_backend
from kerykeion import AstrologicalSubjectFactory
from kerykeion.ephemeris_backend import backend


def birth():
    return AstrologicalSubjectFactory.from_birth_data(
        "Owner", 2023, 6, 15, 12, 0, lng=12.5, lat=41.9,
        tz_str="Europe/Rome", online=False, active_points=["Sun", "Moon"],
        calculate_lunar_phase=False,
    )


class AnalyticalReaderTests(unittest.TestCase):
    @unittest.skipUnless(real_backend() == "swisseph", "requires selected Swiss")
    def test_explicit_analytical_and_default_swiss_use_their_actual_source_masks(self):
        requested = 258
        for selection, expected_flags in (("analytical", 260), ("swiss", 258)):
            with self.subTest(selection=selection):
                getattr(backend.ephe, "select_" + selection)()
                backend.ephe.set_ephe_path(EPHE_DIR)
                subject = birth()
                for name, body in (("sun", 0), ("moon", 1)):
                    point = getattr(subject, name)
                    values, returned_flags = backend.ephe.calc_ut(subject.julian_day, body, requested)
                    equatorial, _ = backend.ephe.calc_ut(
                        subject.julian_day, body, requested | backend.ephe.FLG_EQUATORIAL,
                    )
                    self.assertEqual(point.abs_pos, values[0])
                    self.assertEqual(point.speed, values[3])
                    self.assertEqual(point.declination, equatorial[1])
                    self.assertEqual(returned_flags, expected_flags)
                    self.assertIsNone(point.source)

    def test_current_planetary_callback_keeps_original_context_flags(self):
        select_real_backend(backend.ephe, analytical=True)
        calls = []

        def position(day, body, flags):
            calls.append((day, body, flags))
            latitude = -17.0 if flags & backend.ephe.FLG_EQUATORIAL else 2.0
            return (123.0, latitude, 1.0, -0.5, 0.0, 0.0), 258

        with patch.object(backend.ephe, "calc_ut", position):
            subject = birth()
        day = subject.julian_day
        self.assertEqual(calls, [
            (day, 0, 258),  # Sect
            (day, 0, 258), (day, 0, 2306),
            (day, 1, 258), (day, 1, 2306),
            (day, -1, 2),  # Obliquity
            (day + 1, 1, 258),  # Station speed
        ])
        self.assertEqual(subject.sun.abs_pos, 123.0)
        self.assertEqual(subject.moon.declination, -17.0)


if __name__ == "__main__":
    unittest.main()
