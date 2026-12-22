"""Exercise public online location routes with synthetic native cache entries.

These cases cover the inputs behind the upstream GeoNames mock failures.
Seeding only the intended route keeps the native lookup and decoding intact.
Use an installed wheel with network access disabled.
"""

import unittest

from iso_current_support import cached_geonames, current_at_local_time
from kerykeion import AstrologicalSubjectFactory
from kerykeion.planetary_returns.factory import PlanetaryReturnFactory
from kerykeion.schemas import KerykeionException


ROME = {"name": "Rome", "countryCode": "IT", "lat": "41.89193", "lng": "12.51133"}
ROME_COORDS = (ROME["lat"], ROME["lng"])
ONLINE = {"online": True, "suppress_geonames_warning": True}


class PublicLocationRoutes(unittest.TestCase):
    """Public results, rather than calls to a Python fetcher implementation."""

    def test_current_time_uses_the_resolved_zone_before_sampling(self):
        # A city-only search uses the default GB filter, even if the returned
        # country is different. Keep the query distinct from the reply.
        for arguments, city, nation, lat, lng, zone in (
            ({"city": "Auckland", "nation": "NZ"}, "Auckland", "NZ", "-36.85", "174.76", "Pacific/Auckland"),
            ({}, "Greenwich", "GB", "51.48", "0.0", "Europe/London"),
            ({"city": "Tokyo"}, "Tokyo", "JP", "35.68", "139.69", "Asia/Tokyo"),
        ):
            with self.subTest(city=city), cached_geonames(
                city=city,
                nation=arguments.get("nation", "GB"),
                payload={"name": city, "countryCode": nation, "lat": lat, "lng": lng},
                coordinates=(lat, lng),
                timezone_payload={"timezoneId": zone},
            ):
                subject, _ = current_at_local_time(self, name="Now", **arguments, **ONLINE)
                self.assertEqual(subject.tz_str, zone)
                self.assertEqual((subject.lat, subject.lng), (float(lat), float(lng)))

    def test_coordinate_only_routes_need_no_city_reply(self):
        for city in (None, ""):
            for current in (False, True):
                with self.subTest(city=city, current=current), cached_geonames(payload=None):
                    args = dict(name="Coords", city=city, lat=41.9028, lng=12.4964, **ONLINE)
                    if current:
                        subject, _ = current_at_local_time(self, **args)
                    else:
                        subject = AstrologicalSubjectFactory.from_birth_data(
                            year=1990, month=6, day=15, hour=12, minute=0, **args
                        )
                    self.assertEqual(
                        (subject.lat, subject.lng, subject.tz_str), (41.9028, 12.4964, "Europe/Rome")
                    )

    def test_caller_coordinates_and_return_timezone_take_precedence(self):
        with cached_geonames(payload=ROME, coordinates=ROME_COORDS):
            natal = AstrologicalSubjectFactory.from_birth_data(
                "Precise", 1990, 6, 15, 12, 0, city="Rome", nation="IT", lat=45.999, lng=7.111, **ONLINE
            )
            self.assertEqual((natal.lat, natal.lng, natal.tz_str), (45.999, 7.111, "Europe/Rome"))
        with cached_geonames(payload=ROME, coordinates=ROME_COORDS):
            subject = AstrologicalSubjectFactory.from_iso_utc_time(
                "ISO", "1990-06-15T12:00:00Z", city="Rome", nation="IT", tz_str="Europe/Rome", **ONLINE
            )
            self.assertEqual((subject.lat, subject.lng), (41.89193, 12.51133))
        # Unlike birth and ISO, returns use the declared default account when
        # no username is supplied, not the environment's username override.
        with cached_geonames(
            payload=ROME, coordinates=ROME_COORDS, username="century.boy", environment_username="custom-user"
        ):
            factory = PlanetaryReturnFactory(
                natal, city="Rome", nation="IT", tz_str="Europe/Vienna", online=True
            )
            self.assertEqual(factory.geonames_username, "century.boy")
            self.assertEqual((factory.lat, factory.lng, factory.tz_str), (41.89193, 12.51133, "Europe/Vienna"))

    def test_missing_or_malformed_fields_keep_the_domain_diagnostic(self):
        with cached_geonames(city="TestCity", nation="TestNation", payload={}, coordinates=None):
            with self.assertRaisesRegex(KerykeionException, "Missing data from geonames"):
                AstrologicalSubjectFactory.from_birth_data(
                    "Missing", 1990, 1, 1, 12, 0, city="TestCity", nation="TestNation", **ONLINE
                )
        with cached_geonames(payload={}, coordinates=None):
            with self.assertRaisesRegex(KerykeionException, "Missing data from geonames"):
                AstrologicalSubjectFactory.from_iso_utc_time(
                    "Fail", "2020-06-15T12:00:00Z", city="Rome", nation="IT", tz_str="Europe/Rome", **ONLINE
                )
        with cached_geonames(payload=None, timezone_payload={}):
            with self.assertRaisesRegex(KerykeionException, "timezoneId"):
                AstrologicalSubjectFactory.from_birth_data(
                    "No zone", 1990, 6, 15, 12, 0, lat=41.9028, lng=12.4964, **ONLINE
                )
        with cached_geonames(
            payload=dict(ROME, lat="not-a-number", lng="12.5"), coordinates=("not-a-number", "12.5")
        ):
            with self.assertRaisesRegex(KerykeionException, "Invalid coordinates from geonames"):
                AstrologicalSubjectFactory.from_birth_data(
                    "Bad coords", 1990, 6, 15, 12, 0, city="Rome", nation="IT", **ONLINE
                )
