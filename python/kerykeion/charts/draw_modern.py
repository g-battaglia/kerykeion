"""
Modern Concentric Rings Chart Drawing Module
=============================================

This module provides all drawing functions for the modern chart style,
which renders an astrological wheel as 5 concentric rings:

    Ring 1 (outer): House cusps with zodiac sign glyphs and degree/minute data
    Ring 2: Graduated ruler scale (1°/5°/10° ticks)
    Ring 3: Planet data clusters with indicator/tether lines
    Ring 4 (inner): House numbers (1-12)
    Ring 5 (core): Aspect lines with small glyphs at midpoints

The entire chart is rendered in a viewBox of "0 0 100 100" centered at (50, 50).
All positioning uses rotational transforms: rotate(-angle 50 50).

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""
from kerykeion import _native
import logging
import math
from dataclasses import dataclass
from typing import Optional, Sequence
from kerykeion.charts.glyph_metrics import estimate_text_width
from kerykeion.charts.spreading import spread_around_wheel
from kerykeion.charts.utils import CHART_TEXT_FONT_FAMILY, MINIMUM_WEDGE_SPAN_DEGREES, house_spans, label_separation_degrees, separate_collapsed_wedges, STATION_LABELS, escape_svg_text, normalize_degree
from kerykeion.charts.glyph_ink_metrics import GLYPH_INK_HALF_HEIGHT, GLYPH_INK_HALF_WIDTH, SIGN_INK_HALF_HEIGHT, SIGN_INK_HALF_WIDTH, TEXT_INK_HALF_HEIGHT, TEXT_INK_HALF_WIDTH, TEXT_INK_REFERENCE_FONT_SIZE, TEXT_INK_CENTRE_Y
from kerykeion.charts.svg_metadata import point_state_attributes
from kerykeion.utilities.core import wrap_180
from kerykeion.schemas.models import KerykeionPointModel
from kerykeion.settings.chart_defaults import resolve_glyph_id
CENTER = 50.0
R_ASPECT = 19.5
R_HOUSE_INNER = 19.5
R_HOUSE_OUTER = 22.0
R_PLANET_INNER = 22.0
R_PLANET_OUTER = 44.652
R_RULER_INNER = 44.652
R_RULER_OUTER = 45.652
R_CUSP_INNER = 45.652
R_CUSP_OUTER = 50.0
R_ZODIAC_BG_INNER = 46.0
R_ZODIAC_BG_OUTER = 50.0
ZODIAC_BG_SCALE = R_ZODIAC_BG_INNER / R_CUSP_OUTER
ASPECT_CORE_SCALE = 0.37
ASPECT_LINE_WIDTH = 0.32
ASPECT_GLYPH_SCALE = 0.58
HOUSE_LINE_OUTER_Y = 5.348
HOUSE_LINE_INNER_Y = 28.0
ANGULAR_HOUSES = {1, 4, 7, 10}
ANGULAR_STROKE_WIDTH = 0.6
NORMAL_STROKE_WIDTH = 0.07
COLOR_CUSP_DIM = 'var(--kerykeion-modern-cusp-dim, #c4c4cb)'
COLOR_CUSP_DIM_OUTER = 'var(--kerykeion-modern-cusp-dim-outer, #babac6)'
CUSP_DIM_TOLERANCE = 0.1
CUSP_DIM_MARGIN = 0.45
PLANET_MIN_SEPARATION = 7.75
CUSP_FONT_SIZE = 1.9
CUSP_TEXT_OFFSET_DEGREES = 4.0
CUSP_GLYPH_SCALE = 0.085
CUSP_MIN_SCALE = 0.62
CUSP_LABEL_Y = (R_CUSP_OUTER - R_CUSP_INNER) / 2
CUSP_RING_MARGIN = 0.15
CUSP_LANE_GUTTER = 0.3
CUSP_STAGGER_SCALE = 0.8557566071122779
CUSP_LANE_OFFSET = 1.0456562589188878
PLANET_GLYPH_BOX = 24
PLANET_SCALE_BASE = 0.18144
DEGREES_FONT_SIZE = 2.24
SIGN_SCALE_BASE = 0.09484
MINUTES_FONT_SIZE = 2.072
RX_FONT_SIZE = 1.792
SYN_R_ASPECT = 12.5
SYN_R_HOUSE_INNER = 12.5
SYN_R_HOUSE_OUTER = 15.5
SYN_R_INNER_PLANET_INNER = 15.5
SYN_R_INNER_PLANET_OUTER = 29.5
SYN_R_OUTER_PLANET_INNER = 29.5
SYN_R_OUTER_PLANET_OUTER = R_RULER_INNER
SYN_HOUSE_LINE_OUTER_Y1 = HOUSE_LINE_OUTER_Y
SYN_HOUSE_LINE_OUTER_Y2 = 20.5
SYN_HOUSE_LINE_INNER_Y1 = 20.5
SYN_HOUSE_LINE_INNER_Y2 = 34.5
SYN_INDICATOR_OUTER_START_Y = HOUSE_LINE_OUTER_Y
SYN_INDICATOR_OUTER_TICK = 0.7
SYN_INDICATOR_OUTER_ARC_R = 43.952
SYN_INDICATOR_INNER_START_Y = 20.5
SYN_INDICATOR_INNER_TICK = 0.3
SYN_INDICATOR_INNER_ARC_R = 29.2
SYN_OUTER_PLANET_GLYPH_Y = 8.38
SYN_OUTER_DEGREES_Y = 11.82
SYN_OUTER_SIGN_Y = 14.76
SYN_OUTER_MINUTES_Y = 17.37
SYN_OUTER_RX_Y = 19.54
SYN_INNER_PLANET_GLYPH_Y = 22.68
SYN_INNER_DEGREES_Y = 26.12
SYN_INNER_SIGN_Y = 29.06
SYN_INNER_MINUTES_Y = 31.67
SYN_INNER_RX_Y = 33.84
DEFAULT_CLUSTER_CLEARANCE = 0.45
RETROGRADE_LABEL = 'RX'
HOUSE_NUMBER_FONT_SIZE = 1.5
SEPARATING_DASH_ARRAY_SCALED = '1.5 1'

def motion_marker(point: KerykeionPointModel, show_motion_state: bool=False) -> Optional[str]:
    """Label for *point*'s marker row, or ``None`` when the row stays empty.

    A named station wins over plain retrograde: it is the rarer and more
    specific event, and the reader who turned the option on turned it on to
    see exactly this. Both the renderer and the separation model call it, so
    the reserved width can never disagree with the drawn text.
    """
    return _native.chart_motion_marker(point=point, show_motion_state=show_motion_state)
MODERN_TEXT_FONT_FAMILY = CHART_TEXT_FONT_FAMILY
STRAIGHT_TETHER_THRESHOLD = 0.5
NATAL_INDICATOR_TICK = 1.075
NATAL_INDICATOR_ARC_DROP = 1.0
NATAL_PLANET_GLYPH_Y = 10.22
NATAL_DEGREES_Y = 14.21
NATAL_SIGN_Y = 17.89
NATAL_MINUTES_Y = 21.89
NATAL_RX_Y = 25.25
SYN_OUTER_MIN_SEPARATION = 5.75
SYN_INNER_MIN_SEPARATION = 9.0
SYN_PLANET_SCALE = 0.132
SYN_PLANET_SCALE_INNER = SYN_PLANET_SCALE
SYN_DEGREES_FONT_SIZE = 2.12
SYN_DEGREES_FONT_SIZE_INNER = SYN_DEGREES_FONT_SIZE
SYN_SIGN_SCALE = 0.05704
SYN_MINUTES_FONT_SIZE = 1.22
SYN_RX_FONT_SIZE = 1.02
COLOR_BACKGROUND = 'var(--kerykeion-chart-color-paper-1, #ffffff)'
COLOR_PLANET_RING = 'var(--kerykeion-modern-planet-ring, #e8e8ed)'
COLOR_OUTER_PLANET_RING = 'var(--kerykeion-modern-planet-ring-outer, #d8d9e4)'
COLOR_HOUSE_RING = 'var(--kerykeion-modern-house-ring, #d5d5dd)'
COLOR_STROKE = 'var(--kerykeion-modern-stroke, #b0b0bf)'
COLOR_CUSP = 'var(--kerykeion-modern-cusp, var(--kerykeion-modern-stroke, #81818d))'
COLOR_TEXT = 'var(--kerykeion-chart-color-paper-0, #333333)'
COLOR_RETROGRADE = 'var(--kerykeion-modern-retrograde, #c43a5e)'
COLOR_STATIONARY = 'var(--kerykeion-modern-stationary, #c07c1e)'
COLOR_INDICATOR = 'var(--kerykeion-modern-indicator, #8a8a9e)'
COLOR_WHITE = 'var(--kerykeion-chart-color-paper-1, #ffffff)'
COLOR_ZODIAC_BG_OPACITY = 'var(--kerykeion-modern-zodiac-bg-opacity, 0.5)'
GLYPH_SCALE_MAP = {'Sun': 1.1, 'Moon': 1.0, 'Mercury': 1.0, 'Venus': 1.0, 'Mars': 0.95, 'Jupiter': 0.95, 'Saturn': 0.95, 'Uranus': 0.95, 'Neptune': 0.95, 'Pluto': 1.0, 'Chiron': 0.95, 'Mean_Lilith': 1.0, 'True_Lilith': 1.0, 'Mean_North_Lunar_Node': 0.95, 'True_North_Lunar_Node': 0.95, 'Ascendant': 0.95, 'Medium_Coeli': 0.95}
ZODIAC_OUTER_SCALE_MAP = {'Ari': 0.9, 'Tau': 0.9, 'Gem': 0.9, 'Can': 0.9, 'Leo': 0.9, 'Vir': 0.9, 'Lib': 0.9, 'Sco': 0.9, 'Sag': 0.9, 'Cap': 0.9, 'Aqu': 0.9, 'Pis': 0.9}
ZODIAC_INNER_SCALE_MAP = {'Ari': 0.9, 'Tau': 0.9, 'Gem': 0.9, 'Can': 0.9, 'Leo': 0.9, 'Vir': 0.9, 'Lib': 0.9, 'Sco': 0.9, 'Sag': 0.9, 'Cap': 0.9, 'Aqu': 0.9, 'Pis': 0.9}
MODERN_PAGE_SCALE = 4.8
MIN_INDICATOR_TICK = 0.25

@dataclass(frozen=True)
class ClusterProfile:
    """One planet ring's cluster — sizes, row anchors, spacing — at one glyph size.

    The five sizes and the five rows are the same ten numbers the renderer has
    always read; the profile only gathers them so the wheel can be asked for at
    more than one size. The ``medium`` entries REFERENCE the module constants
    rather than restating them: the default path reads the very floats it read
    before profiles existed, which is what keeps every existing baseline
    byte-identical — and what lets ``test_measured_geometry_is_unchanged`` keep
    guarding the profiles without knowing they exist.

    ``indicator`` is the tether geometry (``start_y`` / ``tick_length`` /
    ``arc_radius``), or ``None`` for a ring whose call site passes nothing and
    leaves ``_draw_indicator_line`` on its own defaults — which is what the
    natal ring has always done, so its medium entry keeps the
    ``if indicator_config:`` branch falsy exactly as before.
    """
    planet_scale_base: float
    degrees_font_size: float
    sign_scale_base: float
    minutes_font_size: float
    rx_font_size: float
    glyph_y: float
    degrees_y: float
    sign_y: float
    minutes_y: float
    rx_y: float
    min_separation: float
    indicator: Optional[dict] = None

    def scale_config(self) -> dict:
        """The five element sizes, keyed as ``_draw_planet_ring`` reads them."""
        return _native.chart_cluster_scale(
            planet_scale_base=self.planet_scale_base,
            degrees_font_size=self.degrees_font_size,
            sign_scale_base=self.sign_scale_base,
            minutes_font_size=self.minutes_font_size,
            rx_font_size=self.rx_font_size,
        )

    def planet_y_config(self) -> dict:
        """The five row anchors, keyed as ``_draw_planet_ring`` reads them."""
        return _native.chart_cluster_rows(
            glyph_y=self.glyph_y,
            degrees_y=self.degrees_y,
            sign_y=self.sign_y,
            minutes_y=self.minutes_y,
            rx_y=self.rx_y,
        )

    def indicator_config(self) -> Optional[dict]:
        """A fresh copy of the tether geometry, or None for the natal default.

        A copy for the same reason the two methods above build fresh dicts:
        the profiles are module singletons, and handing the renderer the
        stored dict itself would let any caller's mutation poison every
        later render process-wide.
        """
        return _native.chart_cluster_indicator(
            indicator=self.indicator,
        )
GLYPH_SIZE_PROFILES: dict[str, dict[str, ClusterProfile]] = {'small': {'natal': ClusterProfile(planet_scale_base=0.163296, degrees_font_size=2.016, sign_scale_base=0.085356, minutes_font_size=1.8648, rx_font_size=1.6128, glyph_y=9.4328, degrees_y=13.0238, sign_y=16.3358, minutes_y=19.9358, rx_y=22.9598, min_separation=6.75, indicator={'start_y': HOUSE_LINE_OUTER_Y, 'tick_length': 0.6675, 'start_tick_length': 1.075, 'arc_radius': 43.752}), 'dual_outer': ClusterProfile(planet_scale_base=0.1188, degrees_font_size=1.908, sign_scale_base=0.051336, minutes_font_size=1.098, rx_font_size=0.918, glyph_y=7.7768, degrees_y=10.8728, sign_y=13.5188, minutes_y=15.8678, rx_y=17.8208, min_separation=5.0, indicator={'start_y': SYN_INDICATOR_OUTER_START_Y, 'tick_length': 0.33, 'start_tick_length': 0.5769, 'arc_radius': 44.022}), 'dual_inner': ClusterProfile(planet_scale_base=0.1188, degrees_font_size=1.908, sign_scale_base=0.051336, minutes_font_size=1.098, rx_font_size=0.918, glyph_y=22.3441, degrees_y=25.4401, sign_y=28.0861, minutes_y=30.4351, rx_y=32.3881, min_separation=8.0, indicator={'start_y': SYN_INDICATOR_INNER_START_Y, 'tick_length': MIN_INDICATOR_TICK, 'arc_radius': 29.23})}, 'medium': {'natal': ClusterProfile(planet_scale_base=PLANET_SCALE_BASE, degrees_font_size=DEGREES_FONT_SIZE, sign_scale_base=SIGN_SCALE_BASE, minutes_font_size=MINUTES_FONT_SIZE, rx_font_size=RX_FONT_SIZE, glyph_y=NATAL_PLANET_GLYPH_Y, degrees_y=NATAL_DEGREES_Y, sign_y=NATAL_SIGN_Y, minutes_y=NATAL_MINUTES_Y, rx_y=NATAL_RX_Y, min_separation=PLANET_MIN_SEPARATION, indicator=None), 'dual_outer': ClusterProfile(planet_scale_base=SYN_PLANET_SCALE, degrees_font_size=SYN_DEGREES_FONT_SIZE, sign_scale_base=SYN_SIGN_SCALE, minutes_font_size=SYN_MINUTES_FONT_SIZE, rx_font_size=SYN_RX_FONT_SIZE, glyph_y=SYN_OUTER_PLANET_GLYPH_Y, degrees_y=SYN_OUTER_DEGREES_Y, sign_y=SYN_OUTER_SIGN_Y, minutes_y=SYN_OUTER_MINUTES_Y, rx_y=SYN_OUTER_RX_Y, min_separation=SYN_OUTER_MIN_SEPARATION, indicator={'start_y': SYN_INDICATOR_OUTER_START_Y, 'tick_length': SYN_INDICATOR_OUTER_TICK, 'arc_radius': SYN_INDICATOR_OUTER_ARC_R}), 'dual_inner': ClusterProfile(planet_scale_base=SYN_PLANET_SCALE_INNER, degrees_font_size=SYN_DEGREES_FONT_SIZE_INNER, sign_scale_base=SYN_SIGN_SCALE, minutes_font_size=SYN_MINUTES_FONT_SIZE, rx_font_size=SYN_RX_FONT_SIZE, glyph_y=SYN_INNER_PLANET_GLYPH_Y, degrees_y=SYN_INNER_DEGREES_Y, sign_y=SYN_INNER_SIGN_Y, minutes_y=SYN_INNER_MINUTES_Y, rx_y=SYN_INNER_RX_Y, min_separation=SYN_INNER_MIN_SEPARATION, indicator={'start_y': SYN_INDICATOR_INNER_START_Y, 'tick_length': SYN_INDICATOR_INNER_TICK, 'arc_radius': SYN_INDICATOR_INNER_ARC_R})}, 'large': {'natal': ClusterProfile(planet_scale_base=1.0 / (ZODIAC_BG_SCALE * MODERN_PAGE_SCALE), degrees_font_size=2.79567, sign_scale_base=0.118367, minutes_font_size=MINUTES_FONT_SIZE, rx_font_size=RX_FONT_SIZE, glyph_y=10.0944, degrees_y=14.6234, sign_y=18.5275, minutes_y=22.3769, rx_y=25.3945, min_separation=9.5, indicator={'start_y': HOUSE_LINE_OUTER_Y, 'tick_length': 0.5173, 'start_tick_length': 1.075, 'arc_radius': 43.8918}), 'dual_outer': ClusterProfile(planet_scale_base=0.8 / (ZODIAC_BG_SCALE * MODERN_PAGE_SCALE), degrees_font_size=SYN_DEGREES_FONT_SIZE, sign_scale_base=SYN_SIGN_SCALE, minutes_font_size=SYN_MINUTES_FONT_SIZE, rx_font_size=SYN_RX_FONT_SIZE, glyph_y=8.6069, degrees_y=12.3693, sign_y=15.0567, minutes_y=17.3886, rx_y=19.3356, min_separation=7.5, indicator={'start_y': SYN_INDICATOR_OUTER_START_Y, 'tick_length': 0.2513, 'start_tick_length': 0.4612, 'arc_radius': 44.1007}), 'dual_inner': ClusterProfile(planet_scale_base=0.8 / (ZODIAC_BG_SCALE * MODERN_PAGE_SCALE), degrees_font_size=SYN_DEGREES_FONT_SIZE_INNER, sign_scale_base=SYN_SIGN_SCALE, minutes_font_size=SYN_MINUTES_FONT_SIZE, rx_font_size=SYN_RX_FONT_SIZE, glyph_y=23.1085, degrees_y=26.8161, sign_y=29.4358, minutes_y=31.6931, rx_y=33.5804, min_separation=11.5, indicator={'start_y': SYN_INDICATOR_INNER_START_Y, 'tick_length': MIN_INDICATOR_TICK, 'arc_radius': 29.2808})}}
FEASIBLE_TOTAL_DEGREES = 320.0
ASPECT_DEGREE_MAP = {'conjunction': 0, 'opposition': 180, 'square': 90, 'trine': 120, 'sextile': 60, 'semi-square': 45, 'sesquiquadrate': 135, 'inconjunct': 150, 'quincunx': 150, 'semi-sextile': 30, 'quintile': 72, 'biquintile': 144}

def draw_modern_horoscope(planets: list[KerykeionPointModel], houses: list[KerykeionPointModel], aspects_list: list[dict], seventh_house_degree_ut: float, planets_settings: list[dict], aspects_settings: list[dict], show_zodiac_background_ring: bool=True, show_motion_state: bool=False, show_aspect_movement: bool=False, gauquelin_sectors: bool=False, gauquelin_cusps: Optional[list[float]]=None, glyph_size: str='medium') -> str:
    """
    Generate the complete modern concentric-rings horoscope SVG content.

    This is the main entry point that orchestrates all ring drawing functions
    into a single SVG group element.

    Args:
        planets: List of active celestial point models.
        houses: List of 12 house cusp point models.
        aspects_list: List of aspect data dicts.
        seventh_house_degree_ut: Absolute degree of the 7th house cusp.
        planets_settings: Planet configuration dicts (name, color, id).
        aspects_settings: Aspect configuration dicts (name, color, degree).
        show_zodiac_background_ring: If True, draws the outer colored zodiac boundaries.
        gauquelin_cusps: 36 zodiacal longitudes for actual Gauquelin sector boundaries.
        glyph_size: Which cluster profile to draw — "small", "medium" or
            "large" (see GLYPH_SIZE_PROFILES). The drawer validates the value;
            an unknown key raises here.

    Returns:
        Complete SVG content string for the modern horoscope.
    """
    return _native.chart_modern_single(
        planets=planets,
        houses=houses,
        aspects_list=aspects_list,
        seventh_house_degree_ut=seventh_house_degree_ut,
        planets_settings=planets_settings,
        aspects_settings=aspects_settings,
        show_zodiac_background_ring=show_zodiac_background_ring,
        show_motion_state=show_motion_state,
        show_aspect_movement=show_aspect_movement,
        gauquelin_sectors=gauquelin_sectors,
        gauquelin_cusps=gauquelin_cusps,
        glyph_size=glyph_size,
    )

def draw_modern_dual_horoscope(planets_1: list[KerykeionPointModel], houses_1: list[KerykeionPointModel], planets_2: list[KerykeionPointModel], aspects_list: list[dict], seventh_house_degree_ut: float, planets_settings: list[dict], aspects_settings: list[dict], chart_type: str='Transit', show_zodiac_background_ring: bool=True, show_motion_state: bool=False, show_aspect_movement: bool=False, glyph_size: str='medium') -> str:
    """
    Generate a dual modern chart with two concentric planet rings.

    Uses a flat dual-ring layout for all dual chart types (Transit, Synastry,
    DualReturnChart):
      - Subject 1 (natal) → inner planet ring (r 15.5-29.5) + shared cusps/ruler/houses
      - Subject 2 (transit/synastry) → outer planet ring (r 29.5-43.5)
      - Aspects → center core (r 0-12.5)

    Args:
        planets_1: 1st subject (natal) planets.
        houses_1: 1st subject houses.
        planets_2: 2nd subject planets.
        aspects_list: Cross-chart aspect dicts.
        seventh_house_degree_ut: 7th house cusp from 1st subject.
        planets_settings: Planet config dicts.
        aspects_settings: Aspect config dicts.
        chart_type: "Transit", "Synastry", or "DualReturnChart".
        show_zodiac_background_ring: If True, draw outer zodiac wedges.
        glyph_size: Which cluster profile both rings draw — "small", "medium"
            or "large" (see GLYPH_SIZE_PROFILES). The drawer validates the
            value; an unknown key raises here.

    Returns:
        Complete SVG content string for the dual horoscope.
    """
    return _native.chart_modern_dual(
        planets_1=planets_1,
        houses_1=houses_1,
        planets_2=planets_2,
        aspects_list=aspects_list,
        seventh_house_degree_ut=seventh_house_degree_ut,
        planets_settings=planets_settings,
        aspects_settings=aspects_settings,
        chart_type=chart_type,
        show_zodiac_background_ring=show_zodiac_background_ring,
        show_motion_state=show_motion_state,
        show_aspect_movement=show_aspect_movement,
        glyph_size=glyph_size,
    )
