# -*- coding: utf-8 -*-
"""
Astrological Subject Factory Module

This module provides factory classes for creating astrological subjects with comprehensive
astrological calculations including planetary positions, house cusps, aspects, and various
astrological points.

The main factory class AstrologicalSubjectFactory offers multiple creation methods for
different initialization scenarios, supporting both online and offline calculation modes,
various zodiac systems (Tropical/Sidereal), house systems, and coordinate perspectives.

Key Features:
    - Planetary position calculations for all traditional and modern planets
    - House cusp calculations with multiple house systems
    - Lunar nodes, Lilith points, asteroids, and trans-Neptunian objects
    - Arabic parts (lots) calculations
    - Fixed star positions
    - Automatic location data fetching via GeoNames API
    - Comprehensive timezone and coordinate handling
    - Flexible point selection for performance optimization

Classes:
    ChartConfiguration: Configuration settings for astrological calculations
    LocationData: Geographical location information and utilities
    AstrologicalSubjectFactory: Main factory for creating astrological subjects

Author: Giacomo Battaglia
Copyright: (C) 2025 Kerykeion Project
License: AGPL-3.0
"""

import logging
import math
from contextlib import contextmanager
from dataclasses import dataclass, field  # noqa: F401 - pinned public import alias
from datetime import datetime, timedelta, timezone  # noqa: F401 - live native offset alias
from functools import partial as partial
from os import getenv
from pathlib import Path
from typing import Any, Callable, Dict, Iterator, List, Optional, cast  # noqa: F401 - Source public import aliases
from typing import get_args

from kerykeion import _native
from kerykeion.geonames.fetcher import FetchGeonames as FetchGeonames
from kerykeion.schemas import PointType as PointType
from kerykeion.utilities.core import get_kerykeion_point_from_degree, get_planet_house, calculate_moon_phase, datetime_to_julian, format_ancient_iso, safe_timezone, localize_naive_with_longitude_lmt, utc_to_local_with_longitude_lmt, normalize_longitude, validate_latitude, normalize_zodiac_type
from kerykeion.ephemeris_backend.backend import BACKEND_NAME, EPHE_DATA_PATH, ephe, ephemeris_session, houses_ex2_with_polar_fallback_ex, houses_ring_with_polar_fallback
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.settings.config_constants import (
    DEFAULT_ACTIVE_POINTS,
    STANDARD_PLANETS as _STANDARD_PLANETS_CANONICAL,
)
from kerykeion.schemas.literals import (
    AstrologicalPoint,
    Houses,  # noqa: F401 - live source house-name declaration
    HousesSystemIdentifier,
    PerspectiveType,
    SiderealMode,
    ZodiacType,
)
from kerykeion.schemas.models import AstrologicalSubjectModel, KerykeionPointModel  # noqa: F401 -- current native nominal point alias

logger = logging.getLogger("kerykeion.astrological_subject.factory")


#: Default house system. Matches the pinned factory's
#: ``DEFAULT_HOUSES_SYSTEM_IDENTIFIER`` ("P", Placidus); the byte-identical
#: ephemeris-data factory imports it from this module.
DEFAULT_HOUSES_SYSTEM_IDENTIFIER: HousesSystemIdentifier = "P"
#: Default zodiac. Matches the pinned factory's ``DEFAULT_ZODIAC_TYPE``.
DEFAULT_ZODIAC_TYPE: ZodiacType = "Tropical"
#: Default perspective. Matches the pinned factory's
#: ``DEFAULT_PERSPECTIVE_TYPE``.
DEFAULT_PERSPECTIVE_TYPE: PerspectiveType = "Apparent Geocentric"

STANDARD_PLANETS: Dict[AstrologicalPoint, int]
TNO_PLANETS: Dict[AstrologicalPoint, int]


#: Public source declarations used by mutable chart configuration.
DEFAULT_SIDEREAL_MODE = _native.settings_default_sidereal_mode()
DEFAULT_NAKSHATRA_AYANAMSA = "LAHIRI"

#: Shared GeoNames username used when the caller does not supply one.
#: Matches the pinned factory's ``DEFAULT_GEONAMES_USERNAME``.
DEFAULT_GEONAMES_USERNAME = "century.boy"

#: Environment variable overriding the GeoNames username. Matches the source.
GEONAMES_USERNAME_ENV_VAR = "KERYKEION_GEONAMES_USERNAME"

#: Default GeoNames cache lifetime in days.
DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS = 30

#: Warning emitted on the factory logger when an online lookup would use
#: the shared default username. Text matches the pinned factory exactly.
GEONAMES_DEFAULT_USERNAME_WARNING = (
    "\n********\n"
    "NO GEONAMES USERNAME SET!\n"
    "Using the default geonames username is not recommended, please set a custom one!\n"
    "You can get one for free here:\n"
    "https://www.geonames.org/login\n"
    "You can set the username via the KERYKEION_GEONAMES_USERNAME environment variable\n"
    "or by passing the geonames_username parameter.\n"
    "Keep in mind that the default username is limited to 2000 requests per hour and is shared with everyone else using this library.\n"
    "********"
)


#: Declarative mapping of geometrically opposite point pairs, mirrored from
#: the pinned factory so the byte-identical aspects machinery (consumed by
#: the modern dominants school) imports it from this module. Each derived
#: point is computed as primary.abs_pos + 180 (mod 360); the flags control
#: whether speed/declination/latitude are mirrored.
OPPOSITE_PAIRS: Dict[AstrologicalPoint, Dict[str, Any]] = {
    "Descendant": {"primary": "Ascendant", "negate_speed": False, "negate_dec": False, "negate_lat": False},
    "Imum_Coeli": {"primary": "Medium_Coeli", "negate_speed": False, "negate_dec": False, "negate_lat": False},
    "Anti_Vertex": {"primary": "Vertex", "negate_speed": False, "negate_dec": False, "negate_lat": False},
    "Mean_South_Lunar_Node": {
        "primary": "Mean_North_Lunar_Node",
        "negate_speed": False,
        "negate_dec": True,
        "negate_lat": False,
    },
    "True_South_Lunar_Node": {
        "primary": "True_North_Lunar_Node",
        "negate_speed": False,
        "negate_dec": True,
        "negate_lat": False,
    },
    "Mean_Priapus": {"primary": "Mean_Lilith", "negate_speed": False, "negate_dec": True, "negate_lat": True},
    "True_Priapus": {"primary": "True_Lilith", "negate_speed": False, "negate_dec": True, "negate_lat": True},
}


#: Ascendant-derived Lots in source calculation order. Required positions are
#: absolute ecliptic degrees; Fortune and Spirit select on the chart's sect.
ARABIC_PARTS_CONFIG: Dict[AstrologicalPoint, Dict[str, Any]] = _native.subject_arabic_parts_config()


def ephemeris_context(
    ephe_path: str,
    config: "ChartConfiguration",
    lng: float,
    lat: float,
    alt: Optional[float] = None,
):
    """Context manager that isolates ephemeris session configuration.

    Responsibilities:
        - Set ephemeris path and calculation flags
        - Configure perspective (true geo / helio / topo)
        - Configure sidereal mode when needed (v5.12: 48 named modes + USER)
        - Apply topocentric observer only inside the with-block
        - Yield iflag for calculations
        - Reset topocentric coordinates afterward (defensive)

    Sidereal Mode Handling (v5.12):
        Named modes (e.g. ``LAHIRI``, ``FAGAN_BRADLEY``) are resolved via
        ``getattr(ephe, f"SIDM_{mode}")`` -- each named mode encodes its own
        reference epoch and ayanamsa value internally.

        The ``USER`` mode requires two additional parameters on the config:
        ``custom_ayanamsa_t0`` (Julian Day of the reference epoch when the
        tropical and sidereal zodiacs are considered to coincide) and
        ``custom_ayanamsa_ayan_t0`` (the ayanamsa offset in degrees at that
        epoch). The engine extrapolates for other dates using its
        precession model.

    Args:
        ephe_path: Path to ephemeris data files (configured via KERYKEION_EPHE_PATH).
        config: Validated chart configuration.
        lng: Observer longitude (used for topocentric charts).
        lat: Observer latitude (used for topocentric charts).
        alt: Observer altitude (meters) for topocentric charts.

    Yields:
        int: iflag to be passed to ephe.calc_ut / ephe.fixstar_ut.
    """
    return _native.subject_ephemeris_context(
        ephe_path=ephe_path,
        config=config,
        lng=lng,
        lat=lat,
        alt=alt,
    )


def ephemeris_trace() -> Iterator[Optional[Any]]:
    """Scope backend source tracing to the block, resetting the token always.

    ``start_tracing`` sets a ContextVar and hands back a restore token. Losing
    that token does not merely skip a log line: the ContextVar stays set, so
    every later un-scoped ``calc_ut`` in the process keeps appending to an
    orphan trace dict that nothing will ever read or clear. One exception on
    the calculation path was enough to leak it, which is why the reset lives in
    a ``finally`` rather than on the success path.

    The map is still readable inside the block -- provenance logging runs there
    and needs it -- and only goes out of scope on exit. Yields the token, or
    ``None`` on a backend without the channel.

    Mirrors ``kerykeion.fixed_stars.factory._star_source_trace``, which scopes
    the same mechanism to a single star.
    """
    return _native.subject_ephemeris_trace(backend_name=BACKEND_NAME)


@dataclass
class LocationData:
    """
    Information about a geographical location for astrological calculations.

    This class handles all location-related data including coordinates, timezone
    information, and interaction with the GeoNames API for automatic location
    data retrieval. It provides methods for fetching location data online and
    preparing coordinates for astrological calculations.

    Attributes:
        city (str): Name of the city or location. Defaults to "Greenwich".
        nation (str): ISO country code (2-letter). Defaults to "GB" (United Kingdom).
        lat (float): Latitude in decimal degrees. Positive for North, negative for South.
            Defaults to 51.5074 (Greenwich).
        lng (float): Longitude in decimal degrees. Positive for East, negative for West.
            Defaults to 0.0 (Greenwich).
        tz_str (str): IANA timezone identifier (e.g., 'Europe/London', 'America/New_York').
            Defaults to "Etc/GMT".
        altitude (Optional[float]): Altitude above sea level in meters. Used for
            topocentric calculations. Defaults to None (sea level assumed).
        city_data (Dict[str, str]): Raw data retrieved from GeoNames API. Used internally
            for caching and validation. Defaults to empty dictionary.

    Note:
        When using online mode, the initial coordinate and timezone values may be
        overridden by data fetched from the GeoNames API based on city and nation.
        Polar latitudes are preserved. If the requested house system is
        undefined there, the house calculation records a local system fallback.

    Example:
        >>> location = LocationData(city="Rome", nation="IT")
        >>> location.fetch_from_geonames("your_username", 30)
        >>> location.prepare_for_calculation()
    """

    city: str = "Greenwich"
    nation: str = "GB"
    lat: float = 51.5074
    lng: float = 0.0
    tz_str: str = "Etc/GMT"
    altitude: Optional[float] = None
    city_data: Dict[str, str] = field(default_factory=dict)

    def fetch_from_geonames(self, username: str, cache_expire_after_days: int) -> None:
        """
        Fetch location data from GeoNames API.

        Retrieves accurate coordinates, timezone, and country code information
        for the specified city and country from the GeoNames web service.
        Updates the instance attributes with the fetched data.

        Args:
            username (str): GeoNames API username. Must be registered at geonames.org.
                Free accounts are limited to 2000 requests per hour.
            cache_expire_after_days (int): Number of days to cache the location data
                locally before refreshing from the API.

        Raises:
            KerykeionException: If required data is missing from the API response,
                typically due to network issues, invalid location names, or API limits.

        Side Effects:
            - Updates city_data with raw API response
            - Updates nation, lng, lat, and tz_str with fetched values
            - May create or update local cache files

        Note:
            The method validates that all required fields (countryCode, timezonestr,
            lat, lng) are present in the API response before updating instance attributes.
        """
        update = _native.subject_location_fetch_typed(
            city=self.city, nation=self.nation, username=username, days=cache_expire_after_days,
            default_cache=FetchGeonames.default_cache_name,
        )
        self.__dict__.update(update.fields)
        return update.check()

    def prepare_for_calculation(self) -> None:
        """
        Prepare location data for astrological calculations.

        Performs final adjustments to location data to ensure compatibility
        with the house calculations. This includes handling special cases
        like polar regions where extreme latitudes can cause calculation errors.

        Side Effects:
            - Validates the latitude (raises on impossible |lat| > 90)
            - Normalizes an un-normalized longitude into [-180, 180)

        Note:
            This method should be called after all location data has been set,
            either manually or via fetch_from_geonames(), and before performing
            any astrological calculations.

            The real latitude is PRESERVED here (no polar clamping). Polar-only
            house systems (Placidus/Koch) are handled locally at the houses call
            via ``houses_ring_with_polar_fallback``, so topocentric positions, the
            persisted latitude, and every latitude-agnostic house system keep the
            real observer latitude.
        """
        self.lat, self.lng = _native.subject_location_prepare_typed(
            latitude=self.lat,
            longitude=self.lng,
        )

# Fixed-star names accepted via ``active_points`` redirect to the separate
# fixed-star channel with a warning. When ``kerykeion.fixed_stars.catalog``
# is importable its ``FixedStarCatalog.is_known_name`` is authoritative;
# otherwise this v5-era set is the fallback (e.g. catalog-unavailable
# installs), matching the source fallback.


#: The shared native handle is owned by ``kerykeion.ephemeris_backend``;
#: this module imports it (never a copy) so selection, lifecycle and test
#: patches stay visible across namespaces. The default selection remains the
#: explicitly labeled analytical session, never default-LibEphemeris parity.


@dataclass
class ChartConfiguration:
    """
    Configuration settings for astrological chart calculations.

    This class encapsulates all the configuration parameters needed for astrological
    calculations, including zodiac type, coordinate systems, house systems, and
    calculation perspectives. It provides validation to ensure compatible settings
    combinations.

    Attributes:
        zodiac_type (ZodiacType): The zodiac system to use ('Tropical' or 'Sidereal').
            Defaults to 'Tropical'.
        sidereal_mode (Optional[SiderealMode]): The sidereal calculation mode when using
            sidereal zodiac. Only required/used when zodiac_type is 'Sidereal'.
            Defaults to None (auto-set to FAGAN_BRADLEY for sidereal).
        houses_system_identifier (HousesSystemIdentifier): The house system to use for
            house cusp calculations. Defaults to 'P' (Placidus).
        perspective_type (PerspectiveType): The coordinate perspective for calculations.
            Options include 'Apparent Geocentric', 'True Geocentric', 'Heliocentric',
            or 'Topocentric'. Defaults to 'Apparent Geocentric'.
        custom_ayanamsa_t0 (Optional[float]): Reference epoch (Julian Day) for user-defined
            ayanamsa. Only used when sidereal_mode is 'USER'. Defaults to None.
        custom_ayanamsa_ayan_t0 (Optional[float]): Ayanamsa value (degrees) at the
            reference epoch t0. Only used when sidereal_mode is 'USER'. Defaults to None.
        nakshatra_ayanamsa (Optional[SiderealMode]): Ayanamsa used to place the
            nakshatras when ``calculate_nakshatra`` is on and the chart is NOT
            sidereal. Ignored on a sidereal chart, whose longitudes already are
            sidereal. ``None`` opts into the legacy behaviour (tropical
            longitudes fed to the sidereal division, ~24 deg off). Defaults to
            'LAHIRI'.

    Raises:
        KerykeionException: When invalid configuration combinations are detected,
            such as setting sidereal_mode with tropical zodiac, or using invalid
            enumeration values.

    Example:
        >>> config = ChartConfiguration(
        ...     zodiac_type="Sidereal",
        ...     sidereal_mode="LAHIRI",
        ...     houses_system_identifier="K",
        ...     perspective_type="Topocentric"
        ... )
    """
    zodiac_type: ZodiacType = DEFAULT_ZODIAC_TYPE
    sidereal_mode: Optional[SiderealMode] = None
    houses_system_identifier: HousesSystemIdentifier = DEFAULT_HOUSES_SYSTEM_IDENTIFIER
    perspective_type: PerspectiveType = DEFAULT_PERSPECTIVE_TYPE
    custom_ayanamsa_t0: Optional[float] = None
    custom_ayanamsa_ayan_t0: Optional[float] = None
    calculate_dignities: bool = False
    calculate_nakshatra: bool = False
    nakshatra_ayanamsa: Optional[SiderealMode] = DEFAULT_NAKSHATRA_AYANAMSA
    calculate_gauquelin: bool = False
    calculate_nutation: bool = False
    calculate_local_space: bool = False
    active_fixed_stars: Optional[List[str]] = None

    def __post_init__(self) -> None:
        """Normalize and validate the declared calculation configuration in place.

        Sidereal defaults and compatible USER epoch/degree pairs follow the
        class contract. Invalid settings raise KerykeionException; normalized
        fields assigned before a later error remain visible. No chart is cast.
        """
        update = _native.subject_configuration_validate_typed(fields={
            "zodiac_type": self.zodiac_type,
            "sidereal_mode": self.sidereal_mode,
            "houses_system_identifier": self.houses_system_identifier,
            "perspective_type": self.perspective_type,
            "custom_ayanamsa_t0": self.custom_ayanamsa_t0,
            "custom_ayanamsa_ayan_t0": self.custom_ayanamsa_ayan_t0,
            "calculate_nakshatra": self.calculate_nakshatra,
            "nakshatra_ayanamsa": self.nakshatra_ayanamsa,
        })
        self.__dict__.update(update.fields)
        return update.check()

    def validate(self) -> None:
        """
        Validate configuration settings for internal consistency.

        Performs comprehensive validation of all configuration parameters to ensure
        they form a valid, compatible combination. This includes checking enumeration
        values, zodiac/sidereal mode compatibility, and setting defaults where needed.

        Raises:
            KerykeionException: If any configuration parameter is invalid or if
                incompatible parameter combinations are detected.

        Side Effects:
            - Sets default sidereal_mode to FAGAN_BRADLEY if zodiac_type is Sidereal
              and no sidereal_mode is specified
            - Logs informational message when setting default sidereal mode
        """
        update = _native.subject_configuration_validate_typed(fields={
            "zodiac_type": self.zodiac_type,
            "sidereal_mode": self.sidereal_mode,
            "houses_system_identifier": self.houses_system_identifier,
            "perspective_type": self.perspective_type,
            "custom_ayanamsa_t0": self.custom_ayanamsa_t0,
            "custom_ayanamsa_ayan_t0": self.custom_ayanamsa_ayan_t0,
            "calculate_nakshatra": self.calculate_nakshatra,
            "nakshatra_ayanamsa": self.nakshatra_ayanamsa,
        })
        self.__dict__.update(update.fields)
        return update.check()


#: Perspectives cast from the Earth; the only ones keeping geocentric-only
#: points. Matches the pinned factory's ``_GEO_TOPO_PERSPECTIVES``.


#: Lunar nodes and apogee variants are defined relative to the Earth-Moon
#: system and have no meaning outside geocentric/topocentric frames. Matches
#: the pinned factory's ``_GEOCENTRIC_ONLY_POINT_NAMES``.


#: Canonical planet name → ephemeris ID table. Re-exported from the
#: settings constants like the pinned factory, for consumers (transit
#: refinement, returns) that resolve aspect point names to body IDs.
STANDARD_PLANETS = dict(_STANDARD_PLANETS_CANONICAL)

#: Trans-Neptunian objects requiring the asteroid number offset. Matches the
#: pinned factory's table exactly (values are minor-planet numbers; callers
#: add ``SE_AST_OFFSET``).
TNO_PLANETS = {
    "Eris": 136199,
    "Sedna": 90377,
    "Haumea": 136108,
    "Makemake": 136472,
    "Ixion": 28978,
    "Orcus": 90482,
    "Quaoar": 50000,
}


# Public Source aliases take precedence when replaced; unchanged declarations
# retain the existing private compatibility hooks. Native metadata capture never
# queries a caller object's code/globals attributes or executes either service.


# Retain only the original delegate/code/native-export binding metadata.


class AstrologicalSubjectFactory:
    """
    Factory class for creating comprehensive astrological subjects.

    This factory creates AstrologicalSubjectModel instances with complete astrological
    information including planetary positions, house cusps, aspects, lunar phases, and
    various specialized astrological points. It provides multiple class methods for
    different initialization scenarios and supports both online and offline calculation modes.

    The factory handles complex astrological calculations using LibEphemeris,
    supports multiple coordinate systems and house systems, and can automatically fetch
    location data from online sources.

    Supported Astrological Points:
        - Traditional Planets: Sun through Pluto
        - Lunar Nodes: Mean and True North/South Nodes
        - Lilith Points: Mean and True Black Moon
        - Asteroids: Ceres, Pallas, Juno, Vesta
        - Centaurs: Chiron, Pholus
        - Trans-Neptunian Objects: Eris, Sedna, Haumea, Makemake, Ixion, Orcus, Quaoar
        - Fixed Stars: Dynamically loaded from FixedStarCatalog (configurable via active_fixed_stars)
        - Arabic Parts: Pars Fortunae, Pars Spiritus, Pars Amoris, Pars Fidei
        - Special Points: Vertex, Anti-Vertex, Earth (for heliocentric charts)
        - House Cusps: All 12 houses with configurable house systems
        - Angles: Ascendant, Medium Coeli, Descendant, Imum Coeli

    Supported Features:
        - Multiple zodiac systems (Tropical/Sidereal with various ayanamshas)
        - Multiple house systems (Placidus, Koch, Equal, Whole Sign, etc.)
        - Multiple coordinate perspectives (Geocentric, Heliocentric, Topocentric, Barycentric, Planetocentric)
        - Automatic timezone and coordinate resolution via GeoNames API
        - Lunar phase calculations
        - Day/night chart detection for Arabic parts
        - Performance optimization through selective point calculation
        - Comprehensive error handling and validation

    Class Methods:
        from_birth_data: Create subject from standard birth data (most flexible)
        from_iso_utc_time: Create subject from ISO UTC timestamp
        from_current_time: Create subject for current moment

    Example:
        >>> # Create natal chart
        >>> subject = AstrologicalSubjectFactory.from_birth_data(
        ...     name="John Doe",
        ...     year=1990, month=6, day=15,
        ...     hour=14, minute=30,
        ...     city="Rome", nation="IT",
        ...     online=True
        ... )
        >>> print(f"Sun: {subject.sun.sign} {subject.sun.abs_pos}°")
        >>> print(f"Active points: {len(subject.active_points)}")

        >>> # Create chart for current time
        >>> now_subject = AstrologicalSubjectFactory.from_current_time(
        ...     name="Current Moment",
        ...     city="London", nation="GB"
        ... )

    Session state:
        The factory scopes observer and sidereal settings to the calculation.
        Avoid changing shared configuration during a request.
    """


    @classmethod
    def from_birth_data(
        cls,
        name: str = "Now",
        year: Optional[int] = None,
        month: Optional[int] = None,
        day: Optional[int] = None,
        hour: Optional[int] = None,
        minute: Optional[int] = None,
        city: Optional[str] = None,
        nation: Optional[str] = None,
        lng: Optional[float] = None,
        lat: Optional[float] = None,
        tz_str: Optional[str] = None,
        geonames_username: Optional[str] = None,
        online: bool = True,
        zodiac_type: ZodiacType = DEFAULT_ZODIAC_TYPE,
        sidereal_mode: Optional[SiderealMode] = None,
        houses_system_identifier: HousesSystemIdentifier = DEFAULT_HOUSES_SYSTEM_IDENTIFIER,
        perspective_type: PerspectiveType = DEFAULT_PERSPECTIVE_TYPE,
        cache_expire_after_days: int = DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS,
        is_dst: Optional[bool] = None,
        altitude: Optional[float] = None,
        active_points: Optional[List[AstrologicalPoint]] = None,
        calculate_lunar_phase: bool = True,
        custom_ayanamsa_t0: Optional[float] = None,
        custom_ayanamsa_ayan_t0: Optional[float] = None,
        calculate_dignities: bool = False,
        calculate_nakshatra: bool = False,
        nakshatra_ayanamsa: Optional[SiderealMode] = DEFAULT_NAKSHATRA_AYANAMSA,
        calculate_gauquelin: bool = False,
        calculate_nutation: bool = False,
        calculate_local_space: bool = False,
        active_fixed_stars: Optional[List[str]] = None,
        *,
        seconds: int = 0,
        suppress_geonames_warning: bool = False,
        _lmt_offset_seconds: Optional[int] = None,
    ) -> AstrologicalSubjectModel:
        """
        Create an astrological subject from standard birth or event data.

        This is the most flexible and commonly used factory method. It creates a complete
        astrological subject with planetary positions, house cusps, and specialized points
        for a specific date, time, and location. Supports both online location resolution
        and offline calculation modes.

        Args:
            name (str, optional): Name or identifier for the subject. Defaults to "Now".
            year (int, optional): Year of birth/event. Defaults to current year.
            month (int, optional): Month of birth/event (1-12). Defaults to current month.
            day (int, optional): Day of birth/event (1-31). Defaults to current day.
            hour (int, optional): Hour of birth/event (0-23). Defaults to current hour.
            minute (int, optional): Minute of birth/event (0-59). Defaults to current minute.
            seconds (int, optional): Seconds of birth/event (0-59). Defaults to 0.
                Pass None to use the current second in the resolved subject timezone.
            city (str, optional): City name for location lookup. Used with online=True.
                Defaults to None (Greenwich if not specified).
            nation (str, optional): ISO country code (e.g., 'US', 'GB', 'IT'). Used with
                online=True. Defaults to None ('GB' if not specified).
            lng (float, optional): Longitude in decimal degrees. East is positive, West
                is negative. If not provided and online=True, fetched from GeoNames.
            lat (float, optional): Latitude in decimal degrees. North is positive, South
                is negative. If not provided and online=True, fetched from GeoNames.
            tz_str (str, optional): IANA timezone identifier (e.g., 'Europe/London').
                If not provided and online=True, fetched from GeoNames — from the
                city when one is provided, otherwise (with explicit lat/lng and no
                city) resolved from the coordinates via the timezoneJSON endpoint.
            geonames_username (str, optional): Username for GeoNames API. Required for
                online location lookup. Get one free at geonames.org.
            online (bool, optional): Whether to fetch location data online. If False,
                lng, lat, and tz_str must be provided. Defaults to True.
            zodiac_type (ZodiacType, optional): Zodiac system - 'Tropical' or 'Sidereal'.
                Defaults to 'Tropical'.
            sidereal_mode (SiderealMode, optional): Sidereal calculation mode (e.g.,
                'FAGAN_BRADLEY', 'LAHIRI'). Only used with zodiac_type='Sidereal'.
            houses_system_identifier (HousesSystemIdentifier, optional): House system
                for cusp calculations (e.g., 'P'=Placidus, 'K'=Koch, 'A'=Equal).
                Defaults to 'P' (Placidus).
            perspective_type (PerspectiveType, optional): Calculation perspective:
                - 'Apparent Geocentric': Standard geocentric with light-time correction
                - 'True Geocentric': Geometric geocentric positions
                - 'Heliocentric': Sun-centered coordinates
                - 'Topocentric': Earth surface perspective (requires altitude)
                Defaults to 'Apparent Geocentric'.
            cache_expire_after_days (int, optional): Days to cache GeoNames data locally.
                Defaults to 30.
            is_dst (bool, optional): Which reading to take when a transition makes
                the wall time non-unique. The contract is the UTC offset, not the
                season: True selects the LARGER offset, False the SMALLER, None
                raises rather than guessing. The offset is a property of the clock
                and is therefore reproducible; the zone's dst() flag is not, since
                different builds of the tz database encode the same zone
                differently.
                An explicit value also resolves a NON-EXISTENT wall time, not only
                an ambiguous one — inside a spring-forward gap it picks the offset
                on one side or the other, which is the only honest answer for a
                time the clock skipped.
                Below 1902-01-01 nothing is rejected whatever this is set to.
                Daylight saving did not exist yet, so there is nothing for the flag
                to select; a wall time made non-unique by a 19th-century adoption
                of mean or standard time resolves to the offset in force before the
                change.
            altitude (float, optional): Altitude above sea level in meters. Used for
                topocentric calculations and atmospheric corrections. Defaults to None
                (sea level assumed).
            active_points (Optional[List[AstrologicalPoint]], optional): List of astrological
                points to calculate. Omitting points can improve performance for
                specialized applications. If None, uses DEFAULT_ACTIVE_POINTS.
            calculate_lunar_phase (bool, optional): Whether to calculate lunar phase.
                Requires Sun and Moon in active_points. Defaults to True.
            custom_ayanamsa_t0 (float, optional): Reference epoch as a Julian Day
                for the USER sidereal mode. This is the date when the tropical and
                sidereal zodiacs are considered to coincide (ayanamsa = 0). Required
                when ``sidereal_mode="USER"``. Defaults to None.
            custom_ayanamsa_ayan_t0 (float, optional): Ayanamsa value in degrees at
                the reference epoch ``t0`` for the USER sidereal mode. This is the
                angular offset between tropical 0 Aries and sidereal 0 Aries at
                ``t0``. Required when ``sidereal_mode="USER"``. Defaults to None.
            suppress_geonames_warning (bool, optional): If True, suppresses the warning
                message when using the default GeoNames username. Useful for testing
                or automated processes. Defaults to False.
            calculate_dignities (bool, optional): If True, computes essential dignity
                scores (domicile, exaltation, triplicity, term, face) for each planet.
                Defaults to False.
            calculate_nakshatra (bool, optional): If True, computes Vedic nakshatra,
                pada, and dasha lord for each point. Nakshatras are defined on the
                SIDEREAL zodiac; on a Tropical (or any non-sidereal) chart they are
                derived from longitudes rotated by ``nakshatra_ayanamsa``, so a
                tropical chart names the same nakshatras as the sidereal one.
                Defaults to False.
            nakshatra_ayanamsa (Optional[SiderealMode], optional): Ayanamsa used to
                place the nakshatras when ``calculate_nakshatra=True`` and the chart
                is NOT sidereal: the chart's longitudes are rotated by it for the
                27-fold division only, so the chart stays tropical while its
                nakshatras agree with the sidereal chart cast in the same mode (the
                rotated longitudes land within a microarcsecond of the sidereal
                ones). Ignored on a sidereal chart. ``None`` opts into the legacy
                uncorrected behaviour (values offset by ~24 degrees) and logs
                a warning. Defaults to 'LAHIRI', the ayanamsa Jyotish -- the tradition
                the nakshatras belong to -- uses by default. Added in v6.
            calculate_gauquelin (bool, optional): If True, computes Gauquelin sector
                (1-36) for each point. Defaults to False.
            calculate_nutation (bool, optional): If True, computes nutation in
                longitude and obliquity. Defaults to False.
            calculate_local_space (bool, optional): If True, computes azimuth and
                altitude for each point. Defaults to False.
            active_fixed_stars (Optional[List[str]], optional): List of fixed star
                names to compute (e.g., ["Regulus", "Aldebaran"]). Access results
                via ``subject.fixed_stars`` or ``subject.find_fixed_star(name)``.
                Defaults to None (no stars computed).

        Returns:
            AstrologicalSubjectModel: Complete astrological subject with calculated
                positions, houses, and metadata. Access planetary positions via
                attributes like .sun, .moon, .mercury, etc.

        Raises:
            KerykeionException:
                - If offline mode is used without required location data
                - If invalid zodiac/sidereal mode combinations are specified
                - If GeoNames data is missing or invalid
                - If timezone localization fails (ambiguous DST times)
                - If active_points contains unknown point names, or is an
                  empty list (pass None to use the defaults). Fixed star
                  names are redirected to active_fixed_stars with a warning.

        Examples:
            >>> # Basic natal chart with online location lookup
            >>> chart = AstrologicalSubjectFactory.from_birth_data(
            ...     name="Jane Doe",
            ...     year=1985, month=3, day=21,
            ...     hour=15, minute=30,
            ...     city="Paris", nation="FR",
            ...     geonames_username="your_username"
            ... )

            >>> # Offline calculation with manual coordinates
            >>> chart = AstrologicalSubjectFactory.from_birth_data(
            ...     name="John Smith",
            ...     year=1990, month=12, day=25,
            ...     hour=0, minute=0,
            ...     lng=-74.006, lat=40.7128, tz_str="America/New_York",
            ...     online=False
            ... )

            >>> # Sidereal chart with specific points
            >>> chart = AstrologicalSubjectFactory.from_birth_data(
            ...     name="Vedic Chart",
            ...     year=2000, month=6, day=15, hour=12,
            ...     city="Mumbai", nation="IN",
            ...     zodiac_type="Sidereal",
            ...     sidereal_mode="LAHIRI",
            ...     active_points=["Sun", "Moon", "Mercury", "Venus", "Mars",
            ...                   "Jupiter", "Saturn", "Ascendant"]
            ... )

            >>> # User-defined ayanamsa (v5.12 -- custom sidereal mode)
            >>> chart = AstrologicalSubjectFactory.from_birth_data(
            ...     name="Custom Ayanamsa",
            ...     year=2000, month=1, day=1, hour=0,
            ...     lng=0.0, lat=51.5, tz_str="Etc/GMT", online=False,
            ...     zodiac_type="Sidereal",
            ...     sidereal_mode="USER",
            ...     custom_ayanamsa_t0=2451545.0,   # J2000.0 epoch
            ...     custom_ayanamsa_ayan_t0=23.5,    # 23.5 deg offset at epoch
            ... )

        Note:
            - For high-precision calculations, consider providing seconds parameter
            - Use topocentric perspective for observer-specific calculations
            - Some Arabic parts automatically activate required base points
            - Polar latitudes are preserved; undefined house systems fall back locally
            - Time zones are handled with full DST awareness via the IANA database
        """
        return _native.subject_from_birth_data(
            name=name,
            year=year,
            month=month,
            day=day,
            hour=hour,
            minute=minute,
            city=city,
            nation=nation,
            lng=lng,
            lat=lat,
            tz_str=tz_str,
            geonames_username=geonames_username,
            online=online,
            zodiac_type=zodiac_type,
            sidereal_mode=sidereal_mode,
            houses_system_identifier=houses_system_identifier,
            perspective_type=perspective_type,
            cache_expire_after_days=cache_expire_after_days,
            is_dst=is_dst,
            altitude=altitude,
            active_points=active_points,
            calculate_lunar_phase=calculate_lunar_phase,
            custom_ayanamsa_t0=custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0=custom_ayanamsa_ayan_t0,
            calculate_dignities=calculate_dignities,
            calculate_nakshatra=calculate_nakshatra,
            nakshatra_ayanamsa=nakshatra_ayanamsa,
            calculate_gauquelin=calculate_gauquelin,
            calculate_nutation=calculate_nutation,
            calculate_local_space=calculate_local_space,
            active_fixed_stars=active_fixed_stars,
            seconds=seconds,
            suppress_geonames_warning=suppress_geonames_warning,
            lmt_offset_seconds=_lmt_offset_seconds,
        )


    @classmethod
    def from_iso_utc_time(
        cls,
        name: str,
        iso_utc_time: str,
        city: Optional[str] = None,
        nation: Optional[str] = None,
        tz_str: str = "Etc/GMT",
        online: bool = True,
        lng: Optional[float] = None,
        lat: Optional[float] = None,
        geonames_username: str = DEFAULT_GEONAMES_USERNAME,
        zodiac_type: ZodiacType = DEFAULT_ZODIAC_TYPE,
        sidereal_mode: Optional[SiderealMode] = None,
        houses_system_identifier: HousesSystemIdentifier = DEFAULT_HOUSES_SYSTEM_IDENTIFIER,
        perspective_type: PerspectiveType = DEFAULT_PERSPECTIVE_TYPE,
        altitude: Optional[float] = None,
        active_points: Optional[List[AstrologicalPoint]] = None,
        calculate_lunar_phase: bool = True,
        suppress_geonames_warning: bool = False,
        custom_ayanamsa_t0: Optional[float] = None,
        custom_ayanamsa_ayan_t0: Optional[float] = None,
        # v6 calc flags — forwarded to from_birth_data so the resulting
        # subject computes the same enrichments. Default-False / None keeps
        # legacy callers (no v6 setup) unchanged.
        active_fixed_stars: Optional[List[str]] = None,
        calculate_dignities: bool = False,
        calculate_nakshatra: bool = False,
        nakshatra_ayanamsa: Optional[SiderealMode] = DEFAULT_NAKSHATRA_AYANAMSA,
        calculate_gauquelin: bool = False,
        calculate_nutation: bool = False,
        calculate_local_space: bool = False,
    ) -> AstrologicalSubjectModel:
        """
        Create an astrological subject from an ISO formatted UTC timestamp.

        This method is ideal for creating astrological subjects from standardized
        time formats, such as those stored in databases or received from APIs.
        It automatically handles timezone conversion from UTC to the specified
        local timezone.

        Args:
            name (str): Name or identifier for the subject.
            iso_utc_time (str): ISO 8601 formatted UTC timestamp. Supported formats:
                - "2023-06-15T14:30:00Z" (with Z suffix)
                - "2023-06-15T14:30:00+00:00" (with UTC offset)
                - "2023-06-15T14:30:00.123Z" (with milliseconds)
            city (str, optional): City name for location. Defaults to None
                ("Greenwich" if not specified).
            nation (str, optional): ISO country code. Defaults to None
                ('GB' if not specified).
            tz_str (str, optional): IANA timezone identifier for result conversion.
                The ISO time is assumed to be in UTC and will be converted to this
                timezone. Defaults to "Etc/GMT".
            online (bool, optional): Whether to fetch coordinates online. Only
                used when lng/lat are not explicitly provided; explicit
                coordinates are never overwritten by the city centroid.
                Defaults to True.
            lng (float, optional): Longitude in decimal degrees. If not provided,
                resolved from city/nation when online=True, otherwise defaults
                to 0.0 (Greenwich).
            lat (float, optional): Latitude in decimal degrees. If not provided,
                resolved from city/nation when online=True, otherwise defaults
                to 51.5074 (Greenwich).
            geonames_username (str, optional): GeoNames API username. Required when
                online=True. Defaults to DEFAULT_GEONAMES_USERNAME.
            zodiac_type (ZodiacType, optional): Zodiac system. Defaults to 'Tropical'.
            sidereal_mode (SiderealMode, optional): Sidereal mode when zodiac_type
                is 'Sidereal'. Defaults to None.
            houses_system_identifier (HousesSystemIdentifier, optional): House system.
                Defaults to 'P' (Placidus).
            perspective_type (PerspectiveType, optional): Calculation perspective.
                Defaults to 'Apparent Geocentric'.
            altitude (float, optional): Altitude in meters for topocentric calculations.
                Defaults to None (sea level).
            active_points (Optional[List[AstrologicalPoint]], optional): Points to calculate.
                If None, uses DEFAULT_ACTIVE_POINTS.
            calculate_lunar_phase (bool, optional): Whether to calculate lunar phase.
                Defaults to True.
            suppress_geonames_warning (bool, optional): Suppress GeoNames default
                username warning. Defaults to False.
            custom_ayanamsa_t0 (float, optional): Reference epoch (Julian Day) for
                the USER sidereal mode -- the date when tropical and sidereal zodiacs
                coincide. Required when ``sidereal_mode="USER"``. Defaults to None.
            custom_ayanamsa_ayan_t0 (float, optional): Ayanamsa offset in degrees at
                epoch ``t0`` for the USER sidereal mode. Required when
                ``sidereal_mode="USER"``. Defaults to None.
            active_fixed_stars (Optional[List[str]], optional): Fixed stars to
                compute (forwarded to from_birth_data). Defaults to None.
            calculate_dignities (bool, optional): Compute essential dignities.
                Defaults to False.
            calculate_nakshatra (bool, optional): Compute Vedic nakshatras.
                Defaults to False.
            nakshatra_ayanamsa (Optional[SiderealMode], optional): Ayanamsa used to
                place the nakshatras when ``calculate_nakshatra=True`` and the chart
                is NOT sidereal: the chart's longitudes are rotated by it for the
                27-fold division only, so the chart stays tropical while its
                nakshatras agree with the sidereal chart cast in the same mode (the
                rotated longitudes land within a microarcsecond of the sidereal
                ones). Ignored on a sidereal chart. ``None`` opts into the legacy
                uncorrected behaviour (values offset by ~24 degrees) and logs
                a warning. Defaults to 'LAHIRI', the ayanamsa Jyotish -- the tradition
                the nakshatras belong to -- uses by default. Added in v6.
            calculate_gauquelin (bool, optional): Compute Gauquelin sectors.
                Defaults to False.
            calculate_nutation (bool, optional): Compute nutation. Defaults to False.
            calculate_local_space (bool, optional): Compute local-space (horizontal)
                coordinates. Defaults to False.

        Returns:
            AstrologicalSubjectModel: Astrological subject with positions calculated
                for the specified UTC time converted to local timezone.

        Raises:
            KerykeionException: If the ISO timestamp format is invalid or cannot
                be parsed, or if location data cannot be fetched or is invalid, or
                if the instant is outside the representable/ephemeris date range.

        Examples:
            >>> # From API timestamp with online location lookup
            >>> subject = AstrologicalSubjectFactory.from_iso_utc_time(
            ...     name="Event Chart",
            ...     iso_utc_time="2023-12-25T12:00:00Z",
            ...     city="Tokyo", nation="JP",
            ...     tz_str="Asia/Tokyo",
            ...     geonames_username="your_username"
            ... )

            >>> # From database timestamp with manual coordinates
            >>> subject = AstrologicalSubjectFactory.from_iso_utc_time(
            ...     name="Historical Event",
            ...     iso_utc_time="1969-07-20T20:17:00Z",
            ...     lng=-95.0969, lat=37.4419,  # Houston
            ...     tz_str="America/Chicago",
            ...     online=False
            ... )

        Note:
            - The method assumes the input timestamp is in UTC
            - Local time conversion respects DST rules for the target timezone;
              UTC instants whose local wall time falls inside a DST fall-back
              fold are disambiguated automatically (the fold side is derived
              from the UTC instant itself, which is never ambiguous)
            - Milliseconds in the timestamp are supported but truncated to seconds
            - When online=True, lng/lat not explicitly provided are resolved from
              the city/nation centroid; explicit lng/lat always win (same
              semantics as from_birth_data) and skip the GeoNames lookup
        """
        return _native.subject_from_iso_typed(
            name=name,
            iso_utc_time=iso_utc_time,
            city=city,
            nation=nation,
            tz_str=tz_str,
            online=online,
            lng=lng,
            lat=lat,
            geonames_username=geonames_username,
            zodiac_type=zodiac_type,
            sidereal_mode=sidereal_mode,
            houses_system_identifier=houses_system_identifier,
            perspective_type=perspective_type,
            altitude=altitude,
            active_points=active_points,
            calculate_lunar_phase=calculate_lunar_phase,
            suppress_geonames_warning=suppress_geonames_warning,
            custom_ayanamsa_t0=custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0=custom_ayanamsa_ayan_t0,
            active_fixed_stars=active_fixed_stars,
            calculate_dignities=calculate_dignities,
            calculate_nakshatra=calculate_nakshatra,
            nakshatra_ayanamsa=nakshatra_ayanamsa,
            calculate_gauquelin=calculate_gauquelin,
            calculate_nutation=calculate_nutation,
            calculate_local_space=calculate_local_space,
        )

    @classmethod
    def from_current_time(
        cls,
        name: str = "Now",
        city: Optional[str] = None,
        nation: Optional[str] = None,
        lng: Optional[float] = None,
        lat: Optional[float] = None,
        tz_str: Optional[str] = None,
        geonames_username: Optional[str] = None,
        online: bool = True,
        zodiac_type: ZodiacType = DEFAULT_ZODIAC_TYPE,
        sidereal_mode: Optional[SiderealMode] = None,
        houses_system_identifier: HousesSystemIdentifier = DEFAULT_HOUSES_SYSTEM_IDENTIFIER,
        perspective_type: PerspectiveType = DEFAULT_PERSPECTIVE_TYPE,
        active_points: Optional[List[AstrologicalPoint]] = None,
        calculate_lunar_phase: bool = True,
        suppress_geonames_warning: bool = False,
        custom_ayanamsa_t0: Optional[float] = None,
        custom_ayanamsa_ayan_t0: Optional[float] = None,
        altitude: Optional[float] = None,
        # v6 calc flags — forwarded to from_birth_data so that a "now"
        # subject computes the same enrichments as a natal one.
        active_fixed_stars: Optional[List[str]] = None,
        calculate_dignities: bool = False,
        calculate_nakshatra: bool = False,
        nakshatra_ayanamsa: Optional[SiderealMode] = DEFAULT_NAKSHATRA_AYANAMSA,
        calculate_gauquelin: bool = False,
        calculate_nutation: bool = False,
        calculate_local_space: bool = False,
    ) -> AstrologicalSubjectModel:
        """
        Create an astrological subject for the current moment in time.

        This convenience method creates a "now" chart, capturing the current
        astrological conditions at the moment of execution. Useful for horary
        astrology, electional astrology, or real-time astrological monitoring.

        Args:
            name (str, optional): Name for the current moment chart.
                Defaults to "Now".
            city (str, optional): City name for location lookup. If not provided
                and online=True, defaults to Greenwich.
            nation (str, optional): ISO country code. If not provided and
                online=True, defaults to 'GB'.
            lng (float, optional): Longitude in decimal degrees. If not provided
                and online=True, fetched from GeoNames API.
            lat (float, optional): Latitude in decimal degrees. If not provided
                and online=True, fetched from GeoNames API.
            tz_str (str, optional): IANA timezone identifier. If not provided
                and online=True, fetched from GeoNames API. Note: passing
                ``tz_str`` together with ``online=True`` and a ``city`` is
                contradictory — the current instant is read in ``tz_str``, but
                the GeoNames lookup may resolve the city to a different zone,
                leaving the wall-clock time inconsistent with the resolved
                location. Supply a full offline location (lng/lat/tz_str) or
                rely entirely on the online lookup.
            geonames_username (str, optional): GeoNames API username for location
                lookup. Required when online=True and location is not fully specified.
            online (bool, optional): Whether to fetch location data online.
                Defaults to True.
            zodiac_type (ZodiacType, optional): Zodiac system to use.
                Defaults to 'Tropical'.
            sidereal_mode (SiderealMode, optional): Sidereal calculation mode.
                Only used when zodiac_type is 'Sidereal'. Defaults to None.
            houses_system_identifier (HousesSystemIdentifier, optional): House
                system for calculations. Defaults to 'P' (Placidus).
            perspective_type (PerspectiveType, optional): Calculation perspective.
                Defaults to 'Apparent Geocentric'.
            active_points (Optional[List[AstrologicalPoint]], optional): Astrological points
                to calculate. If None, uses DEFAULT_ACTIVE_POINTS.
            calculate_lunar_phase (bool, optional): Whether to calculate lunar phase.
                Defaults to True.
            suppress_geonames_warning (bool, optional): Suppress GeoNames default
                username warning. Defaults to False.
            custom_ayanamsa_t0 (float, optional): Reference epoch (Julian Day) for
                the USER sidereal mode. Required when ``sidereal_mode="USER"``.
                Defaults to None.
            custom_ayanamsa_ayan_t0 (float, optional): Ayanamsa offset in degrees at
                epoch ``t0`` for the USER sidereal mode. Required when
                ``sidereal_mode="USER"``. Defaults to None.
            nakshatra_ayanamsa (Optional[SiderealMode], optional): Ayanamsa used to
                place the nakshatras when ``calculate_nakshatra=True`` and the chart
                is NOT sidereal: the chart's longitudes are rotated by it for the
                27-fold division only, so the chart stays tropical while its
                nakshatras agree with the sidereal chart cast in the same mode (the
                rotated longitudes land within a microarcsecond of the sidereal
                ones). Ignored on a sidereal chart. ``None`` opts into the legacy
                uncorrected behaviour (values offset by ~24 degrees) and logs
                a warning. Defaults to 'LAHIRI', the ayanamsa Jyotish -- the tradition
                the nakshatras belong to -- uses by default. Added in v6.

        Returns:
            AstrologicalSubjectModel: Astrological subject representing current
                astrological conditions at the specified or default location.

        Raises:
            KerykeionException: If online location lookup fails or if offline mode
                is used without sufficient location data.

        Examples:
            >>> # Current moment for your location
            >>> now_chart = AstrologicalSubjectFactory.from_current_time(
            ...     name="Current Transits",
            ...     city="New York", nation="US",
            ...     geonames_username="your_username"
            ... )

            >>> # Horary chart with specific coordinates
            >>> horary = AstrologicalSubjectFactory.from_current_time(
            ...     name="Horary Question",
            ...     lng=-0.1278, lat=51.5074,  # London
            ...     tz_str="Europe/London",
            ...     online=False
            ... )

            >>> # Current sidereal positions
            >>> sidereal_now = AstrologicalSubjectFactory.from_current_time(
            ...     name="Sidereal Now",
            ...     city="Mumbai", nation="IN",
            ...     zodiac_type="Sidereal",
            ...     sidereal_mode="LAHIRI"
            ... )

        Note:
            - The exact time is captured at method execution, including seconds
            - For horary astrology, consider the moment of understanding the question
            - System clock accuracy affects precision; ensure accurate system time
            - Time zone detection is automatic when using online location lookup
        """
        return _native.subject_from_current_typed(
            name=name,
            city=city,
            nation=nation,
            lng=lng,
            lat=lat,
            tz_str=tz_str,
            geonames_username=geonames_username,
            online=online,
            zodiac_type=zodiac_type,
            sidereal_mode=sidereal_mode,
            houses_system_identifier=houses_system_identifier,
            perspective_type=perspective_type,
            active_points=active_points,
            calculate_lunar_phase=calculate_lunar_phase,
            suppress_geonames_warning=suppress_geonames_warning,
            custom_ayanamsa_t0=custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0=custom_ayanamsa_ayan_t0,
            altitude=altitude,
            active_fixed_stars=active_fixed_stars,
            calculate_dignities=calculate_dignities,
            calculate_nakshatra=calculate_nakshatra,
            nakshatra_ayanamsa=nakshatra_ayanamsa,
            calculate_gauquelin=calculate_gauquelin,
            calculate_nutation=calculate_nutation,
            calculate_local_space=calculate_local_space,
        )
