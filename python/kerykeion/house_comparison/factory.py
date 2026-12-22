# ruff: noqa: E501, F401, I001
"""
House Comparison Factory Module

Provides factory class for house comparison analysis between astrological subjects.
Enables bidirectional analysis of astrological point placements in house systems.

Author: Giacomo Battaglia
Copyright: (C) 2025 Kerykeion Project
License: AGPL-3.0
"""

from kerykeion import _native

from kerykeion.house_comparison.utils import (
    calculate_points_in_reciprocal_houses,
    calculate_cusps_in_reciprocal_houses,
)
from typing import Union
from kerykeion.settings.config_constants import DEFAULT_ACTIVE_POINTS
from kerykeion.schemas.models import (
    AstrologicalSubjectModel,
    HouseComparisonModel,
    PlanetReturnModel,
)
from kerykeion.schemas.literals import AstrologicalPoint


class HouseComparisonFactory:
    """
    Factory for creating house comparison analyses between two astrological subjects.

    Analyzes placement of astrological points from one subject within the house system
    of another subject, performing bidirectional analysis for synastry studies and
    subject comparisons. Supports both natal subjects and planetary return subjects.

    Attributes:
        first_subject: First astrological subject (natal or return subject)
        second_subject: Second astrological subject (natal or return subject)
        active_points: List of astrological points to include in analysis

    Example:
        >>> natal_chart = AstrologicalSubjectFactory.from_birth_data(
        ...     "Person A", 1990, 5, 15, 10, 30, "Rome", "IT"
        ... )
        >>> partner_chart = AstrologicalSubjectFactory.from_birth_data(
        ...     "Person B", 1992, 8, 23, 14, 45, "Milan", "IT"
        ... )
        >>> factory = HouseComparisonFactory(natal_chart, partner_chart)
        >>> comparison = factory.get_house_comparison()

    """

    def __init__(
        self,
        first_subject: Union["AstrologicalSubjectModel", "PlanetReturnModel"],
        second_subject: Union["AstrologicalSubjectModel", "PlanetReturnModel"],
        active_points: list[AstrologicalPoint] = DEFAULT_ACTIVE_POINTS,
    ):
        """
        Initialize the house comparison factory.

        Args:
            first_subject: First astrological subject for comparison
            second_subject: Second astrological subject for comparison
            active_points: List of astrological points to include in analysis.
                          Defaults to standard active points.

        Note:
            Both subjects must have valid house system data for accurate analysis.
            They must also share the same reference frame (zodiac, perspective,
            sidereal mode); overlaying a Tropical chart's points on a Sidereal
            chart's houses (or vice versa) is astronomically meaningless.
        """
        # Reject mixed reference frames early (mirrors CompositeSubjectFactory and
        # the aspects/relationship-score entry points). The house *system* may
        # legitimately differ between the two subjects, so it is not checked here.
        self.__dict__.update(_native.house_comparison_initialize(
            first=first_subject, second=second_subject, active=active_points,
        ))

    def get_house_comparison(self) -> "HouseComparisonModel":
        """
        Generate bidirectional house comparison analysis between the two subjects.

        Calculates where each active astrological point from one subject falls within
        the house system of the other subject, and vice versa.

        Returns:
            HouseComparisonModel: Model containing:
                - first_subject_name: Name of the first subject
                - second_subject_name: Name of the second subject
                - first_points_in_second_houses: First subject's points in second subject's houses
                - second_points_in_first_houses: Second subject's points in first subject's houses

        Note:
            Analysis scope is determined by the active_points list. Only specified
            points will be included in the results.
        """
        return _native.house_comparison_compute(
            first=self.first_subject, second=self.second_subject, active=self.active_points,
        )
