"""Find zodiac sign ingresses (a planet crossing a 30° boundary) over a range.

An *ingress* is the instant a body crosses from one zodiac sign into the next —
its ecliptic longitude passes a multiple of 30°. A retrograde planet near a sign
boundary can cross it more than once (forward, back, forward); each crossing is a
real ingress and is reported.

The factory samples longitude via ``ephe.calc_ut`` across the range and,
whenever the sign index changes between two samples, bisects to the exact 30°
crossing. The per-planet step (see ``_PLANET_STEP_DAYS``) keeps every body well
below one sign per step, so no boundary is skipped.

Native functions used:
    - ephe.calc_ut(jd, planet_id, session_flags)

The native core owns scanning, bisection and folding; these Python callables
retain signatures, canonical model declarations and direct private bindings.
"""

from __future__ import annotations

# Source annotation spellings and import aliases preserve public declarations.
# ruff: noqa: PLC0414, UP006, UP035, UP045
import logging
from datetime import date as date
from datetime import datetime as datetime
from datetime import timezone as timezone
from typing import List, Literal, Optional

from pydantic import Field

from kerykeion import _native
from kerykeion.ephemeris_backend.backend import ephe as ephe
from kerykeion.ephemeris_backend.backend import ephemeris_session as ephemeris_session
from kerykeion.predictive.utils import is_iso_date_only as is_iso_date_only
from kerykeion.predictive.utils import validate_julian_bounds as validate_julian_bounds
from kerykeion.predictive.utils import validate_julian_day as validate_julian_day
from kerykeion.schemas.exceptions import KerykeionException as KerykeionException
from kerykeion.schemas.literals import SiderealMode as SiderealMode
from kerykeion.schemas.literals import ZodiacType as ZodiacType
from kerykeion.schemas.models import SubscriptableBaseModel as SubscriptableBaseModel
from kerykeion.settings.config_constants import POINT_NUMBER_MAP as POINT_NUMBER_MAP
from kerykeion.utilities import (
    datetime_to_julian as datetime_to_julian,
)
from kerykeion.utilities import (
    get_kerykeion_point_from_degree as get_kerykeion_point_from_degree,
)
from kerykeion.utilities import (
    wrap_180 as wrap_180,
)


# Default set: Sun..Pluto. The Moon is opt-in — ~13 ingresses/month is noise for
# most use cases — but accepted when explicitly requested. Names match
# kerykeion's AstrologicalPoint vocabulary.

# Valid request vocabulary includes the Moon (opt-in).

# Sampling step (days), sized per planet. Two constraints: (a) never jump a
# whole sign at peak speed (trivially satisfied — even Mercury moves < 7°/step),
# and (b) never outrun a there-and-back boundary excursion near a station: an
# excursion penetrating δ degrees past a boundary lasts ~2*sqrt(2δ/accel), so
# with step ≤ that duration a sampled endpoint lands inside the excursion and
# the sign change is seen directly. The steps below keep the guaranteed-catch
# penetration threshold at or below the old uniform half-day step's (~0.003°
# for Mercury): slower bodies accelerate away from stations far more gently, so
# their excursions last days-to-weeks and tolerate much coarser sampling.
# Unlisted bodies fall back to the Moon-safe half-day step.
# Bisection to ~0.02 s on the widest (7-day) bracket — the ISO output is
# rounded to the second, so further halvings buy nothing.
# Backstop on per-planet samples per scan (~2700 years at the finest half-day
# step, proportionally longer for slow-body-only requests). Ranges that would
# exceed it are rejected explicitly rather than silently truncated.
# A planet can cross a boundary, station, and cross back within one sampling
# interval (both endpoints in the same sign). When the midpoint reveals a hidden
# sign, the interval is subdivided down to this resolution to catch both hits.


# =============================================================================
# MODELS
# =============================================================================


SeasonMarker = Literal[
    "march_equinox", "june_solstice", "september_equinox", "december_solstice"
]

# Sun crossing a cardinal (tropical) boundary IS the astronomical season
# definition. Month-based names stay hemisphere-neutral — "march_equinox" is
# spring in the north and autumn in the south; consumers localize.


class IngressModel(SubscriptableBaseModel):
    """A single zodiac sign ingress (30° boundary crossing)."""

    planet: str = Field(
        description="Planet name (kerykeion AstrologicalPoint vocabulary)"
    )
    julian_day: float = Field(description="Julian Day (UT) of the exact ingress")
    iso_utc: str = Field(description="ISO 8601 UTC datetime of the exact ingress")
    sign: str = Field(description="Sign being entered")
    sign_num: int = Field(description="Entered sign number (0=Aries)")
    from_sign: str = Field(description="Sign being left")
    from_sign_num: int = Field(description="Left sign number (0=Aries)")
    retrograde: bool = Field(
        description="True if the ingress occurs in retrograde motion"
    )
    ecliptic_longitude: float = Field(description="The 30° boundary crossed (0-360)")
    season_marker: Optional[SeasonMarker] = Field(
        default=None,
        description=(
            "Set on Sun ingresses at the cardinal boundaries (0/90/180/270°): "
            "the equinox/solstice this ingress marks. Hemisphere-neutral names."
        ),
    )


class SignIngressesCollectionModel(SubscriptableBaseModel):
    """Ordered list of sign ingresses within a Julian Day range."""

    start_jd: float
    end_jd: float
    ingresses: List[IngressModel]


class SignPeriodModel(SubscriptableBaseModel):
    """One stay of a planet in a sign, clipped to the requested range.

    Consecutive periods of the same planet are contiguous (``end`` of one is
    the ``start`` of the next — the ingress instant) and together cover the
    whole range. The clip flags say whether a bound is the range edge rather
    than a real ingress.
    """

    planet: str = Field(
        description="Planet name (kerykeion AstrologicalPoint vocabulary)"
    )
    sign: str = Field(description="Sign the planet is in")
    sign_num: int = Field(description="Sign number (0=Aries)")
    start_jd: float = Field(
        description="Julian Day (UT) the stay begins (clipped to the range start)"
    )
    end_jd: float = Field(
        description="Julian Day (UT) the stay ends (clipped to the range end)"
    )
    start: str = Field(description="ISO 8601 UTC of start_jd")
    end: str = Field(description="ISO 8601 UTC of end_jd")
    start_clipped: bool = Field(
        description="True when the sign was entered before the range"
    )
    end_clipped: bool = Field(description="True when the sign is left after the range")


class SignPeriodsCollectionModel(SubscriptableBaseModel):
    """Sign stays of every requested planet across a Julian Day range."""

    start_jd: float
    end_jd: float
    periods: List[SignPeriodModel]


# An ingress within the solver's own resolution of a range bound IS that bound:
# the stay it opens or closes meets the bound unclipped, and no hair-thin stay
# is emitted on the far side of it. A twentieth of a second is ten times the
# widest bisection error (a 7-day bracket halved 27 times: ~2 ms) and still
# twenty times finer than the second the ISO output resolves — so it absorbs
# the solver's error and nothing else: a crossing half a second inside the
# range is a real boundary and stays one.


# =============================================================================
# FACTORY
# =============================================================================


class SignIngressFactory:
    """Find zodiac sign ingresses within a date range, ordered chronologically.

    Example:
        >>> from kerykeion import SignIngressFactory
        >>> result = SignIngressFactory.from_iso_range("2026-01-01", "2026-12-31")
        >>> result.ingresses[0].planet, result.ingresses[0].sign
    """

    @staticmethod
    def from_iso_range(
        start_date: str,
        end_date: str,
        planets: Optional[List[str]] = None,
        zodiac_type: ZodiacType = "Tropical",
        sidereal_mode: Optional[SiderealMode] = None,
    ) -> SignIngressesCollectionModel:
        """Find ingresses between two ISO date(time) strings (treated as UTC).

        Args:
            start_date: ISO date or datetime, e.g. ``"2026-01-01"``.
            end_date: ISO date or datetime, e.g. ``"2026-12-31"``.
            planets: Optional subset of planet names. Defaults to Sun..Pluto
                (Moon excluded unless explicitly requested).
            zodiac_type: ``"Tropical"`` (default) or ``"Sidereal"``. A sidereal
                scan reports sidereal signs and its ingress TIMES shift (the
                boundary is ~24° away); ``season_marker`` is tropical-only and
                is ``None`` on every sidereal ingress.
            sidereal_mode: Ayanamsha when ``zodiac_type='Sidereal'``.
        """
        return _native.sign_ingresses_from_iso_range(
            start=start_date, end=end_date, planets=planets, zodiac=zodiac_type, mode=sidereal_mode, result_type=SignIngressesCollectionModel
        )

    @staticmethod
    def from_julian_day(
        start_jd: float,
        end_jd: float,
        planets: Optional[List[str]] = None,
        zodiac_type: ZodiacType = "Tropical",
        sidereal_mode: Optional[SiderealMode] = None,
    ) -> SignIngressesCollectionModel:
        """Find all sign ingresses in ``[start_jd, end_jd]``, ordered chronologically.

        Args:
            start_jd: Julian Day (UT) range start.
            end_jd: Julian Day (UT) range end.
            planets: Optional subset of planet names. Defaults to Sun..Pluto.
            zodiac_type: ``"Tropical"`` (default) or ``"Sidereal"``. Sidereal
                ingress TIMES shift with the ayanamsha; ``season_marker`` is
                tropical-only.
            sidereal_mode: Ayanamsha when ``zodiac_type='Sidereal'``.

        Raises:
            KerykeionException: For an invalid zodiac configuration, or if the
                ephemeris backend fails mid-scan (most often a date outside the
                available ephemeris range); the scan never returns silently
                truncated results.
            ValueError: If a planet name is unknown, either Julian bound is
                non-finite, or the range is too large to scan.
        """
        return _native.sign_ingresses_from_julian_day(
            start=start_jd, end=end_jd, planets=planets, zodiac=zodiac_type, mode=sidereal_mode, result_type=SignIngressesCollectionModel
        )

    @staticmethod
    def sign_periods_from_iso_range(
        start_date: str,
        end_date: str,
        planets: Optional[List[str]] = None,
        zodiac_type: ZodiacType = "Tropical",
        sidereal_mode: Optional[SiderealMode] = None,
    ) -> SignPeriodsCollectionModel:
        """Where each planet is, sign by sign, between two ISO date(time) strings.

        Same arguments as :meth:`from_iso_range`. The Moon is opt-in here too
        (``planets=[..., "Moon"]``).
        """
        return _native.sign_periods_from_iso_range(
            start=start_date, end=end_date, planets=planets, zodiac=zodiac_type, mode=sidereal_mode, result_type=SignPeriodsCollectionModel
        )

    @staticmethod
    def sign_periods_from_julian_day(
        start_jd: float,
        end_jd: float,
        planets: Optional[List[str]] = None,
        zodiac_type: ZodiacType = "Tropical",
        sidereal_mode: Optional[SiderealMode] = None,
    ) -> SignPeriodsCollectionModel:
        """Sign stays of each planet across ``[start_jd, end_jd]``, clipped to it.

        The sign at the range start is read in the same ephemeris session (same
        zodiac frame) as the ingress scan, so the first period and the
        ingresses that follow it can never disagree — a sidereal request gets
        sidereal stays with sidereal ingress instants. Per planet the periods
        are contiguous and ordered; an empty or inverted range yields none.

        The in-range instants are exactly those :meth:`from_julian_day` reports
        for the same range. The scan also looks a solver's resolution (a
        twentieth of a second) beyond either bound: a range that starts or ends
        on an ingress — on an instant this factory reported, which bisection
        leaves a few milliseconds off the true crossing — opens or closes the
        stay there unclipped instead of emitting a hair-thin stay on the wrong
        side of the crossing. An ingress any farther from a bound, inside or
        outside the range, is what it is: a boundary or not in range. Beyond
        that sliver nothing is searched outside the range.

        Raises:
            KerykeionException / ValueError: as :meth:`from_julian_day`.
        """
        return _native.sign_periods_from_julian_day(
            start=start_jd, end=end_jd, planets=planets, zodiac=zodiac_type, mode=sidereal_mode, result_type=SignPeriodsCollectionModel
        )
