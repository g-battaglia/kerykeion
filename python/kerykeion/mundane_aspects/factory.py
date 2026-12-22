# -*- coding: utf-8 -*-
"""Find exact mundane (transiting-to-transiting) aspects over a date range.

A printed astrological calendar's *aspectarian* lists the instant each aspect
between two moving bodies perfects. This factory produces exactly that: every
exact planet-to-planet aspect within a range, with its Julian Day / ISO UTC
timestamp and both bodies' zodiacal state at the event.

Aspect *times* are zodiac-independent (an ayanamsha shifts both longitudes
equally, leaving their separation unchanged); the reported longitudes and signs
follow the requested zodiac.

Native functions used (via :mod:`.utils`):
    - ephe.calc_ut(jd, planet_id, iflag)
"""

from __future__ import annotations

from datetime import datetime, timezone
from typing import Dict, List, Optional, Tuple

from pydantic import Field

from kerykeion import _native
from kerykeion.ephemeris_backend.backend import ephe, ephemeris_session
from kerykeion.mundane_aspects.utils import (
    MundaneAspectEvent,
    scan_mundane_aspects,
)
from kerykeion.predictive.utils import (
    is_iso_date_only,
    validate_julian_bounds,
    validate_julian_day,
)
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.schemas.literals import SIGN_CODES, SiderealMode, Sign, ZodiacType
from kerykeion.schemas.models import SubscriptableBaseModel
from kerykeion.settings.chart_defaults import DEFAULT_CHART_ASPECTS_SETTINGS
from kerykeion.settings.config_constants import POINT_NUMBER_MAP
from kerykeion.utilities import datetime_to_julian


# =============================================================================
# MODELS
# =============================================================================


class MundaneAspectModel(SubscriptableBaseModel):
    """A single exact mundane aspect between two transiting bodies."""

    point_a: str = Field(description="First body (canonical fast-to-slow order)")
    point_b: str = Field(description="Second body")
    aspect: str = Field(description="Aspect name, e.g. 'square'")
    aspect_degrees: float = Field(description="The aspect's exact angle in degrees")
    julian_day: float = Field(description="Julian Day (UT) of the exact perfection")
    iso_utc: str = Field(description="ISO 8601 UTC datetime of the exact perfection")
    point_a_longitude: float = Field(
        description="Ecliptic longitude of point_a at the event (requested zodiac)"
    )
    point_b_longitude: float = Field(
        description="Ecliptic longitude of point_b at the event (requested zodiac)"
    )
    point_a_sign: Sign = Field(description="Sign of point_a at the event")
    point_b_sign: Sign = Field(description="Sign of point_b at the event")
    point_a_retrograde: bool = Field(
        description="True if point_a is retrograde at the event"
    )
    point_b_retrograde: bool = Field(
        description="True if point_b is retrograde at the event"
    )


class MundaneAspectsCollectionModel(SubscriptableBaseModel):
    """Ordered list of mundane aspects within a Julian Day range."""

    start_jd: float
    end_jd: float
    aspects: List[MundaneAspectModel]


# =============================================================================
# FACTORY
# =============================================================================


class MundaneAspectFactory:
    """Find exact mundane (planet-to-planet) aspects within a date range.

    Example:
        >>> from kerykeion import MundaneAspectFactory
        >>> result = MundaneAspectFactory.from_iso_range("2020-12-01", "2020-12-31")
        >>> [(a.point_a, a.aspect, a.point_b) for a in result.aspects if a.point_a == "Jupiter"]
        [('Jupiter', 'conjunction', 'Saturn')]
    """

    @staticmethod
    def from_iso_range(
        start_date: str,
        end_date: str,
        points: Optional[List[str]] = None,
        aspects: Optional[List[str]] = None,
        zodiac_type: ZodiacType = "Tropical",
        sidereal_mode: Optional[SiderealMode] = None,
    ) -> MundaneAspectsCollectionModel:
        """Find mundane aspects between two ISO date(time) strings (treated as UTC).

        Args:
            start_date: ISO date or datetime, e.g. ``"2026-01-01"``.
            end_date: ISO date or datetime; a date-only value means "through the
                end of that UTC day".
            points: Optional subset of body names. Defaults to Sun..Pluto
                (Moon excluded unless explicitly requested).
            aspects: Optional aspect names. Defaults to the five Ptolemaic
                majors (conjunction, sextile, square, trine, opposition).
            zodiac_type: ``"Tropical"`` (default) or ``"Sidereal"``. Event times
                are zodiac-independent; longitudes/signs follow the request.
            sidereal_mode: Ayanamsha when ``zodiac_type='Sidereal'``.
        """
        return _native.mundane_from_iso_range(
            start=start_date,
            end=end_date,
            points=points,
            aspects=aspects,
            zodiac=zodiac_type,
            mode=sidereal_mode,
            event_class=MundaneAspectModel,
            collection_class=MundaneAspectsCollectionModel,
        )

    @staticmethod
    def from_julian_day(
        start_jd: float,
        end_jd: float,
        points: Optional[List[str]] = None,
        aspects: Optional[List[str]] = None,
        zodiac_type: ZodiacType = "Tropical",
        sidereal_mode: Optional[SiderealMode] = None,
    ) -> MundaneAspectsCollectionModel:
        """Find all mundane aspects in ``[start_jd, end_jd]``, ordered chronologically.

        Raises:
            KerykeionException: For an invalid zodiac configuration, or if the
                ephemeris backend fails mid-scan (most often a date outside the
                available ephemeris range).
            ValueError: If a body/aspect name is unknown, either Julian bound
                is non-finite, or the range is too large to scan.
        """
        return _native.mundane_from_julian_day(
            start=start_jd,
            end=end_jd,
            points=points,
            aspects=aspects,
            zodiac=zodiac_type,
            mode=sidereal_mode,
            event_class=MundaneAspectModel,
            collection_class=MundaneAspectsCollectionModel,
        )
