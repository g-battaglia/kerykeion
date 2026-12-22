# -*- coding: utf-8 -*-
# ruff: noqa: F401,I001,E501 -- Source namespaces, declarations and docstrings.
"""
Planetary Return Factory Module

PlanetaryReturnFactory uses LibEphemeris to find solar and lunar returns
and generate charts at the calculated instants.

Key Features:
    - Solar Return calculations (Sun's annual return to natal position)
    - Lunar Return calculations (Moon's monthly return to natal position)
    - Multiple date input formats (ISO datetime, year-based, month/year-based)
    - Flexible location handling (online geocoding or manual coordinates)
    - Complete astrological chart generation for return moments
    - Integration with Geonames service for location data
    - Timezone-aware calculations with UTC precision

A planetary return occurs when a planet returns to the exact degree and minute
it occupied at the time of birth. Solar returns happen approximately once per year
and are widely used for annual forecasting, while Lunar returns occur roughly
every 27.3 days (sidereal month) and are used for monthly analysis and timing.

The factory creates complete AstrologicalSubject instances for the calculated
return moments, enabling full chart analysis including planetary positions,
aspects, house cusps, and all other astrological features.

Classes:
    PlanetaryReturnFactory: Main factory class for calculating planetary returns

Dependencies:
    - kerykeion.ephemeris_backend.backend: Ephemeris calculations
    - kerykeion.AstrologicalSubjectFactory: For creating complete chart data
    - kerykeion.geonames.fetcher: For online location data retrieval
    - kerykeion.utilities.core: For date/time conversions and astronomical functions
    - kerykeion.schemas: For type definitions and model structures

Example:
    Basic Solar Return calculation for a specific year:

    >>> from kerykeion import AstrologicalSubjectFactory
    >>> from kerykeion.planetary_returns.factory import PlanetaryReturnFactory
    >>>
    >>> # Create natal chart
    >>> subject = AstrologicalSubjectFactory.from_birth_data(
    ...     name="John Doe",
    ...     year=1990, month=6, day=15,
    ...     hour=12, minute=30,
    ...     lat=40.7128, lng=-74.0060,
    ...     tz_str="America/New_York"
    ... )
    >>>
    >>> # Create return calculator for New York location
    >>> calculator = PlanetaryReturnFactory(
    ...     subject,
    ...     city="New York",
    ...     nation="US",
    ...     online=True
    ... )
    >>>
    >>> # Calculate Solar Return for 2024
    >>> solar_return = calculator.next_return_from_year(2024, "Solar")
    >>> print(f"Solar Return: {solar_return.iso_formatted_local_datetime}")
    >>> print(f"Sun position: {solar_return.sun.abs_pos}°")

Author: Giacomo Battaglia
Copyright: (C) 2025 Kerykeion Project
License: AGPL-3.0
"""

import kerykeion.astrological_subject.factory as astrological_subject_factory
from kerykeion import _native

import calendar
import logging

from kerykeion.ephemeris_backend.backend import ephe, ephemeris_session

from datetime import datetime, timedelta, timezone
from typing import Any, Callable, List, Literal, Optional, Union, cast, get_args

from kerykeion.schemas import KerykeionException
from kerykeion.geonames.fetcher import FetchGeonames
from kerykeion.utilities.core import (
    julian_to_datetime,
    datetime_to_julian,
    get_available_astrological_points_list,
)
from kerykeion.astrological_subject.factory import (
    GEONAMES_DEFAULT_USERNAME_WARNING,
    DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS,
    DEFAULT_GEONAMES_USERNAME,
)
from kerykeion.astrological_subject.factory import AstrologicalSubjectFactory
from kerykeion.settings.config_constants import DEFAULT_NAKSHATRA_AYANAMSA
from kerykeion.schemas.literals import AstrologicalPoint, SiderealMode
from kerykeion.schemas.models import PlanetReturnModel, AstrologicalSubjectModel


# Backend errors the return-crossing search can raise when it walks off the
# ephemeris date range. libephemeris raises its own `Error`; no backend raises
# RuntimeError, but include it defensively. Defined module-level (not inline in
# the except clause) so mypy accepts the dynamic getattr tuple.

# The Solar/Lunar return entry points accept only these two of ReturnType's four
# members; Heliocentric and Lunar_Node_Crossing have their own dedicated methods
# (next_heliocentric_return / next_lunar_node_crossing) and are rejected here. Use
# the narrow alias so a type checker matches the runtime-accepted set.
SolarLunarReturnType = Literal["Solar", "Lunar"]

# "the caller said nothing" for `nakshatra_ayanamsa`, whose every other value is a
# real choice — `None` included, since it selects the legacy uncorrected division.
# A `None` default would collapse silence into that opt-out, which is exactly the
# reading this factory exists to avoid, so the default is a sentinel instead.
_UNSET: Any = object()











class PlanetaryReturnFactory:
    """
    A factory class for calculating and generating planetary return charts.

    This class uses LibEphemeris to compute return times and create charts at those instants.
    It supports both Solar Returns (annual) and Lunar Returns (monthly), providing
    comprehensive astrological analysis capabilities for timing and forecasting applications.

    Planetary returns are fundamental concepts in predictive astrology:
    - Solar Returns: Occur when the Sun returns to its exact natal position (~365.25 days)
    - Lunar Returns: Occur when the Moon returns to its exact natal position (~27-29 days)

    The factory handles complex astronomical calculations automatically, including:
    - Precise celestial mechanics computations
    - Timezone conversions and UTC coordination
    - Location-based calculations for return chart casting
    - Integration with online geocoding services
    - Complete chart generation with all astrological points

    Args:
        subject (AstrologicalSubjectModel): The natal astrological subject for whom
            returns are calculated. Must contain complete birth data including
            planetary positions at birth.
        city (Optional[str]): City name for return chart location. Required when
            using online mode for location data retrieval.
        nation (Optional[str]): Nation/country code for return chart location.
            Required when using online mode (e.g., "US", "GB", "FR").
        lng (Optional[Union[int, float]]): Geographic longitude in decimal degrees
            for return chart location. Positive values for East, negative for West.
            Required when using offline mode.
        lat (Optional[Union[int, float]]): Geographic latitude in decimal degrees
            for return chart location. Positive values for North, negative for South.
            Required when using offline mode.
        tz_str (Optional[str]): Timezone identifier for return chart location
            (e.g., "America/New_York", "Europe/London", "Asia/Tokyo").
            Required when using offline mode.
        online (bool, optional): Whether to fetch location data online via Geonames
            service. When True, requires city, nation, and geonames_username.
            When False, requires lng, lat, and tz_str. Defaults to True.
        geonames_username (Optional[str]): Username for Geonames API access.
            Required when online=True and coordinates are not provided.
            Register at http://www.geonames.org/login for free account.
        cache_expire_after_days (int, optional): Number of days to cache Geonames
            location data before refreshing. Defaults to system setting.
        altitude (Optional[Union[float, int]]): Elevation above sea level in meters
            for the return chart location. A Topocentric return uses it both to search
            the exact crossing and to cast the returned subject, so both calculations
            share one observer. Ignored by geocentric perspectives. Defaults to None.

    Raises:
        KerykeionException: If required location parameters are missing for the
            chosen mode (online/offline).
        KerykeionException: If Geonames API fails to retrieve location data.
        KerykeionException: If online mode is used without proper API credentials.

    Attributes:
        subject (AstrologicalSubjectModel): The natal subject for calculations.
        city (Optional[str]): Return chart city name.
        nation (Optional[str]): Return chart nation code.
        lng (float): Return chart longitude coordinate.
        lat (float): Return chart latitude coordinate.
        tz_str (str): Return chart timezone identifier.
        online (bool): Location data retrieval mode.
        city_data (Optional[dict]): Cached location data from Geonames.

    Examples:
        Online mode with automatic location lookup:

        >>> subject = AstrologicalSubjectFactory.from_birth_data(
        ...     name="Alice", year=1985, month=3, day=21,
        ...     hour=14, minute=30, lat=51.5074, lng=-0.1278,
        ...     tz_str="Europe/London"
        ... )
        >>> factory = PlanetaryReturnFactory(
        ...     subject,
        ...     city="London",
        ...     nation="GB",
        ...     online=True,
        ...     geonames_username="your_username"
        ... )

        Offline mode with manual coordinates:

        >>> factory = PlanetaryReturnFactory(
        ...     subject,
        ...     lng=-74.0060,
        ...     lat=40.7128,
        ...     tz_str="America/New_York",
        ...     online=False
        ... )

        Different location for return chart:

        >>> # Calculate return as if living in a different city
        >>> factory = PlanetaryReturnFactory(
        ...     natal_subject,  # Born in London
        ...     city="Paris",   # But living in Paris
        ...     nation="FR",
        ...     online=True
        ... )

    Use Cases:
        - Annual Solar Return charts for yearly forecasting
        - Monthly Lunar Return charts for timing analysis
        - Relocation returns for different geographic locations
        - Research into planetary cycle effects
        - Astrological consultation and chart analysis
        - Educational demonstrations of celestial mechanics

    Note:
        Return calculations use the exact degree and minute of natal planetary
        positions. The resulting charts are cast for the precise moment when
        the transiting planet reaches this position, which may not align with
        calendar dates (especially for Solar Returns, which can occur on
        different dates depending on leap years and location).
    """





    # One second, in days.
    # Where a search restarts when the solver handed back the crossing its seed
    # came from: well outside every solver's convergence basin (a minute, for
    # the slowest heliocentric body) and well inside every cycle (twelve days,
    # for a node crossing).


    # A sign change of a signed arc is a crossing only when the arc is small
    # on both sides: the arc also flips sign at the antipode of the target,
    # where it jumps from +180 to -180, and that is an opposition, not a
    # return. Over any window used here (a second; a minute around a solver's
    # answer) a body moves a few tens of arcseconds at most, so a genuine
    # crossing keeps the arc within a fraction of a degree of zero.
    # Resolution of the bisection, in days: a tenth of a millisecond, just
    # above the granularity of a Julian Day in double precision (~46 µs).



    def __init__(
        self,
        subject: AstrologicalSubjectModel,
        city: Union[str, None] = None,
        nation: Union[str, None] = None,
        lng: Union[int, float, None] = None,
        lat: Union[int, float, None] = None,
        tz_str: Union[str, None] = None,
        online: bool = True,
        geonames_username: Union[str, None] = None,
        *,
        cache_expire_after_days: int = DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS,
        altitude: Union[float, int, None] = None,
        custom_ayanamsa_t0: Union[float, None] = None,
        custom_ayanamsa_ayan_t0: Union[float, None] = None,
        # v6: v6 calc flags propagated to the return subject so that the
        # return chart computes the same enrichments as the natal (fixed
        # stars, dignities, nakshatra, gauquelin sectors, nutation, local
        # space). Without these, the return falls back to the bare
        # planetary positions even when the user requested otherwise on
        # the natal request.
        active_fixed_stars: Union[List[str], None] = None,
        calculate_dignities: bool = False,
        calculate_nakshatra: bool = False,
        nakshatra_ayanamsa: Union[Optional[SiderealMode], object] = _UNSET,
        calculate_gauquelin: bool = False,
        calculate_nutation: bool = False,
        calculate_local_space: bool = False,
    ):
        """
        Initialize a PlanetaryReturnFactory instance with location and configuration settings.

        This constructor sets up the factory with all necessary parameters for calculating
        planetary returns at a specified location. It supports both online mode (with
        automatic geocoding via Geonames) and offline mode (with manual coordinates).

        The factory validates input parameters based on the chosen mode and automatically
        retrieves missing location data when operating online. All location parameters
        are stored and used for casting return charts at the exact calculated moments.

        Args:
            subject (AstrologicalSubjectModel): The natal astrological subject containing
                birth data and planetary positions. This subject's natal planetary
                positions serve as reference points for calculating returns.
            city (Optional[str]): City name for the return chart location. Must be a
                recognizable city name for Geonames geocoding when using online mode.
                Examples: "New York", "London", "Tokyo", "Paris".
            nation (Optional[str]): Country or nation code for the return chart location.
                Use ISO country codes for best results (e.g., "US", "GB", "JP", "FR").
                Required when online=True.
            lng (Optional[Union[int, float]]): Geographic longitude coordinate in decimal
                degrees for return chart location. Range: -180.0 to +180.0.
                Positive values represent East longitude, negative values West longitude.
                Required when online=False.
            lat (Optional[Union[int, float]]): Geographic latitude coordinate in decimal
                degrees for return chart location. Range: -90.0 to +90.0.
                Positive values represent North latitude, negative values South latitude.
                Required when online=False.
            tz_str (Optional[str]): Timezone identifier string for return chart location.
                Must be a valid timezone from the IANA Time Zone Database
                (e.g., "America/New_York", "Europe/London", "Asia/Tokyo").
                Required when online=False.
            online (bool, optional): Location data retrieval mode. When True, uses
                Geonames web service to automatically fetch coordinates and timezone
                from city/nation parameters. When False, uses manually provided
                coordinates and timezone. Defaults to True.
            geonames_username (Optional[str]): Username for Geonames API access.
                Required when online=True and coordinates are not manually provided.
                Free accounts available at http://www.geonames.org/login.
                If None and required, uses default username with warning.
            cache_expire_after_days (int, optional): Number of days to cache Geonames
                location data locally before requiring refresh. Helps reduce API
                calls and improve performance for repeated calculations.
                Defaults to system configuration value.
            altitude (Optional[Union[float, int]]): Elevation above sea level in meters
                for the return chart location. A Topocentric return uses it both to search
                the exact crossing and to cast the returned subject, so both calculations
                share one observer. Ignored by geocentric perspectives. Defaults to None.
            active_fixed_stars, calculate_dignities, calculate_nakshatra,
                calculate_gauquelin, calculate_nutation, calculate_local_space: the v6
                enrichment flags for the return chart. Each is additive over what the
                natal already carries: the flag is on when it is passed here OR when the
                natal subject shows the enrichment populated, so a return never computes
                less than its own natal.
            nakshatra_ayanamsa (Optional[SiderealMode], optional): Ayanamsa used to place
                the nakshatras on a non-sidereal return chart, exactly as on the subject
                factory. Three sources, in this order: what is passed here wins; failing
                that the return inherits the mode the natal actually placed its
                nakshatras with; failing that it starts from
                ``DEFAULT_NAKSHATRA_AYANAMSA`` (a natal without nakshatras carries
                ``None``, which is the legacy opt-out, not a mode). ``None`` passed
                explicitly IS the legacy uncorrected division and wins like any other
                value, which is why the default is a sentinel and not ``None``.
                ``"USER"`` requires ``custom_ayanamsa_t0`` and
                ``custom_ayanamsa_ayan_t0``, and only on a return that would cast it.

        Raises:
            KerykeionException: If city is not provided when online=True.
            KerykeionException: If nation is not provided when online=True.
            KerykeionException: If coordinates (lat/lng) are not provided when online=False.
            KerykeionException: If timezone (tz_str) is not provided when online=False.
            KerykeionException: If Geonames API fails to retrieve valid location data.
            KerykeionException: If required parameters are missing for the chosen mode.

        Examples:
            Initialize with online geocoding:

            >>> factory = PlanetaryReturnFactory(
            ...     subject,
            ...     city="San Francisco",
            ...     nation="US",
            ...     online=True,
            ...     geonames_username="your_username"
            ... )

            Initialize with manual coordinates:

            >>> factory = PlanetaryReturnFactory(
            ...     subject,
            ...     lng=-122.4194,
            ...     lat=37.7749,
            ...     tz_str="America/Los_Angeles",
            ...     online=False
            ... )

            Initialize with mixed parameters (coordinates override online lookup):

            >>> factory = PlanetaryReturnFactory(
            ...     subject,
            ...     city="Custom Location",
            ...     lng=-74.0060,
            ...     lat=40.7128,
            ...     tz_str="America/New_York",
            ...     online=False
            ... )

        Note:
            - When both online and manual coordinates are provided, offline mode takes precedence
            - Geonames cache helps reduce API calls for frequently used locations
            - Timezone accuracy is crucial for precise return calculations
            - Location parameters affect house cusps and angular positions in return charts
        """
        self.__dict__.update(_native.planetary_return_initialize(
            subject=subject,
            city=city,
            nation=nation,
            lng=lng,
            lat=lat,
            tz_str=tz_str,
            online=online,
            username=geonames_username,
            cache_days=cache_expire_after_days,
            altitude=altitude,
            custom_t0=custom_ayanamsa_t0,
            custom_angle=custom_ayanamsa_ayan_t0,
            stars=active_fixed_stars,
            dignities=calculate_dignities,
            nakshatra=calculate_nakshatra,
            ayanamsa=nakshatra_ayanamsa,
            gauquelin=calculate_gauquelin,
            nutation=calculate_nutation,
            local_space=calculate_local_space,
            unset=_UNSET,
            default_ayanamsa=DEFAULT_NAKSHATRA_AYANAMSA,
            default_username=DEFAULT_GEONAMES_USERNAME,
            username_warning=GEONAMES_DEFAULT_USERNAME_WARNING,
        ))

    def _return_inputs(self):
        return {
            "subject": self.subject,
            "lng": self.lng,
            "lat": self.lat,
            "tz_str": self.tz_str,
            "city": self.city,
            "nation": self.nation,
            "altitude": self.altitude,
            "active_fixed_stars": self.active_fixed_stars,
            "calculate_dignities": self.calculate_dignities,
            "calculate_nakshatra": self.calculate_nakshatra,
            "calculate_gauquelin": self.calculate_gauquelin,
            "calculate_nutation": self.calculate_nutation,
            "calculate_local_space": self.calculate_local_space,
            "nakshatra_ayanamsa": self.nakshatra_ayanamsa,
            "custom_ayanamsa_t0": self.custom_ayanamsa_t0,
            "custom_ayanamsa_ayan_t0": self.custom_ayanamsa_ayan_t0,
        }


    def next_return_from_iso_formatted_time(
        self, iso_formatted_time: str, return_type: SolarLunarReturnType, backwards: bool = False
    ) -> PlanetReturnModel:
        """
        Calculate the next planetary return occurring after a specified ISO-formatted datetime.

        This method computes the exact moment when the specified planet (Sun or Moon) returns
        to its natal position, starting the search from the provided datetime. It uses precise
        ephemeris-backend calculations to determine the exact return moment and generates a
        complete astrological chart for that calculated time.

        The calculation process:
        1. Converts the ISO datetime to Julian Day format for astronomical calculations
        2. Uses the backend's solcross_ut/mooncross_ut to find the exact
           return moment when the planet reaches its natal degree and minute
        3. Creates a complete AstrologicalSubject instance for the calculated return time
        4. Returns a comprehensive PlanetReturnModel with all chart data

        Args:
            iso_formatted_time (str): Starting datetime in ISO format for the search.
                Must be a valid ISO 8601 datetime string (e.g., "2024-01-15T10:30:00"
                or "2024-01-15T10:30:00+00:00"). The method will find the next return
                occurring after this moment, "after" being decided at the whole
                second — the resolution return instants are reported at — so the
                instant of a return this factory reported is a valid seed for the
                following (or, with ``backwards``, the preceding) return.
            return_type (SolarLunarReturnType): Type of planetary return to calculate.
                Must be either "Solar" for Sun returns or "Lunar" for Moon returns.
                This determines which planet's return cycle to compute.
            backwards (bool): If True, search backward in time for the previous
                return instead of forward. Defaults to False.

        Returns:
            PlanetReturnModel: A comprehensive Pydantic model containing complete
                astrological chart data for the calculated return moment, including:
                - Exact return datetime (UTC and local timezone)
                - All planetary positions at the return moment
                - House cusps and angles for the return location
                - Complete astrological subject data with all calculated points
                - Return type identifier and subject name
                - Julian Day Number for the return moment

        Raises:
            KerykeionException: If ``return_type`` is not "Solar" or "Lunar", if
                ``iso_formatted_time`` is not a valid ISO datetime, if the seed's
                UTC instant sits at the edge of the civil range (years 1 to 9999)
                so the search cannot start inside it, or if the return search
                steps outside the available ephemeris date range.

        Examples:
            Calculate next Solar Return after a specific date:

            >>> factory = PlanetaryReturnFactory(subject, ...)
            >>> solar_return = factory.next_return_from_iso_formatted_time(
            ...     "2024-06-15T12:00:00",
            ...     "Solar"
            ... )
            >>> print(f"Solar Return: {solar_return.iso_formatted_local_datetime}")
            >>> print(f"Sun position: {solar_return.sun.abs_pos}°")

            Calculate next Lunar Return with timezone:

            >>> lunar_return = factory.next_return_from_iso_formatted_time(
            ...     "2024-01-01T00:00:00+00:00",
            ...     "Lunar"
            ... )
            >>> print(f"Moon return in {lunar_return.tz_str}")
            >>> print(f"Return occurs: {lunar_return.iso_formatted_local_datetime}")

            Access complete chart data from return:

            >>> return_chart = factory.next_return_from_iso_formatted_time(
            ...     datetime.now().isoformat(),
            ...     "Solar"
            ... )
            >>> # Access planetary positions
            >>> print(f"Sun: {return_chart.sun.abs_pos}° in {return_chart.sun.sign}")
            >>> print(f"Moon: {return_chart.moon.abs_pos}° in {return_chart.moon.sign}")
            >>> # Access house cusps
            >>> print(f"ASC: {return_chart.first_house.abs_pos}°")
            >>> print(f"MC: {return_chart.tenth_house.abs_pos}°")

        Technical Notes:
            - Solar returns typically occur within 1-2 days of the natal birthday
            - Lunar returns occur approximately every 27.3 days (sidereal month)
            - Return moments are calculated to the second for maximum precision
            - The method accounts for leap years and varying orbital speeds
            - Return charts use the factory's configured location, not the natal location

        Use Cases:
            - Annual birthday return chart calculations
            - Monthly lunar return timing for astrological consultation
            - Research into planetary cycle patterns and timing
            - Forecasting and predictive astrology applications
            - Educational demonstrations of astronomical cycles

        See Also:
            next_return_from_year(): Simplified interface for yearly calculations
            next_return_from_date(): Date-based calculation interface
        """
        return _native.planetary_return_iso(
            configuration=self._return_inputs(),
            iso=iso_formatted_time,
            arg=return_type,
            backwards=backwards,
            mode=0,
            table=None,
            result_type=PlanetReturnModel,
        )


    def next_return_from_year(self, year: int, return_type: SolarLunarReturnType) -> PlanetReturnModel:
        """
        Calculate the planetary return occurring within a specified year.

        .. deprecated::
            Use ``next_return_from_date()`` instead. This method emits a
            DeprecationWarning and delegates to ``next_return_from_date(year, 1, 1, ...)``.

        This is a convenience method that finds the first planetary return (Solar or Lunar)
        that occurs in the given calendar year. It automatically searches from January 1st
        of the specified year and returns the first return found, making it ideal for
        annual forecasting and birthday return calculations.

        For Solar Returns, this typically finds the return closest to the natal birthday
        within that year. For Lunar Returns, it finds the first lunar return occurring
        in January of the specified year.

        The method delegates to next_return_from_date() with January 1st of the
        specified year: an inclusive midnight seed, so a return in the year's
        first second is that year's return (unlike the ISO entry point, whose
        seed's own second is excluded so a reported instant steps).

        Args:
            year (int): The calendar year to search for the return. Must be a valid
                year (typically between 1800-2200 for reliable ephemeris data).
                Examples: 2024, 2025, 1990, 2050.
            return_type (SolarLunarReturnType): The type of planetary return to calculate.
                Must be either "Solar" for Sun returns or "Lunar" for Moon returns.

        Returns:
            PlanetReturnModel: A comprehensive model containing the return chart data
                for the first return found in the specified year. Includes:
                - Exact return datetime in both UTC and local timezone
                - Complete planetary positions at the return moment
                - House cusps calculated for the factory's configured location
                - All astrological chart features and calculated points
                - Return type and subject identification

        Raises:
            KerykeionException: If ``return_type`` is not "Solar" or "Lunar", if
                ``year`` is outside the representable range (1..9999), or if the
                return search steps outside the available ephemeris date range.

        Examples:
            Calculate Solar Return for 2024:

            >>> factory = PlanetaryReturnFactory(subject, ...)
            >>> solar_return_2024 = factory.next_return_from_year(2024, "Solar")
            >>> print(f"2024 Solar Return: {solar_return_2024.iso_formatted_local_datetime}")
            >>> print(f"Birthday location: {solar_return_2024.city}, {solar_return_2024.nation}")

            Calculate first Lunar Return of 2025:

            >>> lunar_return = factory.next_return_from_year(2025, "Lunar")
            >>> print(f"First 2025 Lunar Return: {lunar_return.iso_formatted_local_datetime}")

            Compare multiple years:

            >>> for year in [2023, 2024, 2025]:
            ...     solar_return = factory.next_return_from_year(year, "Solar")
            ...     print(f"{year}: {solar_return.iso_formatted_local_datetime}")

        Practical Applications:
            - Annual Solar Return chart casting for birthday forecasting
            - Comparative analysis of return charts across multiple years
            - Research into planetary return timing patterns
            - Automated birthday return calculations for consultation
            - Educational demonstrations of annual astrological cycles

        Technical Notes:
            - Solar returns in a given year occur near but not exactly on the birthday
            - The exact date can vary by 1-2 days due to leap years and orbital mechanics
            - Lunar returns occur approximately every 27.3 days throughout the year
            - This method finds the chronologically first return in the year
            - Return moment precision is calculated to the second

        Use Cases:
            - Birthday return chart interpretation
            - Annual astrological forecasting
            - Timing analysis for major life events
            - Comparative return chart studies
            - Astrological consultation preparation

        See Also:
            next_return_from_date(): For more specific date-based searches
            next_return_from_iso_formatted_time(): For custom starting dates
        """
        return _native.planetary_return_date(
            configuration=self._return_inputs(),
            year=year,
            month=1,
            day=1,
            arg=return_type,
            backwards=False,
            mode=0,
            table=None,
            result_type=PlanetReturnModel,
            deprecated="next_return_from_year",
        )

    def next_return_from_date(
        self, year: int, month: int, day: int = 1, *, return_type: SolarLunarReturnType, backwards: bool = False
    ) -> PlanetReturnModel:
        """
        Calculate the first planetary return occurring on or after a specified date.

        This method provides precise timing control for planetary return calculations by
        searching from a specific day, month, and year. It's particularly useful for
        finding Lunar Returns when multiple returns occur within a single month
        (approximately every 27.3 days).

        The method searches from midnight (00:00:00 UTC) of the specified date,
        finding the next return that occurs from that point forward.

        Args:
            year (int): The calendar year to search within. Must be a valid year
                within the ephemeris data range (typically 1800-2200).
            month (int): The month to start the search from. Must be between 1 and 12.
            day (int): The day to start the search from. Must be a valid day for the
                specified month (1-28/29/30/31 depending on month). Defaults to 1.
            return_type (SolarLunarReturnType): The type of planetary return to calculate.
                Must be either "Solar" for Sun returns or "Lunar" for Moon returns.
            backwards (bool): If True, search backward in time for the previous
                return instead of forward. Defaults to False.

        Returns:
            PlanetReturnModel: Comprehensive return chart data for the first return
                found on or after the specified date.

        Raises:
            KerykeionException: If month is not between 1 and 12.
            KerykeionException: If day is not valid for the given month/year.
            KerykeionException: If return_type is not "Solar" or "Lunar".

        Examples:
            Find first Lunar Return after January 15, 2024:

            >>> lunar_return = factory.next_return_from_date(
            ...     2024, 1, 15, return_type="Lunar"
            ... )

            Find second Lunar Return in a month (after the first one):

            >>> # First return from start of month
            >>> first_lr = factory.next_return_from_date(2024, 1, 1, return_type="Lunar")
            >>> # Second return from middle of month
            >>> second_lr = factory.next_return_from_date(2024, 1, 15, return_type="Lunar")

        See Also:
            next_return_from_year(): For annual return calculations
            next_return_from_iso_formatted_time(): For custom datetime searches
        """
        return _native.planetary_return_date(
            configuration=self._return_inputs(),
            year=year,
            month=month,
            day=day,
            arg=return_type,
            backwards=backwards,
            mode=0,
            table=None,
            result_type=PlanetReturnModel,
            deprecated=None,
        )

    def next_return_from_month_and_year(self, year: int, month: int, return_type: SolarLunarReturnType) -> PlanetReturnModel:
        """
        DEPRECATED: Use next_return_from_date() instead.

        Calculate the first planetary return occurring in or after a specified month and year.
        This method is kept for backward compatibility and will be removed in a future version.

        Args:
            year (int): The calendar year to search within.
            month (int): The month to start the search from (1-12).
            return_type (SolarLunarReturnType): "Solar" or "Lunar".

        Returns:
            PlanetReturnModel: Return chart data for the first return found.
        """
        return _native.planetary_return_date(
            configuration=self._return_inputs(),
            year=year,
            month=month,
            day=1,
            arg=return_type,
            backwards=False,
            mode=0,
            table=None,
            result_type=PlanetReturnModel,
            deprecated="next_return_from_month_and_year",
        )

    def next_heliocentric_return(
        self,
        planet_name: str,
        start_jd: float,
        backwards: bool = False,
    ) -> PlanetReturnModel:
        """Find when a planet returns to its natal heliocentric longitude.

        Uses ``ephe.helio_cross_ut()`` to find the exact moment a planet
        returns to its natal heliocentric position.

        Args:
            planet_name: Planet name (e.g. "Mars", "Jupiter", "Saturn").
            start_jd: Julian Day to start searching from.
            backwards: If True, search backward in time.

        Returns:
            PlanetReturnModel for the heliocentric return chart.
        """
        return _native.planetary_return_julian_day(
            configuration=self._return_inputs(),
            jd=start_jd,
            arg=planet_name,
            backwards=backwards,
            mode=1,
            table=astrological_subject_factory.STANDARD_PLANETS,
            result_type=PlanetReturnModel,
        )

    def next_lunar_node_crossing(
        self,
        start_jd: float,
        backwards: bool = False,
    ) -> PlanetReturnModel:
        """Find the next moment when the Moon crosses its own node.

        Uses ``ephe.mooncross_node_ut()`` to find when the Moon's
        ecliptic latitude reaches zero (crossing the node).

        Args:
            start_jd: Julian Day to start searching from.
            backwards: If True, search backward in time.

        Returns:
            PlanetReturnModel for the node crossing chart.
        """
        return _native.planetary_return_julian_day(
            configuration=self._return_inputs(),
            jd=start_jd,
            arg=None,
            backwards=backwards,
            mode=2,
            table=None,
            result_type=PlanetReturnModel,
        )

    # ── ISO / year convenience wrappers (heliocentric + node crossing) ───────

    def next_heliocentric_return_from_iso_formatted_time(
        self,
        planet_name: str,
        iso_formatted_time: str,
        backwards: bool = False,
    ) -> PlanetReturnModel:
        """Heliocentric return searching forward (or backward) from an ISO datetime.

        Mirrors :meth:`next_return_from_iso_formatted_time` (Solar/Lunar).

        Args:
            planet_name: Planet name (e.g. "Mars", "Jupiter", "Saturn").
            iso_formatted_time: ISO 8601 datetime string to start from. Ordered
                at the whole second, so the instant of a crossing this factory
                reported is a valid seed for the following (or, with
                ``backwards``, the preceding) one.
            backwards: Search backward instead of forward.

        Returns:
            PlanetReturnModel for the heliocentric return chart.
        """
        return _native.planetary_return_iso(
            configuration=self._return_inputs(),
            iso=iso_formatted_time,
            arg=planet_name,
            backwards=backwards,
            mode=1,
            table=astrological_subject_factory.STANDARD_PLANETS,
            result_type=PlanetReturnModel,
        )

    def next_heliocentric_return_from_year(
        self,
        planet_name: str,
        year: int,
    ) -> PlanetReturnModel:
        """First heliocentric return on or after Jan 1 of *year* (UTC).

        Mirrors :meth:`next_return_from_year` (Solar/Lunar).

        Args:
            planet_name: Planet name (e.g. "Mars", "Jupiter", "Saturn").
            year: Calendar year to start searching from.

        Returns:
            PlanetReturnModel for the heliocentric return chart.
        """
        return _native.planetary_return_date(
            configuration=self._return_inputs(),
            year=year,
            month=1,
            day=1,
            arg=planet_name,
            backwards=False,
            mode=1,
            table=astrological_subject_factory.STANDARD_PLANETS,
            result_type=PlanetReturnModel,
            deprecated=None,
        )

    def next_heliocentric_return_from_date(
        self,
        planet_name: str,
        year: int,
        month: int,
        day: int = 1,
        backwards: bool = False,
    ) -> PlanetReturnModel:
        """First heliocentric return on or after a specific date (UTC).

        Mirrors :meth:`next_return_from_date` (Solar/Lunar).

        Args:
            planet_name: Planet name (e.g. "Mars", "Jupiter", "Saturn").
            year: Calendar year.
            month: Month (1-12).
            day: Day of month (default 1).
            backwards: Search backward instead of forward.

        Returns:
            PlanetReturnModel for the heliocentric return chart.
        """
        return _native.planetary_return_date(
            configuration=self._return_inputs(),
            year=year,
            month=month,
            day=day,
            arg=planet_name,
            backwards=backwards,
            mode=1,
            table=astrological_subject_factory.STANDARD_PLANETS,
            result_type=PlanetReturnModel,
            deprecated=None,
        )

    def next_lunar_node_crossing_from_iso_formatted_time(
        self,
        iso_formatted_time: str,
        backwards: bool = False,
    ) -> PlanetReturnModel:
        """Lunar node crossing searching forward (or backward) from an ISO datetime.

        Mirrors :meth:`next_return_from_iso_formatted_time` (Solar/Lunar).

        Args:
            iso_formatted_time: ISO 8601 datetime string to start from. Ordered
                at the whole second, so the instant of a crossing this factory
                reported is a valid seed for the following (or, with
                ``backwards``, the preceding) one.
            backwards: Search backward instead of forward.

        Returns:
            PlanetReturnModel for the node crossing chart.
        """
        return _native.planetary_return_iso(
            configuration=self._return_inputs(),
            iso=iso_formatted_time,
            arg=None,
            backwards=backwards,
            mode=2,
            table=None,
            result_type=PlanetReturnModel,
        )

    def next_lunar_node_crossing_from_year(
        self,
        year: int,
    ) -> PlanetReturnModel:
        """First lunar node crossing on or after Jan 1 of *year* (UTC).

        Mirrors :meth:`next_return_from_year` (Solar/Lunar).

        Args:
            year: Calendar year to start searching from.

        Returns:
            PlanetReturnModel for the node crossing chart.
        """
        return _native.planetary_return_date(
            configuration=self._return_inputs(),
            year=year,
            month=1,
            day=1,
            arg=None,
            backwards=False,
            mode=2,
            table=None,
            result_type=PlanetReturnModel,
            deprecated=None,
        )

    def next_lunar_node_crossing_from_date(
        self,
        year: int,
        month: int,
        day: int = 1,
        backwards: bool = False,
    ) -> PlanetReturnModel:
        """First lunar node crossing on or after a specific date (UTC).

        Mirrors :meth:`next_return_from_date` (Solar/Lunar).

        Args:
            year: Calendar year.
            month: Month (1-12).
            day: Day of month (default 1).
            backwards: Search backward instead of forward.

        Returns:
            PlanetReturnModel for the node crossing chart.
        """
        return _native.planetary_return_date(
            configuration=self._return_inputs(),
            year=year,
            month=month,
            day=day,
            arg=None,
            backwards=backwards,
            mode=2,
            table=None,
            result_type=PlanetReturnModel,
            deprecated=None,
        )

    # ── Internal helpers ─────────────────────────────────────────────────────
