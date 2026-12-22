"""
Kerykeion - Draw Planets Module

This module handles the rendering of celestial points (planets, angles, etc.)
on astrological SVG charts. It supports various chart types including
Natal, Transit, Synastry, and Return charts.

Main responsibilities:
- Calculate positions and avoid overlapping of celestial points
- Generate SVG elements for planets with proper styling
- Draw degree indicators and connecting lines
- Support both internal and external view modes

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""
from kerykeion import _native
from kerykeion.charts.utils import DOUBLE_CHART_TYPES, STATION_LABELS, degree_difference, escape_svg_text, wheel_x, wheel_y, convert_decimal_to_degree_string
from kerykeion.charts.svg_metadata import point_state_attributes
from kerykeion.schemas import KerykeionException, ChartType, KerykeionPointModel
from kerykeion.schemas.literals import Houses
from kerykeion.settings.chart_defaults import resolve_glyph_id
import logging
from typing import Union, get_args, Optional, Sequence, Mapping, Any
PLANET_GROUPING_THRESHOLD = 3.4
INDICATOR_GROUPING_THRESHOLD = 2.5
NATAL_INDICATOR_OFFSET = 72
DUAL_CHART_PLANET_RADIUS_A = 110
DUAL_CHART_PLANET_RADIUS_B = 130
DUAL_CHART_TYPES = DOUBLE_CHART_TYPES
REQUIRED_SECONDARY_CHART_TYPES: tuple[ChartType, ...] = DOUBLE_CHART_TYPES

def draw_planets(radius: Union[int, float], available_kerykeion_celestial_points: list[KerykeionPointModel], available_planets_setting: Sequence[Mapping[str, Any]], third_circle_radius: Union[int, float], main_subject_first_house_degree_ut: Union[int, float], main_subject_seventh_house_degree_ut: Union[int, float], chart_type: ChartType, second_subject_available_kerykeion_celestial_points: Union[list[KerykeionPointModel], None]=None, second_subject_available_planets_setting: Union[Sequence[Mapping[str, Any]], None]=None, external_view: bool=False, first_circle_radius: Union[int, float, None]=None, second_circle_radius: Union[int, float, None]=None, show_degree_indicators: bool=True, show_motion_state: bool=False) -> str:
    """
    Draws celestial points on an astrological chart.

    This function orchestrates the rendering of planets and points on various
    chart types. It handles position calculations, overlap prevention, and
    SVG generation for the chart elements.

    Args:
        radius: The overall radius of the chart in pixels.
        available_kerykeion_celestial_points: Celestial points for the main subject.
        available_planets_setting: Display settings for celestial points.
        third_circle_radius: Radius of the inner boundary circle.
        main_subject_first_house_degree_ut: First house cusp degree (Ascendant).
        main_subject_seventh_house_degree_ut: Seventh house cusp degree (Descendant).
        chart_type: Type of chart (Natal, Transit, Synastry, Return, etc.).
        second_subject_available_kerykeion_celestial_points: Points for second subject
            (required for Transit, Synastry, Progression charts).
        external_view: If True, render planets on outer ring with connecting lines.
        first_circle_radius: Radius of the outer zodiac ring.
        second_circle_radius: Radius of the middle circle.
        show_degree_indicators: If True, show degree position indicators.

    Returns:
        SVG markup string containing all rendered celestial points.

    Raises:
        KerykeionException: If secondary points are required but not provided.
    """
    return _native.chart_draw_planets(
        radius=radius,
        available_kerykeion_celestial_points=available_kerykeion_celestial_points,
        available_planets_setting=available_planets_setting,
        third_circle_radius=third_circle_radius,
        main_subject_first_house_degree_ut=main_subject_first_house_degree_ut,
        main_subject_seventh_house_degree_ut=main_subject_seventh_house_degree_ut,
        chart_type=chart_type,
        second_subject_available_kerykeion_celestial_points=second_subject_available_kerykeion_celestial_points,
        second_subject_available_planets_setting=second_subject_available_planets_setting,
        external_view=external_view,
        first_circle_radius=first_circle_radius,
        second_circle_radius=second_circle_radius,
        show_degree_indicators=show_degree_indicators,
        show_motion_state=show_motion_state,
    )
