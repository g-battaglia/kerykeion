# -*- coding: utf-8 -*-
"""
Moon Phase Details Utilities

This module contains low-level astronomical helpers used by the
MoonPhaseDetailsFactory. All functions in this module are pure utilities:
they work with primitive types (floats, datetimes, etc.) and do not depend
on Pydantic models or application-level classes.

Responsibilities:
    - Time conversions (datetime <-> Julian Day)
    - Sidereal time computation
    - Coordinate transformations (equatorial -> horizontal)
    - Precise rise/set calculation (Sun, Moon) via LibEphemeris
    - Global solar and lunar eclipse search via LibEphemeris

These helpers keep the main factory module focused on building domain models
and orchestrating the overall moon phase context, while encapsulating the
astronomical and numerical details here.
"""

from __future__ import annotations

from kerykeion import _native

from datetime import datetime
from typing import Optional
from kerykeion.ephemeris_backend.backend import ephe, EPHE_DATA_PATH
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.utilities.core import wrap_180



# ---------------------------------------------------------------------------
# Ephemeris compatibility shims and constants
# ---------------------------------------------------------------------------

# Providers may expose eclipse flags with or without the SE_ prefix.
ECL_TOTAL = 4
ECL_ANNULAR_TOTAL = 32
ECL_ANNULAR = 8
ECL_PARTIAL = 16
ECL_PENUMBRAL = 64

# Distance unit conversion: Astronomical Unit to kilometers.
# IAU 2012 nominal value: 1 AU = 149,597,870.700 km exactly
# Source: https://www.iau.org/static/resolutions/IAU2012_English.pdf
AU_KM = 149597870.7

# Standard meteorological conditions at sea level for atmospheric refraction calculations
# Used by LibEphemeris rise/set routines to compute apparent horizon
# Source: Standard atmosphere (ISO 2533:1975)
STANDARD_ATMOSPHERIC_PRESSURE_HPA = 1013.25  # hectopascals (sea level)
STANDARD_TEMPERATURE_CELSIUS = 15.0  # degrees Celsius


def safe_parse_iso_datetime(value: Optional[str]) -> datetime:
    """
    Parse an ISO formatted datetime string into an aware UTC datetime.

    This helper is tolerant about the *format*:
        - Accepts both standard ISO strings and those ending with 'Z'
        - Treats naive datetimes as UTC

    It is strict about *invalid input*: an empty or unparseable value raises
    a :class:`KerykeionException` instead of silently falling back to the
    current UTC time, which produced a plausible-looking but wrong result
    downstream.

    Raises:
        KerykeionException: If ``value`` is empty/None or not a valid ISO
            datetime string.
    """
    return _native.moon_parse_iso(value=value)


def describe_solar_eclipse_type(retflag: int) -> str:
    """
    Map eclipse flags to a human-readable solar eclipse type.
    """
    return _native.moon_solar_type(
        flags=retflag,
        bits=(ECL_TOTAL, ECL_ANNULAR_TOTAL, ECL_ANNULAR, ECL_PARTIAL),
    )


def describe_lunar_eclipse_type(retflag: int) -> str:
    """
    Map eclipse flags to a human-readable lunar eclipse type.
    """
    return _native.moon_lunar_type(flags=retflag, bits=(ECL_TOTAL, ECL_PARTIAL, ECL_PENUMBRAL))


def configure_ephemeris_path() -> int:
    """
    Configure the backend path and base flags for legacy calculation helpers.

    Native defaults preserve discovery and reuse open readers.
    An active native session retains its explicit path selection. Calls outside
    a session use the adapter's shared path-ownership rules.

    Prefer ``kerykeion.ephemeris_backend.backend.ephemeris_session`` for new code;
    it handles path setup, locking, and cleanup in one place.

    Returns:
        int: Base iflag (FLG_SWIEPH) to be used in ephe.calc_ut-style functions.
    """
    return _native.moon_configure_path(path=EPHE_DATA_PATH)


def compute_next_solar_eclipse_jd(jd_start: float) -> Optional[tuple[int, float]]:
    """
    Compute the next global solar eclipse after the given Julian day.

    Uses LibEphemeris to find the next solar eclipse visible anywhere on Earth.

    Args:
        jd_start: Starting Julian Day in Universal Time (UT).

    Returns:
        Optional[tuple[int, float]]: (retflag, eclipse_jd) where:
            - retflag: Eclipse type flags (e.g. SE_ECL_TOTAL, SE_ECL_PARTIAL)
            - eclipse_jd: Julian Day of maximum eclipse in UT
            Returns None if calculation fails or no eclipse found.

    Examples:
        >>> from kerykeion.utilities.core import datetime_to_julian
        >>> jd = datetime_to_julian(datetime(2025, 1, 1, tzinfo=timezone.utc))
        >>> result = compute_next_solar_eclipse_jd(jd)
        >>> if result:
        ...     retflag, eclipse_jd = result
        ...     eclipse_type = describe_solar_eclipse_type(retflag)
    """
    return _native.moon_eclipse(jd=jd_start, solar=True, path=EPHE_DATA_PATH)


def compute_next_lunar_eclipse_jd(jd_start: float) -> Optional[tuple[int, float]]:
    """
    Compute the next global lunar eclipse after the given Julian day.

    Uses LibEphemeris to find the next lunar eclipse visible anywhere on Earth.

    Args:
        jd_start: Starting Julian Day in Universal Time (UT).

    Returns:
        Optional[tuple[int, float]]: (retflag, eclipse_jd) where:
            - retflag: Eclipse type flags (e.g. SE_ECL_TOTAL, SE_ECL_PARTIAL)
            - eclipse_jd: Julian Day of maximum eclipse in UT
            Returns None if calculation fails or no eclipse found.

    Examples:
        >>> from kerykeion.utilities.core import datetime_to_julian
        >>> jd = datetime_to_julian(datetime(2025, 1, 1, tzinfo=timezone.utc))
        >>> result = compute_next_lunar_eclipse_jd(jd)
        >>> if result:
        ...     retflag, eclipse_jd = result
        ...     eclipse_type = describe_lunar_eclipse_type(retflag)
    """
    return _native.moon_eclipse(jd=jd_start, solar=False, path=EPHE_DATA_PATH)


def compute_sun_transit_ephe(
    jd_start: float,
    latitude: float,
    longitude: float,
) -> Optional[float]:
    """
    Compute the Sun's next upper meridian transit — true local noon.

    This is the instant the Sun crosses the observer's meridian, i.e. the moment
    it is highest in the sky. It is NOT the midpoint between sunrise and sunset:
    the two coincide only when the declination is stationary. Away from the
    solstices the midpoint drifts, and it drifts further the higher the latitude
    (measured against this function: +21 s at Rome on the equinox, +34 s at
    Ushuaia, +62 s at Reykjavik) — while at a longitude far from its timezone
    the midpoint can land on the wrong civil day altogether.

    A transit is a pure hour-angle search, so unlike rise/set it has no horizon,
    no disc and no refraction: `atpress`/`attemp` are accepted by the backend and
    ignored on this path, and the geocentric place is the correct one (diurnal
    parallax displaces a body in altitude only, leaving the hour angle intact).
    It also exists on days when rise and set do not — the Sun still culminates
    during polar night — which is why the caller must not gate it on them.

    Args:
        jd_start: Julian Day (UT) to search forward from, normally local midnight.
        latitude: Observer latitude in degrees.
        longitude: Observer longitude in degrees.

    Returns:
        The transit instant as a Julian Day, or ``None`` if the backend could not
        produce one.
    """
    return _native.moon_transit(
        jd=jd_start,
        latitude=latitude,
        longitude=longitude,
        path=EPHE_DATA_PATH,
    )


def compute_rise_set_ephe(
    jd_midnight: float,
    latitude: float,
    longitude: float,
    body: Optional[int] = None,
) -> tuple[Optional[float], Optional[float]]:
    """
    Compute precise rise and set times via the backend's `rise_trans`.

    This helper delegates the heavy lifting to the backend's dedicated
    rise/transit routines, avoiding any custom numerical search logic.

    The event is the apparent UPPER LIMB on the horizon under a standard
    atmosphere (1013.25 hPa, 15 degrees C), which leaves the Sun's geometric
    centre near -0.83 degrees. That is deliberately a different question from
    ``AstrologicalSubjectModel.is_diurnal``, which tests the geometric centre
    against the true horizon: within a few minutes of the event the two
    legitimately disagree, by 3.3 min at the equator and 10 min at 70 degrees.

    The same convention is what makes the Moon's answer the one an almanac
    prints: the backend adds the topocentric horizontal parallax for it, so the
    moonrise is the moment the upper limb clears the horizon for an observer on
    the ground, not for one at the Earth's centre.

    Args:
        jd_midnight: Julian Day at the start of the *local* civil day,
            expressed in UT (i.e. the Julian day of local midnight converted
            to UTC). The backend will search for events around this time.
        latitude: Observer latitude in degrees.
        longitude: Observer longitude in degrees.
        body: Backend body id to rise and set. Defaults to ``ephe.SUN``
            (resolved at call time, not at import, so a patched backend is
            honoured). ``ephe.MOON`` gives moonrise/moonset.

    Returns:
        tuple[Optional[float], Optional[float]]: (rise_jd, set_jd)
            Returns None for each event the backend does not find after
            ``jd_midnight`` at all (polar day/night). Note that a returned
            instant is only guaranteed to be the NEXT event: for the Moon,
            which is ~50 minutes later each day, it routinely falls on the
            following civil day, and the caller decides whether that still
            counts as this day's moonrise.
    """
    return _native.moon_rise_set(
        jd=jd_midnight,
        latitude=latitude,
        longitude=longitude,
        body=body,
        path=EPHE_DATA_PATH,
        pressure=STANDARD_ATMOSPHERIC_PRESSURE_HPA,
        temperature=STANDARD_TEMPERATURE_CELSIUS,
    )


def compute_sun_rise_set_ephe(
    jd_midnight: float,
    latitude: float,
    longitude: float,
) -> tuple[Optional[float], Optional[float]]:
    """
    Compute precise sunrise and sunset times via the backend's `rise_trans`.

    Backwards-compatible alias kept for the Sun, which is the case with callers
    (and patch targets) already in the wild. It forwards to
    :func:`compute_rise_set_ephe` with no body argument, so the Sun's answer is
    the same call it always was, byte for byte — pressure, temperature, flags
    and refracted upper limb included.

    Args:
        jd_midnight: Julian Day at the start of the *local* civil day, in UT.
        latitude: Observer latitude in degrees.
        longitude: Observer longitude in degrees.

    Returns:
        tuple[Optional[float], Optional[float]]: (sunrise_jd, sunset_jd)
            Returns None for each event that doesn't occur on this day (polar day/night).
    """
    return _native.moon_rise_set(
        jd=jd_midnight,
        latitude=latitude,
        longitude=longitude,
        body=None,
        path=EPHE_DATA_PATH,
        pressure=STANDARD_ATMOSPHERIC_PRESSURE_HPA,
        temperature=STANDARD_TEMPERATURE_CELSIUS,
    )


def compute_lunar_phase_jd(
    jd_start: float,
    target_angle: float,
    forward: bool = True,
) -> Optional[float]:
    """
    Compute exact Julian Day when Sun-Moon longitudinal angle reaches target value.

    Uses binary search with LibEphemeris for maximum precision (~1 second),
    replacing the mean synodic month approximation. The bracketing walk covers
    up to ±31 days from jd_start, enough for any same-phase spacing.

    Args:
        jd_start: Starting Julian Day in Universal Time (UT).
        target_angle: Target Sun-Moon ecliptic longitudinal separation in degrees [0, 360).
            Common values:
                - 0° = New Moon (Sun and Moon aligned)
                - 90° = First Quarter (Moon 90° east of Sun)
                - 180° = Full Moon (Moon opposite Sun)
                - 270° = Last Quarter (Moon 90° west of Sun)
        forward: If True, find the first occurrence after jd_start; if False,
            find the most recent occurrence at or before jd_start.

    Returns:
        Julian Day (UT) when the phase angle is reached with ~1 second precision,
        or None if calculation fails or phase is not found within the ±31 day search window.

    Examples:
        >>> # Find next Full Moon after Jan 1, 2025
        >>> from kerykeion.utilities.core import datetime_to_julian, julian_to_datetime
        >>> jd = datetime_to_julian(datetime(2025, 1, 1, tzinfo=timezone.utc))
        >>> full_moon_jd = compute_lunar_phase_jd(jd, 180.0, forward=True)
        >>> if full_moon_jd:
        ...     full_moon_dt = julian_to_datetime(full_moon_jd)
        ...     print(f"Next Full Moon: {full_moon_dt}")
    """
    return _native.moon_phase_jd(
        jd=jd_start,
        target=target_angle,
        forward=forward,
        path=EPHE_DATA_PATH,
    )


def greenwich_mean_sidereal_time(jd_ut: float) -> float:
    """
    Compute Greenwich Mean Sidereal Time in hours.
    """
    return _native.moon_gmst(jd=jd_ut)


def equatorial_to_horizontal(
    ra_deg: float,
    dec_deg: float,
    jd_ut: float,
    latitude: float,
    longitude: float,
) -> tuple[float, float]:
    """
    Convert equatorial coordinates (RA, Dec) to horizontal coordinates (alt, az).

    Uses standard astronomical formulas for coordinate transformation based on
    the observer's location and the local sidereal time.

    Args:
        ra_deg: Right ascension in degrees.
        dec_deg: Declination in degrees.
        jd_ut: Julian Day in UT.
        latitude: Observer latitude in degrees.
        longitude: Observer longitude in degrees.

    Returns:
        tuple[float, float]: (altitude_degrees, azimuth_degrees).
    """
    # Convert RA to hours and angles to radians for spherical trigonometry
    return _native.moon_horizontal(
        ra=ra_deg,
        dec=dec_deg,
        jd=jd_ut,
        lat=latitude,
        lng=longitude,
    )


def compute_sun_position(
    jd_ut: float,
    latitude: float,
    longitude: float,
) -> tuple[Optional[float], Optional[float], Optional[float]]:
    """
    Compute apparent Sun altitude, azimuth and distance using LibEphemeris.

    Returns:
        tuple[Optional[float], Optional[float], Optional[float]]:
            (altitude_deg, azimuth_deg, distance_km)
    """
    return _native.moon_sun_position(
        jd=jd_ut,
        lat=latitude,
        lng=longitude,
        path=EPHE_DATA_PATH,
        au=AU_KM,
    )


__all__ = [
    "safe_parse_iso_datetime",
    "describe_solar_eclipse_type",
    "describe_lunar_eclipse_type",
    "configure_ephemeris_path",
    "compute_next_solar_eclipse_jd",
    "compute_next_lunar_eclipse_jd",
    "compute_rise_set_ephe",
    "compute_sun_rise_set_ephe",
    "compute_sun_transit_ephe",
    "compute_lunar_phase_jd",
    "greenwich_mean_sidereal_time",
    "equatorial_to_horizontal",
    "compute_sun_position",
]
