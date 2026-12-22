# -*- coding: utf-8 -*-
"""Find lunation moments (New, First Quarter, Full, Last Quarter) over a range.

The crossing helpers (``solcross_ut``/``mooncross_ut``) target a *fixed* longitude,
not the moving Sun, so they cannot locate syzygies directly. Instead we build on
``compute_lunar_phase_jd`` (binary search on the Sun-Moon ecliptic separation,
~1 second precision, backend-agnostic) and iterate it across the range.

On each step we find the *soonest* upcoming phase across all requested angles
and advance just past it, so consecutive lunations (~7.4 days apart) are never
skipped regardless of the solver's internal search window.

Native functions used (via ``compute_lunar_phase_jd``):
    - ephe.calc_ut(jd, ephe.SUN/ephe.MOON, flags)
"""

from __future__ import annotations


from kerykeion import _native
from datetime import datetime, timezone
from typing import List, Optional

from kerykeion.ephemeris_backend.backend import ephe, ephemeris_session
from kerykeion.predictive.utils import is_iso_date_only, validate_julian_bounds  # noqa: F401

from kerykeion.moon_phase_details import utils as moon_utils
from kerykeion.moon_phase_details.utils import compute_lunar_phase_jd
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.schemas.literals import SiderealMode, ZodiacType
from kerykeion.schemas.models import KerykeionPointModel, SubscriptableBaseModel
from kerykeion.utilities.core import (
    datetime_to_julian,
    get_kerykeion_point_from_degree,
)
from pydantic import Field


# =============================================================================
# MODELS
# =============================================================================


class LunationModel(SubscriptableBaseModel):
    """A single lunation (New/First Quarter/Full/Last Quarter)."""

    phase: str = Field(description="new | first_quarter | full | last_quarter")
    julian_day: float = Field(description="Julian Day (UT) of the exact phase")
    iso_utc: str = Field(description="ISO 8601 UTC datetime of the exact phase")
    sun: KerykeionPointModel = Field(description="Sun position at the phase")
    moon: KerykeionPointModel = Field(description="Moon position at the phase")


class LunationsCollectionModel(SubscriptableBaseModel):
    """Ordered list of lunations within a Julian Day range."""

    start_jd: float
    end_jd: float
    lunations: List[LunationModel]


# =============================================================================
# FACTORY
# =============================================================================


class LunationFinderFactory:
    """Find lunations within a date range, ordered chronologically.

    Example:
        >>> from kerykeion import LunationFinderFactory
        >>> result = LunationFinderFactory.from_iso_range("2026-01-01", "2026-12-31")
        >>> result.lunations[0].phase, result.lunations[0].iso_utc
    """

    @staticmethod
    def from_iso_range(
        start_date: str,
        end_date: str,
        phases: Optional[List[str]] = None,
        zodiac_type: ZodiacType = "Tropical",
        sidereal_mode: Optional[SiderealMode] = None,
    ) -> LunationsCollectionModel:
        """Find lunations between two ISO date(time) strings (treated as UTC).

        Args:
            start_date: ISO date or datetime, e.g. ``"2026-01-01"``.
            end_date: ISO date or datetime, e.g. ``"2026-12-31"``.
            phases: Optional subset of ``new``/``first_quarter``/``full``/``last_quarter``.
            zodiac_type: ``"Tropical"`` (default) or ``"Sidereal"``. Phase TIMES
                are the Sun-Moon elongation and are zodiac-independent (the
                ayanamsha cancels in the separation); only the reported Sun/Moon
                signs shift under a sidereal zodiac.
            sidereal_mode: Ayanamsha when ``zodiac_type='Sidereal'``.
        """
        return _native.lunations_from_iso_range(
            start=start_date,
            end=end_date,
            phases=phases,
            zodiac=zodiac_type,
            mode=sidereal_mode,
            path=moon_utils.EPHE_DATA_PATH,
            event_class=LunationModel,
            collection_class=LunationsCollectionModel,
        )

    @staticmethod
    def from_julian_day(
        start_jd: float,
        end_jd: float,
        phases: Optional[List[str]] = None,
        zodiac_type: ZodiacType = "Tropical",
        sidereal_mode: Optional[SiderealMode] = None,
    ) -> LunationsCollectionModel:
        """Find all requested lunations in ``[start_jd, end_jd]``.

        Args:
            start_jd: Julian Day (UT) range start.
            end_jd: Julian Day (UT) range end.
            phases: Optional subset of phase names. Defaults to all four.
            zodiac_type: ``"Tropical"`` (default) or ``"Sidereal"``. Phase TIMES
                are zodiac-independent; only the reported Sun/Moon signs shift.
            sidereal_mode: Ayanamsha when ``zodiac_type='Sidereal'``.

        Raises:
            KerykeionException: For an invalid zodiac configuration, or if the
                ephemeris backend fails mid-scan (most often a date outside the
                available ephemeris range); the scan never returns silently
                truncated results.
            ValueError: If a phase name is unknown, either Julian bound is
                non-finite, or the range is too large to scan.
        """
        return _native.lunations_from_julian_day(
            start=start_jd,
            end=end_jd,
            phases=phases,
            zodiac=zodiac_type,
            mode=sidereal_mode,
            path=moon_utils.EPHE_DATA_PATH,
            event_class=LunationModel,
            collection_class=LunationsCollectionModel,
        )
