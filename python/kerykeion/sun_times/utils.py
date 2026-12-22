# -*- coding: utf-8 -*-
"""
Low-level sun-event helpers for :class:`SunTimesFactory`.

The heavy astronomical work — locating sunrise and sunset with atmospheric
refraction — is delegated to the well-tested
:func:`kerykeion.moon_phase_details.utils.compute_sun_rise_set_ephe`, which calls
the active ephemeris backend's ``rise_trans`` routine. This module adds the thin
layer on top: timezone/Julian-Day bookkeeping, solar noon, day length, the polar
day / polar night discriminator, and civil/nautical/astronomical twilight. No
full astrological subject is built, so the computation stays cheap: three
``rise_trans`` calls for sunrise, sunset and the meridian transit (plus one
position lookup, and a fourth rise/set call on the transition days that need a
paired sunset re-searched) and up to six
more for the twilight crossings.
"""

from __future__ import annotations

from kerykeion import _native
from kerykeion.moon_phase_details import utils as moon_utils

from dataclasses import dataclass
from datetime import datetime, timedelta
from typing import Optional
from zoneinfo import ZoneInfo

from kerykeion.ephemeris_backend.backend import ephemeris_session, ephe
from kerykeion.moon_phase_details.utils import (
    compute_sun_rise_set_ephe,
    compute_sun_transit_ephe,
    configure_ephemeris_path,
)
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.utilities.core import (
    datetime_to_julian,
    is_ambiguous,
    is_nonexistent,
    julian_to_datetime,
    localize_naive,
    safe_timezone,
)


#: Centre-of-disc altitude that stands for "the apparent upper limb is on the
#: horizon", used ONLY by the polar-day/night discriminator below.
#:
#: It is the textbook 34' of refraction plus 16' of semidiameter. The rise/set
#: search itself does not use this number: it computes both terms for the day in
#: question — Bennett refraction at the pressure and temperature it is given, and
#: a semidiameter from the real Earth-Sun distance — which lands the centre at
#: about -0.827 deg, measured -0.822 to -0.831 over a year.
#:
#: The 0.006 deg gap is deliberate rather than an oversight, and small: the
#: discriminator only has to answer whether the Sun crosses the horizon AT ALL on
#: a given day, so its threshold matters only within a few hours of the first and
#: last day of a midnight-sun season. Matching it to the search would mean
#: recomputing refraction and distance just to classify a day, and would move the
#: boundary date by a fraction of a day at the very edge of the Arctic circle,
#: with no external reference to say which side is right.


@dataclass(frozen=True)
class SunEvents:
    """Raw sun-event results for a single civil day at one location.

    Instants are timezone-aware UTC ``datetime`` objects when present. On polar
    and boundary days, sunrise or sunset can be missing independently; derived
    solar noon and day length require a sunrise paired with a later sunset.
    """

    sunrise: Optional[datetime]
    sunset: Optional[datetime]
    solar_noon: Optional[datetime]
    day_length: Optional[timedelta]
    is_polar_day: bool
    is_polar_night: bool


@dataclass(frozen=True)
class TwilightEvents:
    """Civil/nautical/astronomical dawn and dusk for one civil day at a location.

    Each instant is a timezone-aware UTC ``datetime`` marking when the Sun's
    centre crosses the corresponding depression angle (-6 / -12 / -18 degrees) on
    the requested civil day, or ``None`` when that twilight does not occur — e.g.
    high-latitude summer where the Sun never sinks to -18 degrees, or polar day.
    Dawn is the morning (ascending) crossing, dusk the evening (descending) one.
    """

    civil_dawn: Optional[datetime]
    civil_dusk: Optional[datetime]
    nautical_dawn: Optional[datetime]
    nautical_dusk: Optional[datetime]
    astronomical_dawn: Optional[datetime]
    astronomical_dusk: Optional[datetime]


def resolve_timezone(tz_str: str) -> ZoneInfo:
    """Resolve an IANA timezone string, raising ``KerykeionException`` if invalid.

    A thin alias for :func:`kerykeion.utilities.core.safe_timezone`, kept as its own
    name because the timing factories import it from here. Delegating rather than
    re-implementing is the point: two wrappers around the same constructor drift
    apart on WHICH failures they wrap, and the gap is not hypothetical —
    ``AstrologicalSubjectModel.tz_str`` is ``Optional[str]`` (composite charts
    have no single zone), so ``None`` reaches this function and must come back out
    as the library's own exception rather than a raw ``TypeError``.

    Args:
        tz_str: IANA timezone identifier (e.g. ``"Europe/Rome"``).

    Returns:
        The corresponding ``ZoneInfo`` object.

    Raises:
        KerykeionException: If ``tz_str`` is not a usable IANA timezone key.
    """
    return _native.sun_times_resolve_zone(key=tz_str)


def localize_datetime(
    year: int,
    month: int,
    day: int,
    hour: int = 0,
    minute: int = 0,
    second: int = 0,
    *,
    tz: ZoneInfo,
) -> datetime:
    """Build a timezone-aware local ``datetime``, validating the inputs.

    These timing factories are anchored to civil (IANA) timezones, so they operate
    on the years Python's ``datetime`` can represent (1-9999 CE). Out-of-range
    years and impossible dates (e.g. 30 February) are reported as a clean
    ``KerykeionException`` rather than a raw ``ValueError``. Each extreme edge of
    the range is unsupported for one hemisphere of offsets: converting to UTC
    subtracts the offset, so an EAST-of-UTC zone drops 0001-01-01 below year 1
    and a WEST-of-UTC zone pushes 9999-12-31 past year 9999. Which edge fails is
    sign-dependent (see :func:`_unsupported_range_error`).

    Raises:
        KerykeionException: If the date/time is invalid or the year is unsupported.
    """
    return _native.sun_times_localize(
        year=year,
        month=month,
        day=day,
        hour=hour,
        minute=minute,
        second=second,
        tz=tz,
    )






def local_midnight_julian_day(year: int, month: int, day: int, tz: ZoneInfo) -> float:
    """Julian Day (UT) of the start of the local civil day for a date and timezone.

    ``rise_trans`` searches for the next rise/set *after* this instant, so seeding
    it with local midnight yields that civil day's sunrise and sunset. When local
    midnight does not exist (a DST spring-forward gap at 00:00) the civil day's
    actual first instant — the end of the gap — is used instead.

    Note:
        The local midnight is converted to UTC before the Julian Day conversion.
    """
    # _localize_civil_midnight has already proved this conversion is representable.
    return _native.sun_times_midnight(year=year, month=month, day=day, tz=tz)


def julian_day_to_utc(jd: float) -> datetime:
    """Convert a Julian Day (UT) to a timezone-aware UTC ``datetime``.

    Raises:
        KerykeionException: When the instant lies outside civil years 1 to 9999,
            which ``datetime`` cannot represent. A Moon scan that walks past
            9999-12-31 on the full-range ephemeris used to surface this as a raw
            ``ValueError`` from a public factory.
    """
    return _native.sun_times_utc(jd=jd)






def compute_sun_events(
    year: int, month: int, day: int, latitude: float, longitude: float, tz: ZoneInfo
) -> SunEvents:
    """Compute sunrise, sunset, solar noon, day length and polar flags.

    Args:
        year, month, day: Civil date in the supplied timezone.
        latitude: Observer latitude in degrees (north positive).
        longitude: Observer longitude in degrees (east positive).
        tz: Resolved ``ZoneInfo`` the civil date is anchored to.

    Returns:
        A :class:`SunEvents` with timezone-aware UTC instants (or ``None`` on
        polar day/night, in which case the relevant flag is set).

    Raises:
        KerykeionException: If the backend cannot evaluate the Sun, or returns no
            rise/set while the geometry is not polar (e.g. a date/location outside
            the backend's supported rise/set range).
    """
    return _native.sun_times_events(
        year=year,
        month=month,
        day=day,
        lat=latitude,
        lng=longitude,
        tz=tz,
        class_=SunEvents,
        path=moon_utils.EPHE_DATA_PATH,
        pressure=moon_utils.STANDARD_ATMOSPHERIC_PRESSURE_HPA,
        temperature=moon_utils.STANDARD_TEMPERATURE_CELSIUS,
    )




def compute_twilight_events(
    year: int, month: int, day: int, latitude: float, longitude: float, tz: ZoneInfo
) -> TwilightEvents:
    """Compute civil, nautical and astronomical dawn/dusk for a civil day.

    Dawn is the morning crossing (Sun ascending to the depression angle) and dusk
    the evening crossing (descending past it), at -6 / -12 / -18 degrees. Dawn is
    sought from local midnight, dusk from local noon so it is the evening crossing;
    an evening dusk can therefore land in the small hours of the next civil date
    (as the paired sunset can). Each instant is a timezone-aware UTC ``datetime``,
    or ``None`` when that twilight does not occur (polar / high-latitude geometry).

    Args:
        year, month, day: Civil date in the supplied timezone.
        latitude: Observer latitude in degrees (north positive).
        longitude: Observer longitude in degrees (east positive).
        tz: Resolved ``ZoneInfo`` the civil date is anchored to.

    Returns:
        A :class:`TwilightEvents` with the six dawn/dusk instants (each ``None``
        when the corresponding twilight does not occur on the civil day).
    """
    return _native.sun_times_twilight(
        year=year,
        month=month,
        day=day,
        lat=latitude,
        lng=longitude,
        tz=tz,
        class_=TwilightEvents,
        path=moon_utils.EPHE_DATA_PATH,
    )
