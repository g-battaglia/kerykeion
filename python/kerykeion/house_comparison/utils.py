# ruff: noqa: E501, F401, I001
"""
House Comparison Utilities

Utility functions for calculating house placement relationships between astrological subjects.
Provides core calculation logic for determining where points from one subject fall within
another subject's house system.

Author: Giacomo Battaglia
Copyright: (C) 2025 Kerykeion Project
License: AGPL-3.0
"""

from kerykeion import _native

from kerykeion.schemas.models import (
    AstrologicalSubjectModel,
    PlanetReturnModel,
    PointInHouseModel,
)
from kerykeion.schemas.literals import AstrologicalPoint
from kerykeion.settings.config_constants import DEFAULT_ACTIVE_POINTS
from kerykeion.utilities.core import get_planet_house, get_house_number, get_houses_list
from typing import Union


def calculate_points_in_reciprocal_houses(
    point_subject: Union[AstrologicalSubjectModel, PlanetReturnModel],
    house_subject: Union[AstrologicalSubjectModel, PlanetReturnModel],
    active_points: list[AstrologicalPoint] = DEFAULT_ACTIVE_POINTS,
) -> list[PointInHouseModel]:
    """
    Calculate house placements of one subject's points within another subject's house system.

    Analyzes where each astrological point from the point_subject falls within the
    house structure of the house_subject. Creates detailed mapping including both
    the point's original house position and its projected house placement.

    Args:
        point_subject: Subject whose astrological points are being analyzed
        house_subject: Subject whose house system provides the projection framework
        active_points: List of astrological points to include in the analysis.
                      Defaults to standard active points configuration.

    Returns:
        list[PointInHouseModel]: List of point placement models containing detailed
                                information about each point's house relationships,
                                including original and projected house positions.

    Note:
        Only processes points that exist in both the point_subject's active_points
        and the provided active_points list. Points with None values are skipped.

    Example:
        >>> points_in_houses = calculate_points_in_reciprocal_houses(
        ...     natal_chart, partner_chart, ["Sun", "Moon"]
        ... )
        >>> sun_placement = points_in_houses[0]  # Assuming Sun is first
        >>> print(f"Sun falls in house: {sun_placement.projected_house_name}")
    """
    return _native.house_comparison_points(
        first=point_subject,
        second=house_subject,
        active=active_points,
    )


def calculate_cusps_in_reciprocal_houses(
    cusp_subject: Union[AstrologicalSubjectModel, PlanetReturnModel],
    house_subject: Union[AstrologicalSubjectModel, PlanetReturnModel],
) -> list[PointInHouseModel]:
    """
    Calculate house placements of one subject's house cusps within another subject's house system.

    Analyzes where each house cusp from the cusp_subject falls within the
    house structure of the house_subject. Creates detailed mapping including both
    the cusp's original house position and its projected house placement.

    Args:
        cusp_subject: Subject whose house cusps are being analyzed
        house_subject: Subject whose house system is used for projection

    Returns:
        List of PointInHouseModel objects representing cusp placements
    """
    return _native.house_comparison_cusps(first=cusp_subject, second=house_subject)
