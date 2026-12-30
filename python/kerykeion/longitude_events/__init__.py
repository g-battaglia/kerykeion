"""Search longitude contacts and half-open windows using the native sky engine."""

from typing import Literal

from pydantic import BaseModel, ConfigDict, Field

from kerykeion import _native
from kerykeion.schemas.literals import SiderealMode, ZodiacType
from kerykeion.schemas.models import SubscriptableBaseModel


class _Condition(BaseModel):
    """Reject misspelled geometry before invoking the engine."""

    model_config = ConfigDict(extra="forbid", allow_inf_nan=False)


class LongitudeCrossing(_Condition):
    """All passes through an absolute longitude, in degrees."""

    kind: Literal["crossing"] = "crossing"
    longitude: float = Field(ge=0, lt=360)


class LongitudeArc(_Condition):
    """Zodiacal arc in increasing order; 358 to 2 crosses the origin."""

    kind: Literal["arc"] = "arc"
    start: float = Field(ge=0, lt=360)
    end: float = Field(ge=0, lt=360)


class LongitudeAspect(_Condition):
    """Target a body name or a fixed longitude. Orb zero requests only contacts."""

    kind: Literal["aspect"] = "aspect"
    target: str | float
    angle: float = Field(ge=0, le=180)
    orb: float = Field(default=0, ge=0, le=180)


LongitudeCondition = LongitudeCrossing | LongitudeArc | LongitudeAspect


class LongitudeInstant(SubscriptableBaseModel):
    """UT Julian day and a UTC display label rounded to the nearest second."""

    jd: float
    iso_utc: str


class LongitudeContact(SubscriptableBaseModel):
    """A verified hit; speeds use degrees/day, position and residual use degrees."""

    at: LongitudeInstant
    longitude: float
    speed: float
    relative_speed: float
    tangent: bool
    residual: float


class LongitudePhase(SubscriptableBaseModel):
    """A part of an aspect window with monotonic angular error."""

    start_jd: float
    end_jd: float
    applying: bool


class LongitudeWindow(SubscriptableBaseModel):
    """A continuous stay; closest approach need not be an exact contact."""

    start: LongitudeInstant
    end: LongitudeInstant
    clipped_start: bool
    clipped_end: bool
    closest: LongitudeInstant | None
    minimum_orb: float | None
    phases: list[LongitudePhase]


class LongitudeEventsModel(SubscriptableBaseModel):
    """Ordered contacts and intervals on the requested half-open range."""

    start_jd: float
    end_jd: float
    contacts: list[LongitudeContact]
    windows: list[LongitudeWindow]


class LongitudeEventsFactory:
    """Search a named geocentric body without constructing a natal chart."""

    @staticmethod
    def from_iso_range(
        start_date: str,
        end_date: str,
        source: str,
        condition: LongitudeCondition,
        *,
        zodiac_type: ZodiacType = "Tropical",
        sidereal_mode: SiderealMode | None = None,
    ) -> LongitudeEventsModel:
        """Include the full final UTC day for date-only input; timestamps are exclusive."""
        return _search((start_date, end_date), source, condition, zodiac_type, sidereal_mode)

    @staticmethod
    def from_julian_day(
        start_jd: float,
        end_jd: float,
        source: str,
        condition: LongitudeCondition,
        *,
        zodiac_type: ZodiacType = "Tropical",
        sidereal_mode: SiderealMode | None = None,
    ) -> LongitudeEventsModel:
        """Search from start_jd inclusive to end_jd exclusive, both in UT."""
        return _search((start_jd, end_jd), source, condition, zodiac_type, sidereal_mode)


def _search(
    bounds: tuple[str, str] | tuple[float, float],
    source: str,
    condition: LongitudeCondition,
    zodiac: ZodiacType,
    mode: SiderealMode | None,
) -> LongitudeEventsModel:
    """Leave time conversion, geometry and ephemeris sessions to the native provider."""
    raw = _native.longitude_events(source, condition.model_dump_json(), bounds, zodiac, mode)
    return LongitudeEventsModel.model_validate_json(raw)
