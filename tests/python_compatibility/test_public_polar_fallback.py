"""Exercise the SDK's real polar failure, not a synthetic callback error."""

import unittest

from kerykeion import AstrologicalSubjectFactory
from kerykeion.ephemeris_backend import backend


@unittest.skipUnless(backend.BACKEND_NAME == "libephemeris", "requires LibEphemeris polar metadata")
class PolarFallbackTests(unittest.TestCase):
    def test_native_polar_substitution_and_clamp(self):
        day, lon = 2461206.0, 15.0
        with backend.ephemeris_session() as flags:
            for lat in (70.0, -70.0):
                for system in (b"P", b"K"):
                    with self.subTest(lat=lat, system=system):
                        args = (day, lat, lon, system, flags)
                        substitute = backend.houses_ex2_with_polar_fallback_ex(*args)
                        record = substitute[4]
                        self.assertEqual(record.requested_house_system_identifier, system.decode())
                        self.assertEqual(record.used_house_system_identifier, "O")
                        self.assertEqual(record.used_latitude, lat)
                        self.assertGreater(record.threshold, 0.0)
                        self.assertGreater(record.obliquity, 0.0)
                        self.assertEqual(substitute[:4], backend.houses_ex2_with_polar_fallback(*args))
                        self.assertEqual(
                            substitute[:4],
                            backend.houses_ex2_with_polar_fallback(day, lat, lon, b"O", flags),
                        )
                        clamped = backend.houses_ex2_with_polar_fallback_ex(
                            *args, polar_strategy="clamp_latitude"
                        )
                        self.assertEqual(clamped[4].used_house_system_identifier, system.decode())
                        self.assertEqual(clamped[4].threshold, record.threshold)
                        self.assertEqual(clamped[4].obliquity, record.obliquity)
                        self.assertLess(abs(clamped[4].used_latitude), record.threshold)
                        self.assertGreater(clamped[4].used_latitude * lat, 0)

    def test_subject_clamps_sectors_only_after_real_polar_failure(self):
        logger = "kerykeion.ephemeris_backend.backend"
        for lat in (66.1, -66.1, 70.0, -70.0):
            with self.subTest(lat=lat):
                # 66° is the retry latitude, not the native failure threshold.
                polar = abs(lat) == 70.0
                with (
                    self.assertLogs(logger, "WARNING")
                    if polar
                    else self.assertNoLogs(logger, "WARNING") as log
                ):
                    subject = AstrologicalSubjectFactory.from_birth_data(
                        name="Ada",
                        year=1990,
                        month=6,
                        day=15,
                        hour=12,
                        minute=30,
                        seconds=0,
                        lat=lat,
                        lng=20.0,
                        tz_str="Etc/UTC",
                        online=False,
                        calculate_gauquelin=True,
                    )
                records = subject.polar_house_fallbacks or []
                with backend.ephemeris_session() as flags:
                    raw = backend.houses_ex2_with_polar_fallback_ex(
                        subject.julian_day,
                        lat,
                        20.0,
                        b"G",
                        flags,
                        context="Ada",
                        polar_strategy="clamp_latitude",
                    )
                self.assertEqual(subject.gauquelin_sector_cusps, [round(cusp, 4) for cusp in raw[0]])
                if not polar:
                    self.assertEqual(records, [])
                    continue
                main, sectors = records
                self.assertEqual(
                    [entry.getMessage() for entry in log.records], [main.message, raw[4].message]
                )
                self.assertNotEqual(sectors.message, raw[4].message)
                self.assertEqual(sectors.affects, ["gauquelin_sector_cusps", "gauquelin_sectors"])
                for field in ("threshold", "obliquity", "requested_house_system_name", "used_latitude"):
                    self.assertEqual(getattr(sectors, field), getattr(raw[4], field))

    def test_interpolated_sectors_use_the_published_cusp_ring(self):
        # These arcs straddle a four-decimal rounding boundary. Using the raw
        # engine ring instead of the published ring changes the final digit.
        for lat, lng, field, sector in (
            (51.5, -71.0, "true_south_lunar_node", 1),
            (66.558, 120.0, "ascendant", 1),
            (-66.6, 20.0, "second_house", 31),
            (-66.6, 20.0, "eighth_house", 13),
        ):
            with self.subTest(lat=lat, field=field):
                subject = AstrologicalSubjectFactory.from_birth_data(
                    name="Ada", year=1990, month=6, day=15, hour=12, minute=30, seconds=0,
                    lat=lat, lng=lng, tz_str="Etc/UTC", online=False, calculate_gauquelin=True,
                )
                point = getattr(subject, field)
                ring = subject.gauquelin_sector_cusps
                start, end = ring[sector - 1], ring[sector]
                fraction = ((start - point.abs_pos) % 360) / ((start - end) % 360)
                self.assertTrue(0 < fraction < 1)
                self.assertEqual(point.gauquelin_sector, round(sector + fraction, 4))

    def test_defined_systems_do_not_substitute_or_report_stale_metadata(self):
        with backend.ephemeris_session() as flags:
            for lat, systems in ((70.0, "WRCO"), (45.0, "PKWRCO")):
                for system in systems:
                    with self.subTest(lat=lat, system=system):
                        answer = backend.houses_ex2_with_polar_fallback_ex(
                            2461206.0, lat, 15.0, system.encode(), flags
                        )
                        self.assertIsNone(answer[4])
                        self.assertEqual(len(answer[0]), 12)
