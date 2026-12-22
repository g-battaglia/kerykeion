# -*- coding: utf-8 -*-
"""
This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

from kerykeion import _native
from kerykeion.moon_phase_details import utils as moon_utils

from kerykeion.schemas.models import SunTimesModel
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.sun_times.utils import compute_sun_events, compute_twilight_events, resolve_timezone


class SunTimesFactory:
    """
    Factory for sunrise / sunset / solar-noon / day-length at a place and date.

    This is a lightweight, location-only calculation: it queries the active
    ephemeris backend's rise/set routine directly (with atmospheric refraction)
    rather than building a full astrological subject, so it is fast and has no
    geolocation dependency. Times are returned as timezone-aware UTC datetimes;
    on polar day/night dates ``day_length`` is ``None``; on transition dates it
    is ``None`` only when no sunrise could be paired with a later sunset — a
    successful pairing can reach past local midnight and push ``day_length``
    beyond 24 hours (see ``SunTimesModel``). Solar noon
    is still reported: a meridian crossing is not a horizon crossing, so the Sun
    culminates on a day it never rises.

    Example:
        >>> from kerykeion import SunTimesFactory
        >>> sun = SunTimesFactory.from_date(2026, 5, 28, latitude=41.9028,
        ...                                 longitude=12.4964, tz_str="Europe/Rome")
        >>> sun.sunrise.isoformat()
        '2026-05-28T03:39:...+00:00'
        >>> str(sun.day_length)
        '14:5...'

    Note:
        The result is the apparent (refracted) upper-limb sunrise/sunset, the
        convention used by civil timekeeping.
    """

    @classmethod
    def from_date(
        cls,
        year: int,
        month: int,
        day: int,
        *,
        latitude: float,
        longitude: float,
        tz_str: str,
    ) -> SunTimesModel:
        """
        Compute sun times for a civil date at a location.

        Args:
            year: Gregorian civil year (1-9999 CE).
            month: Civil month (1-12).
            day: Civil day (1-31).
            latitude: Observer latitude in degrees, north positive (-90 to 90).
            longitude: Observer longitude in degrees, east positive (-180 to 180).
            tz_str: IANA timezone identifier the civil date is anchored to.

        Returns:
            SunTimesModel: sunrise, sunset, solar noon, day length, polar flags
            and civil/nautical/astronomical twilight.

        Raises:
            KerykeionException: If ``tz_str`` is invalid, the latitude/longitude
                is out of range, or the civil date is unsupported.
        """
        return _native.sun_times_from_date(
            year=year,
            month=month,
            day=day,
            lat=latitude,
            lng=longitude,
            key=tz_str,
            path=moon_utils.EPHE_DATA_PATH,
            pressure=moon_utils.STANDARD_ATMOSPHERIC_PRESSURE_HPA,
            temperature=moon_utils.STANDARD_TEMPERATURE_CELSIUS,
        )

from kerykeion.sun_times.utils import (
    SunEvents, TwilightEvents, julian_day_to_utc, local_midnight_julian_day, localize_datetime,
)
