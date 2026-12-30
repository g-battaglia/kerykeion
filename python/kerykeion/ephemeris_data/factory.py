"""
Ephemeris Data Factory Module

This module provides the EphemerisDataFactory class for generating time-series
astrological ephemeris data. It enables the creation of comprehensive astronomical
and astrological datasets across specified date ranges with flexible time intervals
and calculation parameters.

Key Features:
    - Time-series ephemeris data generation
    - Multiple time interval support (days, hours, minutes)
    - Configurable astrological calculation systems
    - Built-in performance safeguards and limits
    - Multiple output formats (dictionaries or model instances)
    - Complete AstrologicalSubject instance generation

The module supports both lightweight data extraction (via get_ephemeris_data)
and full-featured astrological analysis (via get_ephemeris_data_as_astrological_subjects),
making it suitable for various use cases from simple data collection to complex
astrological research and analysis applications.

Classes:
    EphemerisDataFactory: Main factory class for generating ephemeris data

Dependencies:
    - kerykeion.AstrologicalSubjectFactory: For creating astrological subjects
    - kerykeion.utilities.core: For house and planetary data extraction
    - kerykeion.schemas: For type definitions and model structures
    - datetime: For date/time handling
    - logging: For performance warnings

Example:
    Basic usage for daily ephemeris data:

    >>> from datetime import datetime
    >>> from kerykeion.ephemeris_data.factory import EphemerisDataFactory
    >>>
    >>> start = datetime(2024, 1, 1)
    >>> end = datetime(2024, 1, 31)
    >>> factory = EphemerisDataFactory(start, end)
    >>> data = factory.get_ephemeris_data()
    >>> print(f"Generated {len(data)} data points")

Author: Giacomo Battaglia
Copyright: (C) 2025 Kerykeion Project
License: AGPL-3.0
"""

import logging
import math
from datetime import datetime, timedelta, timezone
from typing import Any, Iterator, List, Literal, Optional

from kerykeion import _native
from kerykeion.astrological_subject.factory import (
    DEFAULT_HOUSES_SYSTEM_IDENTIFIER,
    DEFAULT_PERSPECTIVE_TYPE,
    DEFAULT_ZODIAC_TYPE,
    AstrologicalSubjectFactory,
)
from kerykeion.schemas import (
    EphemerisDictModel,
    HousesSystemIdentifier,
    PerspectiveType,
    SiderealMode,
    ZodiacType,
)
from kerykeion.schemas.literals import AstrologicalPoint
from kerykeion.schemas.models import AstrologicalSubjectModel
from kerykeion.utilities.core import (
    get_available_astrological_points_list,
    get_houses_list,
    localize_naive_with_longitude_lmt,
    normalize_zodiac_type,
    safe_timezone,
    utc_to_local_with_longitude_lmt,
)

class EphemerisDataFactory:
    """
    A factory class for generating ephemeris data over a specified date range.

    This class calculates astrological ephemeris data (planetary positions, house cusps
    and, when requested via ``active_fixed_stars``, fixed star positions) for a sequence
    of dates, allowing for detailed astronomical calculations across time periods.
    It supports different time intervals (days, hours, or minutes) and various astrological
    calculation systems.

    The factory creates data points at regular intervals between start and end dates,
    with built-in safeguards to prevent excessive computational loads through configurable
    maximum limits.

    Args:
        start_datetime (datetime): The starting date and time for ephemeris calculations.
        end_datetime (datetime): The ending date and time for ephemeris calculations.
        step_type (Literal["days", "hours", "minutes"], optional): The time interval unit
            for data points. Defaults to "days".
        step (int, optional): The number of units to advance for each data point.
            For example, step=2 with step_type="days" creates data points every 2 days.
            Defaults to 1.
        lat (float, optional): Geographic latitude in decimal degrees for calculations.
            Positive values for North, negative for South. Defaults to 51.4769 (Greenwich).
        lng (float, optional): Geographic longitude in decimal degrees for calculations.
            Positive values for East, negative for West. Defaults to 0.0005 (Greenwich).
        tz_str (str, optional): Timezone identifier (e.g., "Europe/London", "America/New_York").
            Defaults to "Etc/UTC".
        is_dst (bool, optional): Which reading to take when a transition makes a
            sample's wall time non-unique. The contract is the UTC offset, not the
            season: True selects the LARGER offset, False the SMALLER. It applies to
            skipped wall times as well as repeated ones, picking one side of the gap.
            Defaults to False, i.e. the smaller offset for any non-unique sample.
        zodiac_type (ZodiacType, optional): The zodiac system to use (tropical or sidereal).
            Defaults to DEFAULT_ZODIAC_TYPE.
        sidereal_mode (Union[SiderealMode, None], optional): The sidereal calculation mode
            if using sidereal zodiac. Only applies when zodiac_type is sidereal.
            Defaults to None.
        houses_system_identifier (HousesSystemIdentifier, optional): The house system
            for astrological house calculations (e.g., Placidus, Koch, Equal).
            Defaults to DEFAULT_HOUSES_SYSTEM_IDENTIFIER.
        perspective_type (PerspectiveType, optional): The calculation perspective
            (geocentric, heliocentric, etc.). Defaults to DEFAULT_PERSPECTIVE_TYPE.
        max_days (Union[int, None], optional): Maximum number of daily data points allowed.
            Set to None to disable this safety check. Defaults to 730 (2 years).
        max_hours (Union[int, None], optional): Maximum number of hourly data points allowed.
            Set to None to disable this safety check. Defaults to 8760 (1 year).
        max_minutes (Union[int, None], optional): Maximum number of minute-interval data points.
            Set to None to disable this safety check. Defaults to 525600 (1 year).
        custom_ayanamsa_t0 (Union[float, None], optional): The reference epoch (as a Julian day)
            for a custom ayanamsa definition. Only used when sidereal_mode is "USER".
            Defaults to None.
        custom_ayanamsa_ayan_t0 (Union[float, None], optional): The ayanamsa value (in degrees)
            at the reference epoch t0. Only used when sidereal_mode is "USER".
            Defaults to None.
        active_points (Union[List[AstrologicalPoint], None], optional): Points to
            calculate on every generated subject. Defaults to None, which uses
            DEFAULT_ACTIVE_POINTS. Pass the same list you give the consumer
            (e.g. TransitsTimeRangeFactory with asteroids/TNOs) — aspects can
            only be detected for points present on BOTH the natal and the
            ephemeris subjects.
        active_fixed_stars (Union[List[str], None], optional): Fixed star names to
            calculate on every generated subject (same contract as
            ``AstrologicalSubjectFactory.from_birth_data``). When non-empty, each
            sample returned by ``get_ephemeris_data`` additionally carries a
            ``"fixed_stars"`` key with the calculated star point models, and the
            subjects returned by ``get_ephemeris_data_as_astrological_subjects``
            expose them via ``subject.fixed_stars``. Defaults to None, which adds
            no ``"fixed_stars"`` key to the samples. (Independently of this
            argument, every sample carries ``"ephemeris_warnings"`` since a75.)
        altitude (float, optional): Observer height above sea level in metres. Only
            the ``Topocentric`` perspective reads it; every other perspective ignores
            it. Defaults to None (sea level), matching what the single-subject path
            assumes for the same input. Placed last rather than beside ``lat``/``lng``
            so that existing positional callers keep binding to the same parameters.
        calculate_dignities (bool, optional): Compute essential dignities on every
            generated subject (same contract as
            ``AstrologicalSubjectFactory.from_birth_data``), so each planet carries
            ``essential_dignity`` and ``dignity_score``. Defaults to False. Appended
            after ``altitude`` for the same positional-contract reason.

    Raises:
        ValueError: If step_type is not one of "days", "hours", or "minutes".
        ValueError: If the calculated number of data points exceeds the respective maximum limit.
        ValueError: If no valid dates are generated from the input parameters.

    Examples:
        Create daily ephemeris data for a month:

        >>> from datetime import datetime
        >>> start = datetime(2024, 1, 1)
        >>> end = datetime(2024, 1, 31)
        >>> factory = EphemerisDataFactory(start, end)
        >>> data = factory.get_ephemeris_data()

        Create hourly data for a specific location:

        >>> factory = EphemerisDataFactory(
        ...     start, end,
        ...     step_type="hours",
        ...     lat=40.7128,  # New York
        ...     lng=-74.0060,
        ...     tz_str="America/New_York"
        ... )
        >>> subjects = factory.get_ephemeris_data_as_astrological_subjects()

    Note:
        Large date ranges with small step intervals can generate thousands of data points,
        which may require significant computation time and memory. The factory includes
        warnings for calculations exceeding 1000 data points and enforces maximum limits
        to prevent system overload.
    """

    def __init__(
        self,
        start_datetime: datetime,
        end_datetime: datetime,
        step_type: Literal["days", "hours", "minutes"] = "days",
        step: int = 1,
        lat: float = 51.4769,
        lng: float = 0.0005,
        tz_str: str = "Etc/UTC",
        is_dst: bool = False,
        zodiac_type: ZodiacType = DEFAULT_ZODIAC_TYPE,
        sidereal_mode: Optional[SiderealMode] = None,
        houses_system_identifier: HousesSystemIdentifier = DEFAULT_HOUSES_SYSTEM_IDENTIFIER,
        perspective_type: PerspectiveType = DEFAULT_PERSPECTIVE_TYPE,
        max_days: Optional[int] = 730,
        max_hours: Optional[int] = 8760,
        max_minutes: Optional[int] = 525600,
        custom_ayanamsa_t0: Optional[float] = None,
        custom_ayanamsa_ayan_t0: Optional[float] = None,
        active_points: Optional[List[AstrologicalPoint]] = None,
        active_fixed_stars: Optional[List[str]] = None,
        # Last, not beside lat/lng where it belongs semantically: the parameter
        # order here is a public contract, and slotting a new one into the middle
        # would rebind every positional argument after it.
        altitude: Optional[float] = None,
        calculate_dignities: bool = False,
    ):
        """Prepare the date grid and calculation settings described on the class.

        Bounds are datetimes; step counts use step_type units, coordinates are
        north/east degrees and altitude is metres. Point/star selection and
        dignities are retained for later data methods. Invalid steps, limits or
        empty grids raise ValueError during initialization; no series of chart
        positions is returned by this constructor.

        The default is_dst=False selects the smaller offset. Pass None to raise
        KerykeionException on a fold or gap from 1902 on. Earlier civil-time
        changes use the preceding offset and log an informational message.
        """
        self.__dict__.update(_native.ephemeris_series_initialize(
            start=start_datetime, end=end_datetime, kind=step_type, step=step, lat=lat, lng=lng, tz_str=tz_str, is_dst=is_dst, zodiac_type=zodiac_type, sidereal_mode=sidereal_mode, houses_system_identifier=houses_system_identifier, perspective_type=perspective_type, max_days=max_days, max_hours=max_hours, max_minutes=max_minutes, custom_ayanamsa_t0=custom_ayanamsa_t0, custom_ayanamsa_ayan_t0=custom_ayanamsa_ayan_t0, active_points=active_points, active_fixed_stars=active_fixed_stars, altitude=altitude, calculate_dignities=calculate_dignities,
        ))

    def get_ephemeris_data(self, as_model: bool = False) -> list:
        """
        Generate ephemeris data for the specified date range.

        This method creates a comprehensive dataset containing planetary positions and
        astrological house cusps for each date in the configured time series. The data
        is structured for easy consumption by astrological applications and analysis tools.

        The returned data includes all available astrological points (planets, asteroids,
        lunar nodes, etc.) as configured by the perspective type, along with complete
        house cusp information for each calculated moment.

        Args:
            as_model (bool, optional): If True, returns data as validated model instances
                (EphemerisDictModel objects) which provide type safety and validation.
                If False, returns raw dictionary data for maximum flexibility.
                Defaults to False.

        Returns:
            list: A list of ephemeris data points, where each element represents one
                calculated moment in time. The structure depends on the as_model parameter:

                If as_model=False (default):
                    List of dictionaries with keys:
                    - "date" (str): ISO format datetime string (e.g., "2020-01-01T00:00:00")
                    - "planets" (list): List of KerykeionPointModel instances (attribute
                      or subscript access: 'name', 'abs_pos', 'sign', 'speed', etc.)
                    - "houses" (list): List of KerykeionPointModel instances for the
                      house cusps (same access patterns)
                    - "ephemeris_warnings" (list): ALWAYS present since 6.0.0a75.
                      List of EphemerisWarningModel entries describing optional
                      points that no permitted source could produce; an empty list
                      when nothing was omitted. This key is new in a75: samples are
                      NOT key-identical to earlier releases, so consumers that
                      validate keys strictly must accept it.
                    - "polar_house_fallbacks" (list): ALWAYS present. List of
                      PolarHouseFallbackModel entries describing any polar house
                      substitution or Gauquelin latitude fallback used for that
                      sample; an empty list when no fallback was needed.
                    - "fixed_stars" (list): ONLY present when the factory was built
                      with a non-empty ``active_fixed_stars``. List of the calculated
                      fixed star KerykeionPointModel instances (same shape as
                      ``subject.fixed_stars``). Without requested stars the key is
                      absent.

                If as_model=True:
                    List of EphemerisDictModel instances providing the same data
                    with type validation and structured access.

        Examples:
            Basic usage with dictionary output:

            >>> factory = EphemerisDataFactory(start_date, end_date)
            >>> data = factory.get_ephemeris_data()
            >>> print(f"Sun position: {data[0]['planets'][0]['abs_pos']}")
            >>> print(f"First house cusp: {data[0]['houses'][0]['abs_pos']}")

            Using model instances for type safety:

            >>> data_models = factory.get_ephemeris_data(as_model=True)
            >>> first_point = data_models[0]
            >>> print(f"Date: {first_point.date}")
            >>> print(f"Number of planets: {len(first_point.planets)}")

        Note:
            - To save memory, a sample may be converted to its models before the next
              one is calculated. All samples are calculated first when a kerykeion
              service or model is replaced, when DEBUG logging is enabled, from 60
              degrees of latitude, and when the first sample logs a warning. In any
              other case, a model replaced by a logging handler during the series
              applies from the sample that logged the message.
            - The calculation time is proportional to the number of data points
            - For large datasets (>1000 points), consider using the method in batches
            - Planet order and availability depend on the configured perspective type
            - House system affects the house cusp calculations
            - All positions are in the configured zodiac system (tropical/sidereal)
        """
        return _native.ephemeris_series_data(
            factory=self, as_model=as_model, result_type=EphemerisDictModel,
        )

    def iter_ephemeris_data(self, as_model: bool = False) -> Iterator[dict[str, Any] | EphemerisDictModel]:
        """Yield one complete sample at a time without retaining prior samples.

        Each subject finishes its backend session before being yielded. Closing
        or abandoning the iterator therefore leaves no native session held.
        Existing list-returning APIs retain their ordering and output contract.
        """
        return _native.ephemeris_series_iter(
            factory=self, as_model=as_model, result_type=EphemerisDictModel,
        )

    def get_ephemeris_data_as_astrological_subjects(self, as_model: bool = False) -> list[AstrologicalSubjectModel]:
        """
        Generate ephemeris data as complete AstrologicalSubject instances.

        This method creates fully-featured AstrologicalSubjectModel instances for each
        date in the configured time series. Unlike the dictionary-based approach of
        get_ephemeris_data(), this method returns Pydantic models with attribute access
        to all computed positions.

        Args:
            as_model: Unused parameter retained for backward compatibility. Ignored.

        Returns:
            list[AstrologicalSubjectModel]: A list of subject model instances.
                Each element represents one calculated moment in time.

                Each subject contains:
                - All planetary and astrological point positions (e.g., ``subject.sun.sign``)
                - Complete house system calculations (e.g., ``subject.first_house.sign``)
                - Fixed stars requested via ``active_fixed_stars`` (``subject.fixed_stars``)
                - Lunar phase data
                - JSON serialization via Pydantic

        Examples:
            Basic usage for accessing individual chart features:

            >>> factory = EphemerisDataFactory(start_date, end_date)
            >>> subjects = factory.get_ephemeris_data_as_astrological_subjects()
            >>>
            >>> # Access planetary data via attributes
            >>> sun_sign = subjects[0].sun.sign
            >>> moon_abs_pos = subjects[0].moon.abs_pos
            >>>
            >>> # Access house cusps
            >>> asc_sign = subjects[0].first_house.sign

            Batch processing for analysis:

            >>> subjects = factory.get_ephemeris_data_as_astrological_subjects()
            >>> sun_positions = [subj.sun.abs_pos for subj in subjects]
            >>> # Analyze sun position changes over time

        Use Cases:
            - Time-series astrological analysis
            - Planetary motion tracking
            - Aspect pattern analysis over time
            - Chart animation data generation
            - Astrological research and statistics
            - Progressive chart calculations

        Performance Notes:
            - More computationally intensive than get_ephemeris_data()
            - Each subject performs full astrological calculations
            - Memory usage scales with the number of data points
            - Consider processing in batches for very large date ranges
            - Ideal for comprehensive analysis requiring full chart features

        See Also:
            get_ephemeris_data(): For lightweight dictionary-based ephemeris data
            AstrologicalSubject: For details on available methods and properties
        """
        return _native.ephemeris_series_subjects(factory=self)
