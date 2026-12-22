# -*- coding: utf-8 -*-
"""
This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

from datetime import datetime, timezone
from typing import Optional

from kerykeion import _native
from kerykeion.ephemeris_backend.backend import ephe, ephemeris_session
from kerykeion.predictive.utils import is_iso_date_only
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.schemas.literals import SIGN_CODES, SiderealMode, ZodiacType
from kerykeion.schemas.models import (
    VoidOfCourseAspectModel,
    VoidOfCourseMoonModel,
    VoidOfCourseWindowModel,
    VoidOfCourseWindowsCollectionModel,
)
from kerykeion.sun_times.utils import localize_datetime, resolve_timezone
from kerykeion.utilities.core import datetime_to_julian
from kerykeion.void_of_course_moon import utils as voc_utils
from kerykeion.void_of_course_moon.utils import (
    AspectEvent,
    compute_void_of_course,
    compute_void_windows,
)


class VoidOfCourseMoonFactory:
    """
    Factory for the void-of-course Moon at a given moment.

    The Moon is *void of course* once it has perfected its last exact Ptolemaic
    aspect (conjunction, sextile, square, trine, opposition) to a traditional
    planet (Sun, Mercury, Venus, Mars, Jupiter, Saturn) while in its current sign,
    and remains void until it ingresses into the next sign — a window during which
    the Moon "makes no further connection", traditionally read as a time when
    matters initiated tend not to come to a decisive outcome.

    The result depends only on geocentric ecliptic longitudes, so it is
    independent of the observer's location (no latitude/longitude needed). Both
    the tropical and sidereal zodiacs are supported; under a sidereal zodiac the
    sign boundaries (and hence the ingress) shift by the chosen ayanamsha.

    Example:
        >>> from kerykeion import VoidOfCourseMoonFactory
        >>> voc = VoidOfCourseMoonFactory.from_datetime(
        ...     2026, 6, 1, 9, 0, tz_str="Europe/Rome")
        >>> voc.is_void_of_course, voc.moon_sign, voc.next_sign
        (True, 'Sag', 'Cap')

    Note:
        The aspecting set and the five Ptolemaic aspects follow the classical
        definition of void of course; the modern outer planets are intentionally
        excluded.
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
        tz_str: str,
        zodiac_type: ZodiacType = "Tropical",
        sidereal_mode: Optional[SiderealMode] = None,
    ) -> VoidOfCourseMoonModel:
        """
        Compute the void-of-course Moon state for a moment.

        Args:
            year: Gregorian civil year (1-9999 CE).
            month: Civil month (1-12).
            day: Civil day (1-31).
            hour: Hour of day (0-23) in ``tz_str``.
            minute: Minute (0-59) in ``tz_str``. Defaults to 0.
            tz_str: IANA timezone identifier the clock time is expressed in.
            zodiac_type: ``"Tropical"`` (default) or ``"Sidereal"``.
            sidereal_mode: Ayanamsha to use when ``zodiac_type='Sidereal'``
                (required in that case; ignored otherwise).

        Returns:
            VoidOfCourseMoonModel: void state, current/next sign, ingress, the void
            window, and the framing last/next aspects.

        Raises:
            KerykeionException: For an invalid timezone or zodiac configuration.
        """
        return _native.voc_from_datetime(
            year=year,
            month=month,
            day=day,
            hour=hour,
            minute=minute,
            zone=tz_str,
            zodiac=zodiac_type,
            mode=sidereal_mode,
            bodies=voc_utils.VOC_BODIES,
            aspects=voc_utils.PTOLEMAIC_ASPECTS,
        )

    @classmethod
    def from_iso_range(
        cls,
        start_date: str,
        end_date: str,
        *,
        zodiac_type: ZodiacType = "Tropical",
        sidereal_mode: Optional[SiderealMode] = None,
    ) -> VoidOfCourseWindowsCollectionModel:
        """
        Every void-of-course window intersecting an ISO date(time) range (UTC).

        The Moon is walked sign by sign across the range (~13.7 spans per
        month); each span yields one window, from the Moon's last exact in-sign
        Ptolemaic aspect to its ingress into the next sign. Windows are
        returned **unclipped**: the first may start before ``start_date`` and
        the last may end after ``end_date``.

        Args:
            start_date: ISO date or datetime, e.g. ``"2026-01-01"``.
            end_date: ISO date or datetime; a date-only value means "through
                the end of that UTC day".
            zodiac_type: ``"Tropical"`` (default) or ``"Sidereal"``. Aspect
                perfection times are zodiac-independent; sign boundaries (and
                hence the ingresses framing each window) shift with the
                ayanamsha.
            sidereal_mode: Ayanamsha when ``zodiac_type='Sidereal'``.

        Returns:
            VoidOfCourseWindowsCollectionModel: chronologically ordered,
            non-overlapping windows.

        Raises:
            KerykeionException: For an invalid ISO input, an invalid zodiac
                configuration, or an ephemeris-range failure mid-scan.
        """
        return _native.voc_from_iso_range(
            start=start_date,
            end=end_date,
            zodiac=zodiac_type,
            mode=sidereal_mode,
            bodies=voc_utils.VOC_BODIES,
            aspects=voc_utils.PTOLEMAIC_ASPECTS,
        )
