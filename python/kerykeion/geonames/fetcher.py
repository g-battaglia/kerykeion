# -*- coding: utf-8 -*-
"""
Author: Giacomo Battaglia
Copyright: (C) 2025 Kerykeion Project
License: AGPL-3.0
"""

from pathlib import Path
from typing import Optional, Union

from kerykeion import _native

DEFAULT_GEONAMES_CACHE_NAME = _native.geonames_default_cache_name()
GEONAMES_CACHE_ENV_VAR = "KERYKEION_GEONAMES_CACHE_NAME"
DEFAULT_GEONAMES_TIMEOUT = (3.05, 10)
TRANSIENT_GEONAMES_ERROR_CODES = frozenset({13, 18, 19, 20, 22})


class FetchGeonames:
    """
    Class to handle requests to the GeoNames API for location data and timezone information.

    This class provides cached access to the GeoNames API to retrieve location coordinates,
    timezone information, and other geographical data for astrological calculations.

    Args:
        city_name: Name of the city to search for.
        country_code: Two-letter country code (ISO 3166-1 alpha-2).
        username: GeoNames username for API access, defaults to "century.boy".
        cache_expire_after_days: Number of days to cache responses, defaults to 30.
        cache_name: Optional path (directory or filename stem) for the native TTL cache.
            Defaults to ``~/.kerykeion/cache/kerykeion_geonames_cache`` and may also
            be overridden via the environment variable ``KERYKEION_GEONAMES_CACHE_NAME``
            or by calling :meth:`FetchGeonames.set_default_cache_name`. The chosen
            ``cache_expire_after_days`` is appended to the stem, so instances with
            different TTLs use separate native stores.
    """

    default_cache_name: Path = DEFAULT_GEONAMES_CACHE_NAME

    def __init__(
        self,
        city_name: str,
        country_code: str,
        username: str = "century.boy",
        cache_expire_after_days: int = 30,
        cache_name: Optional[Union[str, Path]] = None,
    ):
        """Configure native location lookup and its TTL cache; do not fetch a city yet.

        Parameters, cache-path selection and the day-based expiry default are
        described on FetchGeonames. Network operations belong to later lookups.
        """
        self.__dict__.update(_native.geonames_initialize(
            city=city_name, country=country_code, username=username, days=cache_expire_after_days,
            cache=cache_name, default=lambda: self.default_cache_name,
        ))

    def close(self) -> None:
        """Close the underlying cached HTTP session and release its file handles.

        The native HTTP connection pool is released. Use :meth:`close` or the
        context manager form for deterministic resource cleanup.
        """
        return _native.geonames_close(session=getattr(self, "session", None))

    def __enter__(self) -> "FetchGeonames":
        """Return this configured fetcher for a with block; perform no network lookup."""
        return self

    def __exit__(self, *_exc_info: object) -> None:
        """Close the native session without suppressing a with-block exception.

        The exception-info arguments are ignored. Native close failures propagate;
        this method does not retry a request or reopen a session.
        """
        return _native.geonames_close(session=getattr(self, "session", None))

    @classmethod
    def set_default_cache_name(cls, cache_name: Union[str, Path]) -> None:
        """Override the default cache name used when none is provided."""

        cls.default_cache_name = _native.geonames_cache_path(path=cache_name)


    def get_timezone_for_coordinates(
        self, lat: Union[str, float, int], lng: Union[str, float, int]
    ) -> dict[str, str]:
        """
        Resolve the timezone for explicit coordinates via the timezoneJSON endpoint.

        Unlike :meth:`get_serialized_data`, this does not perform a city search:
        it queries the GeoNames timezoneJSON endpoint directly with the given
        coordinates, reusing the same cached session (so repeated lookups are
        served from the local cache).

        Args:
            lat: Latitude coordinate.
            lng: Longitude coordinate.

        Returns:
            dict[str, str]: Dictionary with ``timezonestr`` (and cache status) on
                success; an empty dict when the response is missing a ``timezoneId``
                or the request fails.
        """
        return _native.geonames_lookup(
            session=self.session, city=self.city_name, country=self.country_code, username=self.username,
            search=self.base_url, timezone=self.timezone_url,
            coordinates=(lat, lng),
        )

    def get_serialized_data(self) -> dict[str, str]:
        """
        Returns all the data necessary for the Kerykeion calculation.

        Returns:
            dict[str, str]: Dictionary containing city name, latitude, longitude,
                country code, timezone, and cache status information.
        """
        return _native.geonames_lookup(
            session=self.session, city=self.city_name, country=self.country_code, username=self.username,
            search=self.base_url, timezone=self.timezone_url,
        )
