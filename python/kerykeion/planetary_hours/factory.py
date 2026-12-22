# -*- coding: utf-8 -*-
"""
This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

from kerykeion import _native
from kerykeion.planetary_hours import utils as hour_utils
from kerykeion.moon_phase_details import utils as moon_utils

from datetime import date, timedelta, timezone

from kerykeion.planetary_hours.utils import build_hours, weekday_ruler
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.schemas.models import PlanetaryHoursModel
from kerykeion.sun_times.utils import compute_sun_events, localize_datetime, resolve_timezone





class PlanetaryHoursFactory:
    """
    Factory for the planetary (Chaldean) hours of a moment at a location.

    A *planetary day* runs from one sunrise to the next. Its daytime is split into
    twelve equal day hours and its night into twelve equal night hours; because
    daylight and night rarely last the same, day and night hours differ in length
    (the "unequal" or "temporal" hours of antiquity). The first hour of the day is
    ruled by the planet of the weekday (Monday→Moon, Tuesday→Mars, …); each later
    hour advances one step along the descending Chaldean order (Saturn, Jupiter,
    Mars, Sun, Venus, Mercury, Moon), cycling through all 24.

    A moment falling before the day's sunrise belongs to the *previous* planetary
    day (it is still in that day's night hours), which this factory resolves
    automatically.

    Example:
        >>> from kerykeion import PlanetaryHoursFactory
        >>> ph = PlanetaryHoursFactory.from_datetime(
        ...     2026, 5, 28, 11, 30, latitude=41.9028, longitude=12.4964,
        ...     tz_str="Europe/Rome")
        >>> ph.day_ruler, ph.current_ruler, len(ph.hours)
        ('Jupiter', ..., 24)

    Note:
        Sunrise/sunset come from the apparent (refracted) upper limb, matching the
        :class:`~kerykeion.sun_times.factory.SunTimesFactory` convention. Planetary
        hours are undefined under polar day/night, which raises
        ``KerykeionException``.
    """

    @classmethod
    def from_datetime(
        cls,
        year: int,
        month: int,
        day: int,
        hour: int,
        minute: int = 0,
        *,
        latitude: float,
        longitude: float,
        tz_str: str,
    ) -> PlanetaryHoursModel:
        """
        Compute the planetary hours for the planetary day containing a moment.

        Args:
            year: Gregorian civil year (1-9999 CE).
            month: Civil month (1-12).
            day: Civil day (1-31).
            hour: Hour of day (0-23) in ``tz_str``.
            minute: Minute (0-59) in ``tz_str``. Defaults to 0.
            latitude: Observer latitude in degrees, north positive (-90 to 90).
            longitude: Observer longitude in degrees, east positive (-180 to 180).
            tz_str: IANA timezone identifier the clock time is expressed in.

        Returns:
            PlanetaryHoursModel: the day ruler, the current hour (index + ruler),
            the bounding sunrise/sunset/next-sunrise, and the full 24-hour table.

        Raises:
            KerykeionException: If ``tz_str`` is invalid, the latitude/longitude
                is out of range, or if the Sun does not rise and set on the
                relevant date (polar day/night).
        """
        return _native.planetary_hours_from_datetime(
            year=year,
            month=month,
            day=day,
            hour=hour,
            minute=minute,
            lat=latitude,
            lng=longitude,
            key=tz_str,
            chaldean=hour_utils.CHALDEAN_ORDER,
            weekdays=hour_utils.WEEKDAY_RULER,
            count=hour_utils.HOURS_PER_HALF,
            path=moon_utils.EPHE_DATA_PATH,
            pressure=moon_utils.STANDARD_ATMOSPHERIC_PRESSURE_HPA,
            temperature=moon_utils.STANDARD_TEMPERATURE_CELSIUS,
        )
