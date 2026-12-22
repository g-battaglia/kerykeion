# -*- coding: utf-8 -*-
"""Find planetary retrograde/direct stations over a date range.

A *station* is the instant a planet's apparent longitudinal motion reverses: a
**retrograde station** (SR) when it turns from direct to retrograde, a **direct
station** (SD) when it turns back. At that instant the longitudinal speed passes
through zero.

The factory samples
longitudinal speed via ``ephe.calc_ut(..., FLG_SPEED)`` across the range and, on
every sign change of that speed, bisects to the zero crossing. Speed sign changes
are weeks apart even for Mercury, so a coarse sample step never skips one.

Native functions used:
    - ephe.calc_ut(jd, planet_id, FLG_SWIEPH | FLG_SPEED)
"""

from __future__ import annotations

from kerykeion import _native

import logging
from datetime import datetime, timezone
from typing import List, Optional, cast

from kerykeion.ephemeris_backend.backend import ephe, ephemeris_session
from kerykeion.settings.config_constants import POINT_NUMBER_MAP
from kerykeion.predictive.utils import is_iso_date_only, validate_julian_bounds

from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.schemas.literals import AstrologicalPoint, SiderealMode, ZodiacType
from kerykeion.schemas.models import SubscriptableBaseModel
from kerykeion.utilities.core import (
    datetime_to_julian,
    get_kerykeion_point_from_degree,
)
from pydantic import Field


class StationModel(SubscriptableBaseModel):
    """A single planetary station (motion reversal)."""

    planet: str = Field(description="Planet name (kerykeion AstrologicalPoint vocabulary)")
    station_type: str = Field(description="SR = retrograde station, SD = direct station")
    julian_day: float = Field(description="Julian Day (UT) of the exact station")
    iso_utc: str = Field(description="ISO 8601 UTC datetime of the exact station")
    sign: str = Field(description="Zodiac sign at the station")
    sign_num: int = Field(description="Zodiac sign number (0=Aries)")
    degree: float = Field(description="Degree within the sign (0-30)")
    ecliptic_longitude: float = Field(description="Absolute ecliptic longitude (0-360)")


class RetrogradeStationsCollectionModel(SubscriptableBaseModel):
    """Ordered list of stations within a Julian Day range."""

    start_jd: float
    end_jd: float
    stations: List[StationModel]


class RetrogradePeriodModel(SubscriptableBaseModel):
    """One span of retrograde motion, clipped to the requested range.

    ``start`` is a retrograde station (or the range start, flagged), ``end`` a
    direct station (or the range end, flagged). Periods carry no sign: station
    instants are zodiac-independent.
    """

    planet: str = Field(description="Planet name (kerykeion AstrologicalPoint vocabulary)")
    start_jd: float = Field(description="Julian Day (UT) the retrograde motion begins (clipped to the range start)")
    end_jd: float = Field(description="Julian Day (UT) the retrograde motion ends (clipped to the range end)")
    start: str = Field(description="ISO 8601 UTC of start_jd")
    end: str = Field(description="ISO 8601 UTC of end_jd")
    start_clipped: bool = Field(description="True when the planet was already retrograde at the range start")
    end_clipped: bool = Field(description="True when the planet is still retrograde at the range end")


class RetrogradePeriodsCollectionModel(SubscriptableBaseModel):
    """Retrograde spans of every requested planet across a Julian Day range."""

    start_jd: float
    end_jd: float
    periods: List[RetrogradePeriodModel]


# =============================================================================
# FACTORY
# =============================================================================


class RetrogradeStationFactory:
    """Find planetary retrograde/direct stations within a date range.

    Example:
        >>> from kerykeion import RetrogradeStationFactory
        >>> result = RetrogradeStationFactory.from_iso_range("2026-01-01", "2026-12-31")
        >>> result.stations[0].planet, result.stations[0].station_type
    """

    @staticmethod
    def from_iso_range(
        start_date: str,
        end_date: str,
        planets: Optional[List[str]] = None,
        zodiac_type: ZodiacType = "Tropical",
        sidereal_mode: Optional[SiderealMode] = None,
    ) -> RetrogradeStationsCollectionModel:
        """Find stations between two ISO date(time) strings (treated as UTC).

        Args:
            start_date: ISO date or datetime, e.g. ``"2026-01-01"``.
            end_date: ISO date or datetime, e.g. ``"2026-12-31"``.
            planets: Optional subset of planet names. Defaults to Mercury..Pluto.
            zodiac_type: ``"Tropical"`` (default) or ``"Sidereal"``. A station is
                the instant longitudinal speed passes through zero, computed in
                the tropical frame, so the station TIMES are zodiac-independent;
                only the reported sign shifts under a sidereal zodiac.
            sidereal_mode: Ayanamsha when ``zodiac_type='Sidereal'``.
        """
        return _native.stations_from_iso_range(
            start=start_date,
            end=end_date,
            planets=planets,
            zodiac=zodiac_type,
            mode=sidereal_mode,
            result_type=RetrogradeStationsCollectionModel,
        )

    @staticmethod
    def from_julian_day(
        start_jd: float,
        end_jd: float,
        planets: Optional[List[str]] = None,
        zodiac_type: ZodiacType = "Tropical",
        sidereal_mode: Optional[SiderealMode] = None,
    ) -> RetrogradeStationsCollectionModel:
        """Find all stations in ``[start_jd, end_jd]``, ordered chronologically.

        Args:
            start_jd: Julian Day (UT) range start.
            end_jd: Julian Day (UT) range end.
            planets: Optional subset of planet names. Defaults to Mercury..Pluto.
            zodiac_type: ``"Tropical"`` (default) or ``"Sidereal"``. Station
                TIMES are zodiac-independent; only the reported sign shifts.
            sidereal_mode: Ayanamsha when ``zodiac_type='Sidereal'``.

        Raises:
            KerykeionException: For an invalid zodiac configuration, or if the
                ephemeris backend fails mid-scan (most often a date outside the
                available ephemeris range); the scan never returns silently
                truncated results.
            ValueError: If a planet name is unknown, either Julian bound is
                non-finite, or the range is too large to scan.
        """
        return _native.stations_from_julian_day(
            start=start_jd,
            end=end_jd,
            planets=planets,
            zodiac=zodiac_type,
            mode=sidereal_mode,
            result_type=RetrogradeStationsCollectionModel,
        )

    @staticmethod
    def retrograde_periods_from_iso_range(
        start_date: str,
        end_date: str,
        planets: Optional[List[str]] = None,
        zodiac_type: ZodiacType = "Tropical",
        sidereal_mode: Optional[SiderealMode] = None,
    ) -> RetrogradePeriodsCollectionModel:
        """Retrograde spans between two ISO date(time) strings (treated as UTC).

        Same arguments as :meth:`from_iso_range`; ``"Chiron"`` is accepted on
        request.
        """
        return _native.stations_periods_from_iso_range(
            start=start_date,
            end=end_date,
            planets=planets,
            zodiac=zodiac_type,
            mode=sidereal_mode,
            result_type=RetrogradePeriodsCollectionModel,
        )

    @staticmethod
    def retrograde_periods_from_julian_day(
        start_jd: float,
        end_jd: float,
        planets: Optional[List[str]] = None,
        zodiac_type: ZodiacType = "Tropical",
        sidereal_mode: Optional[SiderealMode] = None,
    ) -> RetrogradePeriodsCollectionModel:
        """Retrograde spans of each planet across ``[start_jd, end_jd]``, clipped to it.

        The motion state at the range start is read from the longitudinal speed
        there; the in-range stations open (SR) and close (SD) the spans; spans
        touching an edge are clipped and flagged — unless a station sits on
        that edge (say, an instant this factory reported), which then opens or
        closes the span there unclipped. "On the edge" means within the
        solver's own resolution (a twentieth of a second, ten times the
        bisection's error): a station half a second inside the range is a
        real station. The in-range instants are exactly those
        :meth:`from_julian_day` reports for the same range. Beyond that sliver
        past either bound, nothing is searched outside the range, so a span
        open at the edge does not tell where its real station is. An empty or
        inverted range yields none; a span is as short as the range makes it.

        Raises:
            KerykeionException: as :meth:`from_julian_day`, and when the
                stations do not alternate (SR while retrograde, SD while direct).
            ValueError: as :meth:`from_julian_day`.
        """
        return _native.stations_periods_from_julian_day(
            start=start_jd,
            end=end_jd,
            planets=planets,
            zodiac=zodiac_type,
            mode=sidereal_mode,
            result_type=RetrogradePeriodsCollectionModel,
        )
