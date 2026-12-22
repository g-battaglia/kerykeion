# ruff: noqa: E501,I001
"""
Transits Time Range Factory Module

This module provides the TransitsTimeRangeFactory class for calculating astrological
transits over specified time periods. It compares ephemeris data points (planetary
positions at different times) with a natal chart to identify when celestial bodies
form specific angular relationships (aspects).

Key Features:
    - Time-series transit calculations
    - Configurable celestial points and aspect types
    - Structured output models for data analysis
    - Integration with ephemeris data generation
    - Batch processing of multiple time points

The module generates comprehensive transit data by analyzing the angular relationships
between transiting celestial bodies and natal chart positions, creating timestamped
records of when specific geometric configurations occur.

Sampling resolution:
    Transit detection is sample-based: an aspect is only seen if at least one
    ephemeris step falls inside its orb window. Fast movers — above all the
    Moon (~13.2°/day) — stay within a tight 3° predictive orb for only a few
    hours, so daily sampling can skip entire lunar aspects or merge distinct
    passes. As a rule of thumb the step should not exceed half the in-orb
    window of the fastest active point (orb / speed); for the Moon with a 3°
    orb that means steps of ~5 hours or less. A ``logging.warning`` is
    emitted when the configured ephemeris step exceeds this threshold.

Classes:
    TransitsTimeRangeFactory: Main factory class for generating transit data

Dependencies:
    - kerykeion.AstrologicalSubjectFactory: For creating astrological subjects
    - kerykeion.aspects.AspectsFactory: For calculating angular relationships
    - kerykeion.ephemeris_data.factory: For generating time-series planetary positions
    - kerykeion.schemas: For type definitions and model structures
    - datetime: For date/time handling

Example:
    Basic usage for calculating 30-day transits:

    >>> from datetime import datetime, timedelta
    >>> from kerykeion import AstrologicalSubjectFactory
    >>> from kerykeion.ephemeris_data.factory import EphemerisDataFactory
    >>> from kerykeion.transits.factory import TransitsTimeRangeFactory
    >>>
    >>> # Create natal chart
    >>> person = AstrologicalSubjectFactory.from_birth_data(
    ...     "Subject", 1990, 1, 1, 12, 0, "New York", "US"
    ... )
    >>>
    >>> # Generate ephemeris data
    >>> start = datetime.now()
    >>> end = start + timedelta(days=30)
    >>> ephemeris_factory = EphemerisDataFactory(start, end)
    >>> ephemeris_data = ephemeris_factory.get_ephemeris_data_as_astrological_subjects()
    >>>
    >>> # Calculate transits
    >>> transit_factory = TransitsTimeRangeFactory(person, ephemeris_data)
    >>> results = transit_factory.get_transit_moments()

Author: Giacomo Battaglia
Copyright: (C) 2025 Kerykeion Project
License: AGPL-3.0
"""

from kerykeion import _native

import logging
import math

from typing import Union, List, Optional, cast
from datetime import datetime, timedelta
from kerykeion.schemas.models import AstrologicalSubjectModel
from kerykeion.astrological_subject.factory import AstrologicalSubjectFactory
from kerykeion.aspects import AspectsFactory
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.schemas.literals import AstrologicalPoint
from kerykeion.schemas.models import ActiveAspect, TransitEventModel, TransitEventsTimeRangeModel, TransitMomentModel, TransitsTimeRangeModel
from kerykeion.schemas.settings_models import KerykeionSettingsModel
from kerykeion.settings.config_constants import (
    DEFAULT_ACTIVE_POINTS,
    DEFAULT_ACTIVE_ASPECTS,
    PREDICTIVE_ACTIVE_ASPECTS,
)
from pathlib import Path

from kerykeion.settings.chart_defaults import DEFAULT_CHART_ASPECTS_SETTINGS, DEFAULT_CELESTIAL_POINTS_SETTINGS
from kerykeion.aspects.factory import AXES_LIST, SINGLE_CHART_ARTIFACT_PAIRS

class TransitsTimeRangeFactory:
    """
    Factory class for calculating astrological transits over time periods.

    This class analyzes the angular relationships (aspects) between transiting
    celestial bodies and natal chart positions across multiple time points,
    generating structured transit data for astrological analysis.

    The factory compares ephemeris data points (representing planetary positions
    at different moments) with a natal chart to identify when specific geometric
    configurations occur between transiting and natal celestial bodies.

    Args:
        natal_chart (AstrologicalSubjectModel): The natal chart used as the reference
            point for transit calculations. All transiting positions are compared
            against this chart's planetary positions.
        ephemeris_data_points (List[AstrologicalSubjectModel]): A list of astrological
            subject models representing different moments in time, typically generated
            by EphemerisDataFactory. Each point contains planetary positions for
            a specific date/time.
        active_points (List[AstrologicalPoint], optional): List of celestial bodies
            to include in aspect calculations (e.g., Sun, Moon, planets, asteroids).
            Defaults to DEFAULT_ACTIVE_POINTS.
        active_aspects (List[ActiveAspect], optional): List of aspect types to
            calculate (e.g., conjunction, opposition, trine, square, sextile).
            Defaults to PREDICTIVE_ACTIVE_ASPECTS (tight 3° predictive orbs).
        settings_file (Union[Path, KerykeionSettingsModel, dict, None], optional):
            Configuration settings for calculations. Can be a file path, settings
            model, dictionary, or None for defaults. Defaults to None.
        axis_orb_limit (float | None, optional): Optional orb threshold for aspects that
            involve a chart axis (Ascendant/Descendant/Medium_Coeli/Imum_Coeli). Transit aspects are computed via
            the dual-chart path, so when this is set, transit-to-axis aspects whose orb is
            greater than or equal to the threshold are discarded. ``None`` (the default)
            disables axis-specific filtering.

    Attributes:
        natal_chart: The reference natal chart for transit calculations.
        ephemeris_data_points: Time-series planetary position data.
        active_points: Celestial bodies included in calculations.
        active_aspects: Aspect types considered for analysis.
        settings_file: Configuration settings for the calculations.
        axis_orb_limit: Optional orb threshold for transit aspects involving a chart axis
            (Ascendant/Descendant/Medium_Coeli/Imum_Coeli); see the constructor argument.

    Examples:
        Basic transit calculation:

        >>> natal_chart = AstrologicalSubjectFactory.from_birth_data(...)
        >>> ephemeris_data = ephemeris_factory.get_ephemeris_data_as_astrological_subjects()
        >>> factory = TransitsTimeRangeFactory(natal_chart, ephemeris_data)
        >>> transits = factory.get_transit_moments()

        Custom configuration:

        >>> custom_points = ["Sun", "Moon"]
        >>> custom_aspects = [
        ...     {"name": "conjunction", "degree": 0, "orb": 8},
        ...     {"name": "opposition", "degree": 180, "orb": 8},
        ... ]
        >>> factory = TransitsTimeRangeFactory(
        ...     natal_chart, ephemeris_data,
        ...     active_points=custom_points,
        ...     active_aspects=custom_aspects
        ... )

    Note:
        - Calculation time scales with the number of ephemeris data points
        - More active points and aspects increase computational requirements
        - The natal chart's coordinate system should match the ephemeris data:
          a mismatch in zodiac_type / sidereal_mode / perspective_type is
          detected at construction time and reported via ``logging.warning``
    """

    def __init__(
        self,
        natal_chart: AstrologicalSubjectModel,
        ephemeris_data_points: List[AstrologicalSubjectModel],
        active_points: Optional[List[AstrologicalPoint]] = None,
        active_aspects: Optional[List[ActiveAspect]] = None,
        settings_file: Union[Path, KerykeionSettingsModel, dict, None] = None,
        *,
        axis_orb_limit: Optional[float] = None,
    ):
        """
        Initialize the TransitsTimeRangeFactory with calculation parameters.

        Sets up the factory with all necessary data and configuration for calculating
        transits across the specified time period. The natal chart serves as the
        reference point, while ephemeris data points provide the transiting positions
        for comparison.

        Args:
            natal_chart (AstrologicalSubjectModel): Reference natal chart containing
                the baseline planetary positions for transit calculations.
            ephemeris_data_points (List[AstrologicalSubjectModel]): Time-ordered list
                of planetary positions representing different moments in time.
                Typically generated by EphemerisDataFactory.
            active_points (List[AstrologicalPoint], optional): Celestial bodies to
                include in aspect calculations. Determines which planets/points are
                analyzed for aspects. Defaults to DEFAULT_ACTIVE_POINTS.
            active_aspects (List[ActiveAspect], optional): Types of angular relationships
                to calculate between natal and transiting positions. Defaults to
                PREDICTIVE_ACTIVE_ASPECTS (tight 3° predictive orbs).
            settings_file (Union[Path, KerykeionSettingsModel, dict, None], optional):
                Configuration settings for orb tolerances, calculation methods, and
                other parameters. Defaults to None (uses system defaults).
            axis_orb_limit (float | None, optional): Optional orb threshold for
                chart axes applied during aspect calculations.

        Note:
            - All ephemeris data points should use the same coordinate system as
              the natal chart: a ``logging.warning`` is emitted when the points'
              frame metadata (zodiac_type / sidereal_mode / perspective_type)
              differs from the natal chart's
            - The order of ephemeris_data_points determines the chronological sequence
            - Settings affect orb tolerances and calculation precision
        """
        self.__dict__.update(_native.transits_initialize(
            natal=natal_chart, samples=ephemeris_data_points, points=active_points,
            aspects=active_aspects, settings_file=settings_file, axis=axis_orb_limit,
            default_points=DEFAULT_ACTIVE_POINTS, default_aspects=PREDICTIVE_ACTIVE_ASPECTS,
        ))



    def get_transit_moments(self, include_subjects: bool = False) -> TransitsTimeRangeModel:
        """
        Calculate and generate transit data for all configured time points.

        This method processes each ephemeris data point to identify angular relationships
        (aspects) between transiting celestial bodies and natal chart positions. It
        creates a comprehensive model containing all transit moments with their
        corresponding aspects and timestamps.

        The calculation process:
        1. Iterates through each ephemeris data point chronologically
        2. Compares transiting planetary positions with natal chart positions
        3. Identifies aspects that fall within the configured orb tolerances
        4. Creates timestamped transit moment records
        5. Compiles all data into a structured model for analysis

        Args:
            include_subjects: When True, every transit moment also carries the
                transiting subject it was computed from (``TransitMomentModel.subject``):
                positions, signs, lunar phase, motion state and — if the ephemeris
                series was built with ``calculate_dignities=True`` — essential
                dignities. Defaults to False, which leaves ``subject`` at None and
                the payload as it always was.

        Returns:
            TransitsTimeRangeModel: A comprehensive model containing:
                - dates (List[str]): ISO-formatted datetime strings for all data points
                - subject (AstrologicalSubjectModel): The natal chart used as reference
                - transits (List[TransitMomentModel]): Chronological list of transit moments,
                  each containing:
                  * date (str): ISO-formatted timestamp for the transit moment
                  * aspects (List[AspectModel]): All aspects formed at this moment
                    between transiting and natal positions
                  * subject (Optional[AstrologicalSubjectModel]): The transiting
                    subject, only when ``include_subjects`` is True

        Examples:
            Basic usage:

            >>> factory = TransitsTimeRangeFactory(natal_chart, ephemeris_data)
            >>> results = factory.get_transit_moments()
            >>>
            >>> # Access specific data
            >>> all_dates = results.dates
            >>> first_transit = results.transits[0]
            >>> aspects_at_first_moment = first_transit.aspects

            Processing results:

            >>> results = factory.get_transit_moments()
            >>> for transit_moment in results.transits:
            ...     print(f"Date: {transit_moment.date}")
            ...     for aspect in transit_moment.aspects:
            ...         print(f"  {aspect.p1_name} {aspect.aspect} {aspect.p2_name}")

        Performance Notes:
            - Calculation time is proportional to: number of time points × active points × active aspects
            - Large datasets may require significant processing time
            - Memory usage scales with the number of aspects found
            - Consider filtering active_points and active_aspects for better performance

        See Also:
            TransitMomentModel: Individual transit moment structure
            TransitsTimeRangeModel: Complete transit dataset structure
            AspectsFactory: Underlying aspect calculation engine
        """
        return _native.transits_moments(
            inputs={
                "natal": self.natal_chart,
                "samples": self.ephemeris_data_points,
                "points": self.active_points,
                "aspects": self.active_aspects,
                "axis": self.axis_orb_limit,
            },
            include=include_subjects,
            defaults=DEFAULT_ACTIVE_ASPECTS, base=DEFAULT_CHART_ASPECTS_SETTINGS,
            celestial=DEFAULT_CELESTIAL_POINTS_SETTINGS, axes=AXES_LIST,
            artifacts=SINGLE_CHART_ARTIFACT_PAIRS,
        )

    def get_transit_events(
        self, *, refine_exact_moments: bool = False, refinement_iterations: int = 21
    ) -> TransitEventsTimeRangeModel:
        """Group transit moments into discrete transit events.

        Unlike ``get_transit_moments()`` which returns raw snapshots, this
        method identifies when aspects begin applying, reach exactness (minimum
        orb), and finish separating — producing a timeline of transit events.

        Algorithm:
            1. Get all transit moments via get_transit_moments()
            2. Track each unique (p1, p2, aspect) combination
            3. Split each track into separate events whenever the in-orb
               samples are not consecutive (gap > ~1.5x the sampling step),
               so recurring aspects (e.g. monthly lunar conjunctions or the
               multiple passes of a retrograde transit) yield one event per
               pass instead of one merged event
            4. Find the moment with minimum orb as the "exact" moment of each event
            5. Calculate orb rate of change at exact moment (degrees/day)
            6. (Optional) Refine exact_moment via ternary search for sub-step precision

        ``applying_start`` / ``separating_end`` are ``None`` when that phase
        was not sampled — because the event was truncated at a range edge, or
        because the sampling step was too coarse to capture that side of a
        fast pass (see the undersampling warning). The boundary is unknown in
        both cases.

        Args:
            refine_exact_moments: If True, uses a ternary search between the
                two ephemeris steps bracketing the minimum orb to refine the
                exact moment to sub-minute precision. Each iteration shrinks
                the uncertainty interval to two-thirds. Added in v6.0.
            refinement_iterations: Number of ternary-search iterations
                (default 21, equivalent to 12 exact halvings — sub-minute
                precision for daily steps). Added in v6.0.

        Returns:
            TransitEventsTimeRangeModel with sorted transit events.
        """
        return _native.transits_events(
            inputs={
                "natal": self.natal_chart,
                "samples": self.ephemeris_data_points,
                "points": self.active_points,
                "aspects": self.active_aspects,
                "axis": self.axis_orb_limit,
            },
            refine=refine_exact_moments, iterations=refinement_iterations,
            defaults=DEFAULT_ACTIVE_ASPECTS, base=DEFAULT_CHART_ASPECTS_SETTINGS,
            celestial=DEFAULT_CELESTIAL_POINTS_SETTINGS, axes=AXES_LIST,
            artifacts=SINGLE_CHART_ARTIFACT_PAIRS,
        )
