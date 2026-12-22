# -*- coding: utf-8 -*-
"""
This is part of Kerykeion (C) 2025 Giacomo Battaglia

Context Serializer Module

This module provides functionality to transform Kerykeion Pydantic models
into XML representations suitable for AI consumption. The output is strictly
non-qualitative and non-interpretive, providing factual representations
of astrological data in semantic XML format.

Optional/None fields are omitted from the output rather than rendered as empty.

See https://www.kerykeion.net/python-library/docs/v6/context_serializer for the
reference; entry point ``kerykeion.to_context``.
"""

from __future__ import annotations

from typing import Optional, Union
from kerykeion import _native
from xml.sax.saxutils import escape, quoteattr
from kerykeion.settings.config_constants import AXES_AND_NODES_IN_READING_ORDER
from kerykeion.schemas.models import (
    KerykeionPointModel,
    LunarPhaseModel,
    AstrologicalSubjectModel,
    CompositeSubjectModel,
    PlanetReturnModel,
    AspectModel,
    SingleChartDataModel,
    DualChartDataModel,
    ElementDistributionModel,
    QualityDistributionModel,
    TransitMomentModel,
    TransitsTimeRangeModel,
    PointInHouseModel,
    HouseComparisonModel,
    MoonPhaseOverviewModel,
)
from kerykeion.secondary_progressions import SolarArcSubjectModel
from kerykeion.midpoints import MidpointModel
from kerykeion.utilities.core import (
    format_absolute_degrees,
    format_degrees_below_bound,
    format_timedelta_hhmm,
)


# Mapping from abbreviated sign names to full names
SIGN_FULL_NAMES = {
    "Ari": "Aries",
    "Tau": "Taurus",
    "Gem": "Gemini",
    "Can": "Cancer",
    "Leo": "Leo",
    "Vir": "Virgo",
    "Lib": "Libra",
    "Sco": "Scorpio",
    "Sag": "Sagittarius",
    "Cap": "Capricorn",
    "Aqu": "Aquarius",
    "Pis": "Pisces",
}


# ============================================================================
# XML Helper Functions
# ============================================================================


# XML text and attribute composition share the native context kernel, including
# illegal-control stripping. The public escape/quoteattr aliases stay available.














# ============================================================================
# Individual Model Converters
# ============================================================================


def kerykeion_point_to_context(point: KerykeionPointModel) -> str:
    """
    Transform a KerykeionPointModel into an XML ``<point />`` element.

    Provides a non-qualitative description of an astrological point including
    its position, sign, element, quality, house placement, and motion status.

    Args:
        point: A KerykeionPointModel representing a planet, axis, or house cusp.

    Returns:
        A self-closing XML string describing the point.

    Example:
        >>> point = subject.sun
        >>> kerykeion_point_to_context(point)
        '<point name="Sun" position="10.81" sign="Capricorn" abs_pos="280.81" quality="Cardinal" element="Earth" house="First House" motion="direct" speed="1.0195" declination="-23.00" />'
    """
    return _native.context_point(point=point)


def lunar_phase_to_context(lunar_phase: LunarPhaseModel) -> str:
    """
    Transform a LunarPhaseModel into an XML ``<lunar_phase />`` element.

    Args:
        lunar_phase: A LunarPhaseModel containing lunar phase information.

    Returns:
        A self-closing XML string describing the lunar phase.

    Example:
        >>> lunar_phase_to_context(subject.lunar_phase)
        '<lunar_phase name="Waning Gibbous" phase="20" degrees_between="254.32" emoji="\\U0001f316" />'
    """
    return _native.context_lunar(lunar_phase=lunar_phase)


def aspect_to_context(aspect: AspectModel, is_synastry: bool = False, is_transit: bool = False) -> str:
    """
    Transform an AspectModel into an XML ``<aspect />`` element.

    Args:
        aspect: An AspectModel representing an aspect between two points.
        is_synastry: True for synastry/dual charts (adds ownership attributes).
        is_transit: True for transit charts (uses "Transit" as second owner).

    Returns:
        A self-closing XML string describing the aspect.

    Examples:
        Natal chart::

            <aspect type="conjunction" p1="Mercury" p2="Saturn" orb="10.02" angle="0" movement="applying" />

        Synastry chart::

            <aspect type="opposition" p1_name="Sun" p1_owner="John" p2_name="Mercury" p2_owner="Jane" orb="6.42" angle="180" />

        Transit chart::

            <aspect type="opposition" p1_name="Sun" p1_owner="John" p2_name="Jupiter" p2_owner="Transit" orb="6.42" angle="180" />
    """
    return _native.context_aspect(
        aspect=aspect,
        is_synastry=is_synastry,
        is_transit=is_transit,
    )


def point_in_house_to_context(
    point_in_house: PointInHouseModel,
    is_transit: bool = False,
    transit_subject_name: Optional[str] = None,
) -> str:
    """
    Transform a PointInHouseModel into an XML ``<point_in_house />`` element.

    When ``is_transit`` is set, any owner (point_owner / projected_house_owner)
    equal to ``transit_subject_name`` is rewritten to ``"Transit"``, matching the
    section-header substitution so the same entity never appears under two names.

    Args:
        point_in_house: A PointInHouseModel representing a point's house placement.

    Returns:
        A self-closing XML string describing the point's house placement.

    Example::

        <point_in_house point_name="Sun" point_owner="John" degree="15.32"
            sign="Aries" owner_house="First_House" owner_house_number="1"
            projected_house="Seventh_House" projected_house_number="7"
            projected_house_owner="Jane" />

    House names are emitted as raw enum identifiers (``First_House``), not
    humanized, because this is a machine-readable context; the ``*_number``
    attributes are always present, and ``owner_house`` / ``owner_house_number``
    are omitted when the point has no owner house.
    """
    return _native.context_placement(
        point_in_house=point_in_house,
        is_transit=is_transit,
        transit_subject_name=transit_subject_name,
    )


def house_comparison_to_context(house_comparison: HouseComparisonModel, is_transit: bool = False) -> str:
    """
    Transform a HouseComparisonModel into an XML ``<house_overlay>`` element.

    Provides bidirectional house overlay analysis between two subjects.

    Args:
        house_comparison: A HouseComparisonModel with bidirectional house placements.
        is_transit: If True, handles transit chart logic.

    Returns:
        A multi-line XML string describing the house comparison.
    """
    return _native.context_houses(house_comparison=house_comparison, is_transit=is_transit)


def element_distribution_to_context(distribution: ElementDistributionModel) -> str:
    """
    Transform an ElementDistributionModel into an XML ``<element_distribution />`` element.

    Args:
        distribution: An ElementDistributionModel with element percentages.

    Returns:
        A self-closing XML string describing the element distribution.

    Example::

        <element_distribution fire="25%" earth="20%" air="30%" water="25%" />
    """
    return _native.context_elements(distribution=distribution)


def quality_distribution_to_context(distribution: QualityDistributionModel) -> str:
    """
    Transform a QualityDistributionModel into an XML ``<quality_distribution />`` element.

    Args:
        distribution: A QualityDistributionModel with quality percentages.

    Returns:
        A self-closing XML string describing the quality distribution.

    Example::

        <quality_distribution cardinal="33%" fixed="40%" mutable="27%" />
    """
    return _native.context_qualities(distribution=distribution)


def astrological_subject_to_context(
    subject: Union[AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel], is_transit_subject: bool = False
) -> str:
    """
    Transform an AstrologicalSubjectModel into a comprehensive XML ``<chart>`` element.

    Provides a complete description of an astrological chart including metadata,
    planetary positions, house cusps, and lunar phase.

    Args:
        subject: An AstrologicalSubjectModel, CompositeSubjectModel, or PlanetReturnModel.
        is_transit_subject: If True, uses ``<transit_data>`` instead of ``<birth_data>``.

    Returns:
        A multi-line XML string describing the complete chart.
    """
    return _native.context_subject(subject=subject, is_transit_subject=is_transit_subject)


def single_chart_data_to_context(chart_data: SingleChartDataModel) -> str:
    """
    Transform a SingleChartDataModel into an XML ``<chart_analysis>`` element.

    Args:
        chart_data: A SingleChartDataModel containing complete chart data.

    Returns:
        A multi-line XML string describing the chart data.
    """
    return _native.context_single(chart_data=chart_data)


def dual_chart_data_to_context(chart_data: DualChartDataModel) -> str:
    """
    Transform a DualChartDataModel into an XML ``<chart_analysis>`` element.

    Args:
        chart_data: A DualChartDataModel containing dual chart data.

    Returns:
        A multi-line XML string describing the dual chart data.
    """
    return _native.context_dual(chart_data=chart_data)


def transit_moment_to_context(transit: TransitMomentModel) -> str:
    """
    Transform a TransitMomentModel into an XML ``<transit_moment>`` element.

    Args:
        transit: A TransitMomentModel representing a transit snapshot.

    Returns:
        An XML string describing the transit moment.
    """
    return _native.context_transit(transit=transit)


def transits_time_range_to_context(transits: TransitsTimeRangeModel) -> str:
    """
    Transform a TransitsTimeRangeModel into an XML ``<transit_analysis>`` element.

    Args:
        transits: A TransitsTimeRangeModel containing multiple transit moments.

    Returns:
        A multi-line XML string describing the transit time range.
    """
    return _native.context_transits(transits=transits)


def moon_phase_overview_to_context(overview: MoonPhaseOverviewModel) -> str:
    """
    Transform a MoonPhaseOverviewModel into an XML ``<moon_phase_overview>`` element.

    Provides a comprehensive description of the current lunar phase, sun info,
    and location context. All optional/None fields are omitted.

    Args:
        overview: A MoonPhaseOverviewModel containing moon phase details.

    Returns:
        A multi-line XML string describing the moon phase overview.
    """
    return _native.context_moon(overview=overview)


# ============================================================================
# Predictive-Astrology Model Converters
# ============================================================================


def solar_arc_to_context(model: SolarArcSubjectModel) -> str:
    """Transform a :class:`SolarArcSubjectModel` into an XML
    ``<solar_arc_analysis>`` element.

    Includes the solar-arc value, all directed-point positions, and every
    directed-to-natal aspect.
    """
    return _native.context_solar_arc(model=model)


def midpoints_to_context(midpoints: list[MidpointModel]) -> str:
    """Transform a list of :class:`MidpointModel` into an XML
    ``<midpoints_analysis>`` element.

    Includes pair, longitude, sign/position, 90° modulus, and any
    third-point activations for each midpoint.
    """
    return _native.context_midpoints(midpoints=midpoints)


# ============================================================================
# Main Dispatcher
# ============================================================================


def to_context(
    model: Union[
        KerykeionPointModel,
        LunarPhaseModel,
        AstrologicalSubjectModel,
        CompositeSubjectModel,
        PlanetReturnModel,
        AspectModel,
        SingleChartDataModel,
        DualChartDataModel,
        ElementDistributionModel,
        QualityDistributionModel,
        TransitMomentModel,
        TransitsTimeRangeModel,
        PointInHouseModel,
        HouseComparisonModel,
        MoonPhaseOverviewModel,
        SolarArcSubjectModel,
        list[MidpointModel],
    ],
) -> str:
    """
    Main dispatcher function to convert any Kerykeion model to XML context.

    This function automatically detects the model type and routes to the
    appropriate transformer function.

    Args:
        model: Any supported Kerykeion Pydantic model, or a non-empty
            ``list[MidpointModel]``.

    Returns:
        A string containing the XML representation of the model.

    Raises:
        TypeError: If the model type is not supported, or if an empty list is
            passed (its element type is ambiguous — call
            :func:`midpoints_to_context` with ``[]`` for an empty midpoints set).

    Example:
        >>> from kerykeion import AstrologicalSubjectFactory, to_context
        >>> subject = AstrologicalSubjectFactory.from_birth_data(...)
        >>> context = to_context(subject)
        >>> print(context)
    """
    return _native.context_to_context(model=model)


__all__ = [
    "to_context",
    "kerykeion_point_to_context",
    "lunar_phase_to_context",
    "aspect_to_context",
    "point_in_house_to_context",
    "house_comparison_to_context",
    "element_distribution_to_context",
    "quality_distribution_to_context",
    "astrological_subject_to_context",
    "single_chart_data_to_context",
    "dual_chart_data_to_context",
    "transit_moment_to_context",
    "transits_time_range_to_context",
    "moon_phase_overview_to_context",
    "solar_arc_to_context",
    "midpoints_to_context",
]
