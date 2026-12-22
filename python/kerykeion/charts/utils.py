"""
Utility functions for astrological chart generation and SVG drawing.

This module provides:
- Mathematical utilities for angle and coordinate calculations
- SVG drawing functions for chart elements (circles, slices, grids, etc.)
- Element and modality distribution calculations
- Coordinate conversion and formatting utilities

The module is organized in the following sections:
1. Constants (zodiac mappings, weights, layout thresholds)
2. Internal helper functions (weight preparation, distribution calculation)
3. Mathematical utilities (angles, coordinates, time conversion)
4. SVG drawing functions (circles, slices, rings, grids, aspects)
5. Element/modality distribution calculations
"""
from kerykeion import _native
import datetime
import math
import re
from typing import Literal, Mapping, Optional, Sequence, Union
from kerykeion.utilities.core import house_spans, normalize_degree
from kerykeion.charts.glyph_metrics import estimate_text_width
from kerykeion.charts.spreading import spread_around_wheel
from kerykeion.schemas import ChartType, KerykeionException
from kerykeion.schemas.literals import AstrologicalPoint
from kerykeion.schemas.models import AspectModel, AstrologicalSubjectModel, CompositeSubjectModel, HouseComparisonModel, KerykeionPointModel, PlanetReturnModel
from kerykeion.schemas.settings_models import KerykeionLanguageCelestialPointModel, KerykeionSettingsCelestialPointModel
from kerykeion.settings.chart_defaults import resolve_glyph_id
ElementQualityDistributionMethod = Literal['pure_count', 'weighted']
# Supported strategies for calculating element and modality distributions.
SEPARATING_DASH_ARRAY = '5 3.2'
CHART_TEXT_FONT_FAMILY = 'Arial, Helvetica, Liberation Sans, sans-serif'
OUT_OF_BOUNDS_BADGE = 'OOB'
OUT_OF_BOUNDS_BADGE_X = 84

def out_of_bounds_badge_svg(point: object, text_color: str) -> str:
    """The OOB badge for *point*, or nothing when it is inside the bounds."""
    return _native.chart_utils_out_of_bounds_badge_svg(point=point, text_color=text_color)
STATION_LABELS: dict[str, str] = {'stationary_retrograde': 'SR', 'stationary_direct': 'SD'}

def escape_svg_text(value: object) -> str:
    """Escape a plain-text value for safe embedding in SVG markup.

    Converts ``&``, ``<``, ``>`` and single/double quotes to their XML
    entities so user-supplied strings (subject names, cities, custom titles)
    cannot break the SVG structure or inject markup, and strips XML-1.0-illegal
    control characters that escaping cannot neutralize (which would otherwise
    make the SVG rejected by any conforming XML parser).

    A literal ``var(...)`` token in the text is defused (its ``(`` is entity-
    encoded) so the optional CSS-variable inliner — which runs a ``var(...)``
    regex over the whole document on the ``remove_css_variables=True`` path —
    cannot rewrite a person's name/city/title into a theme color value. The
    displayed text is unchanged (``&#40;`` renders as ``(``).

    Args:
        value: The value to escape; non-strings are converted with ``str()``.

    Returns:
        The escaped string, safe for use as XML text content or attribute value.
    """
    return _native.chart_escape_text(value=value)
DEFAULT_WEIGHTED_POINT_WEIGHTS: dict[str, float] = {'sun': 2.0, 'moon': 2.0, 'ascendant': 2.0, 'medium_coeli': 1.5, 'descendant': 1.5, 'imum_coeli': 1.5, 'vertex': 0.8, 'anti_vertex': 0.8, 'mercury': 1.5, 'venus': 1.5, 'mars': 1.5, 'jupiter': 1.0, 'saturn': 1.0, 'uranus': 0.5, 'neptune': 0.5, 'pluto': 0.5, 'mean_north_lunar_node': 0.5, 'true_north_lunar_node': 0.5, 'mean_south_lunar_node': 0.5, 'true_south_lunar_node': 0.5, 'chiron': 0.6, 'mean_lilith': 0.5, 'true_lilith': 0.5, 'ceres': 0.5, 'pallas': 0.4, 'juno': 0.4, 'vesta': 0.4, 'pholus': 0.3, 'eris': 0.3, 'sedna': 0.3, 'haumea': 0.3, 'makemake': 0.3, 'ixion': 0.3, 'orcus': 0.3, 'quaoar': 0.3, 'pars_fortunae': 0.8, 'pars_spiritus': 0.7, 'pars_amoris': 0.6, 'pars_fidei': 0.6, 'regulus': 0.2, 'spica': 0.2, 'aldebaran': 0.2, 'antares': 0.2, 'sirius': 0.2, 'fomalhaut': 0.2, 'algol': 0.2, 'betelgeuse': 0.2, 'canopus': 0.2, 'procyon': 0.2, 'arcturus': 0.2, 'pollux': 0.2, 'deneb': 0.2, 'altair': 0.2, 'rigel': 0.2, 'achernar': 0.2, 'capella': 0.2, 'vega': 0.2, 'alcyone': 0.2, 'alphecca': 0.2, 'algorab': 0.2, 'deneb_algedi': 0.2, 'alkaid': 0.2, 'interpolated_lilith': 0.5, 'mean_priapus': 0.5, 'true_priapus': 0.5, 'interpolated_perigee': 0.5, 'white_moon': 0.5, 'cupido': 0.3, 'hades': 0.3, 'zeus': 0.3, 'kronos': 0.3, 'apollon': 0.3, 'admetos': 0.3, 'vulkanus': 0.3, 'poseidon': 0.3, 'earth': 0.3}
DOUBLE_CHART_TYPES: tuple[ChartType, ...] = ('Synastry', 'Transit', 'DualReturnChart', 'Progression')

def label_separation_degrees(label_width_px: float, radius_px: float, gutter_px: float=3.0) -> float:
    """Degrees two labels of this width need at this radius so their ink clears.

    An arc of one degree is ``2·pi·r/360`` long, so a label needs its own width
    plus a gap, divided by that. Radius matters as much as the font does: the
    same "11" that sits comfortably on the natal ring at r=192 has two thirds of
    the room on a biwheel's inner ring at r=156.
    """
    return _native.chart_label_separation(
        label_width_px=label_width_px,
        radius_px=radius_px,
        gutter_px=gutter_px,
    )

def planet_grid_column_width(names: 'Sequence[str]'=(), show_out_of_bounds: bool=False, font_size: float=10.0) -> int:
    """Column stride wide enough that a name never lands on the row before it.

    A row draws rightward from its origin — glyph, degrees, sign, retrograde
    mark, and the out-of-bounds badge when asked for — while its *name* is
    right-aligned at that origin and therefore extends leftward, into whatever
    the previous column left behind. The fixed 125px stride works only while
    every name is short: it leaves 25px of room, and "N. Node (M)" wants 56, so
    two node labels printed on top of each other in the charts that carry both.

    Measured from the names actually being drawn rather than from the widest
    name imaginable, so an ordinary chart keeps the layout it always had.
    """
    return _native.chart_utils_planet_grid_column_width(
        names=names,
        show_out_of_bounds=show_out_of_bounds,
        font_size=font_size,
    )

def abbreviate_point_name(name: str, max_width: float=56.0, font_size: float=10.0) -> str:
    """Shorten *name* with a full stop until it inks no wider than *max_width*.

    A trailing marker survives the cut, and the head is what gets shortened:
    "Nordknoten (T)" becomes "Nordkn. (T)", never "Nordknoten." — dropping the
    marker would merge the true lunar node with the mean one, which is the one
    distinction the parenthesis exists to make.

    Cutting by inked width rather than by a character count is what makes this
    work in every language the charts ship: ten Latin characters and ten CJK
    ones are not the same amount of room, and the grid cares about the room.
    """
    return _native.chart_abbreviate_name(name=name, max_width=max_width, font_size=font_size)

def gauquelin_column_width(with_out_of_bounds: bool=False) -> int:
    """Width of one Gauquelin column, wider when it has to carry OOB badges.

    Shared with the drawer's width estimator: the grid and the canvas that has
    to hold it must be sized from the same number, or the table is drawn wider
    than the space reserved for it and the last column is clipped.
    """
    return _native.chart_gauquelin_width(with_out_of_bounds=with_out_of_bounds)

def get_decoded_kerykeion_celestial_point_name(input_planet_name: str, celestial_point_language: KerykeionLanguageCelestialPointModel) -> str:
    """
    Decode the given celestial point name based on the provided language model.

    Args:
        input_planet_name: The internal name of the celestial point to decode.
        celestial_point_language: The language model containing translated point names.

    Returns:
        The localized celestial point name, or the prettified slug for dynamic
        names (fixed stars, pair midpoints) that have no translation entries.
    """
    return _native.chart_utils_get_decoded_kerykeion_celestial_point_name(
        input_planet_name=input_planet_name,
        celestial_point_language=celestial_point_language,
    )

def hms_to_decimal_hours(hours: int, minutes: int, seconds: int) -> float:
    """Combine an hours/minutes/seconds triple into a single decimal-hour value.

    Args:
        hours: Whole hours.
        minutes: Minutes component (0-59).
        seconds: Seconds component (0-59).

    Returns:
        The time expressed as decimal hours (e.g. ``12:30:00`` -> ``12.5``).
    """
    return _native.chart_hms(hours=hours, minutes=minutes, seconds=seconds)

def degree_difference(a: Union[int, float], b: Union[int, float]) -> float:
    """Return the smallest absolute separation between two angles, in degrees.

    The result is symmetric and always lies in ``[0, 180]``; angles on opposite
    sides of the 0°/360° wrap-around (e.g. 350° and 10°) are handled correctly.

    Args:
        a: First angle in degrees.
        b: Second angle in degrees.

    Returns:
        The shortest angular distance between ``a`` and ``b`` (0 to 180).
    """
    return _native.chart_degree_difference(a=a, b=b)

def degree_sum(a: Union[int, float], b: Union[int, float]) -> float:
    """Calculate the sum of two angles in degrees, normalized to [0, 360).

    Args:
        a (int | float): first angle in degrees
        b (int | float): second angle in degrees

    Returns:
        float: normalized sum of a and b in the range [0, 360)
    """
    return _native.chart_degree_sum(a=a, b=b)

def timedelta_to_decimal_hours(datetime_offset: Union[datetime.timedelta, None]) -> float:
    """Express a UTC offset, given as a ``timedelta``, in decimal hours.

    Args:
        datetime_offset: The offset to convert (e.g. ``timedelta(hours=2)``).

    Returns:
        The offset in decimal hours (e.g. ``+02:00`` -> ``2.0``).

    Raises:
        KerykeionException: If ``datetime_offset`` is ``None``.
    """
    return _native.chart_offset(offset=datetime_offset)

def wheel_x(sign_index: Union[int, float], radius: Union[int, float], offset: Union[int, float]) -> float:
    """
    Project a wheel position onto its horizontal (x) screen coordinate.

    Each ``sign_index`` step advances the position by one 30° sector; ``offset``
    rotates the whole wheel. The origin is shifted by ``radius`` so the returned
    value is always non-negative (the wheel's left edge sits at x=0).

    Args:
        sign_index: Sector index (0-11), where each unit equals 30°.
        radius: Circle radius in pixels.
        offset: Angular offset in degrees.

    Returns:
        X-coordinate on the circle.
    """
    return _native.chart_wheel_x(sign_index=sign_index, radius=radius, offset=offset)

def wheel_y(sign_index: Union[int, float], radius: Union[int, float], offset: Union[int, float]) -> float:
    """
    Project a wheel position onto its vertical (y) screen coordinate.

    Mirrors :func:`wheel_x` for the vertical axis. The sine term is negated so
    the result follows the SVG convention (y grows downward), and the origin is
    shifted by ``radius`` so the value is non-negative (top edge at y=0).

    Args:
        sign_index: Sector index (0-11), where each unit equals 30°.
        radius: Circle radius in pixels.
        offset: Angular offset in degrees.

    Returns:
        Y-coordinate on the circle.
    """
    return _native.chart_wheel_y(sign_index=sign_index, radius=radius, offset=offset)

def draw_zodiac_slice(c1: Union[int, float], chart_type: ChartType, seventh_house_degree_ut: Union[int, float], num: int, r: Union[int, float], style: str, type: str) -> str:
    """
    Draw a zodiac sign slice with its symbol on the chart wheel.

    Creates an SVG path element for one of the 12 zodiac slices (30° each)
    and positions the corresponding zodiac symbol.

    Args:
        c1: Inner offset for single-wheel charts (ignored for double-wheel).
        chart_type: Type of chart being rendered.
        seventh_house_degree_ut: Degree of the 7th house cusp for alignment.
        num: Sign index (0-11, where 0=Aries).
        r: Chart radius in pixels.
        style: CSS inline style for the slice path.
        type: Sign symbol ID (e.g., "Ari", "Tau", etc.).

    Returns:
        SVG string containing the slice path and symbol elements.
    """
    return _native.chart_utils_draw_zodiac_slice(
        c1=c1,
        chart_type=chart_type,
        seventh_house_degree_ut=seventh_house_degree_ut,
        num=num,
        r=r,
        style=style,
        type=type,
    )
MINIMUM_WEDGE_SPAN_DEGREES = 1.0

def separate_collapsed_wedges(boundaries: Sequence[float], spans: Sequence[float], reversed_wedges: Sequence[bool], minimum: float) -> tuple[list[float], list[float]]:
    """Give every wedge at least *minimum* degrees, out of what the widest can spare.

    Two cusps inside the same whole degree collapse onto one offset when the ring
    is quantised, and an arc whose endpoints coincide is dropped by the SVG spec:
    a zero-area path that still declares ``pointer-events: all`` is a house that
    can never be clicked.

    The widths are adjusted and the boundaries rebuilt from them, walking the
    twelve in house order. That is what keeps the boundaries **shared** — wedge i
    ends exactly where wedge i+1 begins, so there is no overlap for the hit test
    to resolve and no gap to fall through — and it is why the twelve angles are
    not simply handed to ``spread_around_wheel``. That function sorts what it is
    given and breaks ties by list index, which is not the order round the wheel:
    where house 12 and house 1 shared a degree it returned them swapped, and the
    twelfth wedge was then drawn backwards across 359 degrees of the annulus,
    invisible, taking every click on the chart.

    A wedge that had to grow takes its room from the wedges with room to give, in
    proportion to what each has above the minimum, so the twelve still cover
    exactly 360 degrees. A boundary can end up a fair way off the cusp line it was
    quantised from — five degrees at the worst of 16,422 charts swept, Campanus at
    72S, because five cusps on one degree have to be spread five degrees wide
    before any of them is clickable. That is the price of the house existing on
    the wheel at all, and it is paid only where the alternative is a house with no
    target.

    Args:
        boundaries: The twelve offsets, in house order.
        spans: Their widths, from :func:`house_spans`.
        reversed_wedges: Their directions, from :func:`house_spans`.
        minimum: The narrowest wedge worth drawing, in degrees.

    Returns:
        The rebuilt boundaries and widths — equal to the arguments, value for
        value, when nothing was below the minimum, when the cusps are too tangled
        to have a direction in common, or when the wide wedges cannot spare what
        the thin ones need. Copies either way: a caller that mutated what
        it got back would otherwise reach into the list it passed in.
    """
    return _native.chart_utils_separate_collapsed_wedges(
        boundaries=boundaries,
        spans=spans,
        reversed_wedges=reversed_wedges,
        minimum=minimum,
    )

def draw_house_sectors(r: Union[int, float], houses_list: list[KerykeionPointModel], c1: Union[int, float], c3: Union[int, float], chart_type: ChartType, external_view: bool=False, horoscope_id: Union[str, None]=None, seventh_house_abs_override: Union[float, None]=None, outer_r_offset: Union[int, float, None]=None, inner_r_offset: Union[int, float, None]=None, quantize_offsets_to_whole_degrees: bool=True) -> str:
    """
    Draw transparent house sector wedges for interactive highlighting.

    Each sector is an annular wedge between the inner circle (c3) and the
    outer circle (c1), spanning from one house cusp to the next. The sectors
    are fully transparent by default and only become visible when the
    frontend applies a CSS class (.chart-focused).

    Args:
        r: Chart radius in pixels.
        houses_list: List of 12 house cusp models.
        c1: Outer boundary offset (first_circle_radius).
        c3: Inner boundary offset (third_circle_radius).
        chart_type: Type of chart being rendered.
        external_view: If True, adjusts radii for external view mode.
        horoscope_id: Subject identifier ("0" for first, "1" for second) or None.
        seventh_house_abs_override: Override for the 7th house position used to orient
            the wheel. When None, uses houses_list[6].abs_pos.
        quantize_offsets_to_whole_degrees: Truncate each offset to the whole degree,
            as ``draw_houses_cusps_and_text_number`` does for the inner ring. The wedge
            only has to agree with the line it bounds, and a dual chart draws its two
            rings with two different conventions: the first subject's cusps are
            truncated, the second subject's are not (see the ``t_offset`` branch
            there). Pass False for the outer ring, or the wedges drift off the
            lines they are supposed to follow.
        outer_r_offset: Override for the outer radius offset (distance from r).
        inner_r_offset: Override for the inner radius offset (distance from r).

    Returns:
        SVG string containing 12 house sector path elements.
    """
    return _native.chart_utils_draw_house_sectors(
        r=r,
        houses_list=houses_list,
        c1=c1,
        c3=c3,
        chart_type=chart_type,
        external_view=external_view,
        horoscope_id=horoscope_id,
        seventh_house_abs_override=seventh_house_abs_override,
        outer_r_offset=outer_r_offset,
        inner_r_offset=inner_r_offset,
        quantize_offsets_to_whole_degrees=quantize_offsets_to_whole_degrees,
    )

def convert_latitude_coordinate_to_string(coord: Union[int, float], north_label: str, south_label: str) -> str:
    """
    Convert latitude to a formatted string with cardinal direction.

    Args:
        coord: Latitude in decimal degrees (negative for south).
        north_label: Label for north (e.g., "N").
        south_label: Label for south (e.g., "S").

    Returns:
        Formatted string (e.g., "52°7'25" N").
    """
    return _native.chart_coordinate(
        coord=coord,
        positive_label=north_label,
        negative_label=south_label,
    )

def convert_longitude_coordinate_to_string(coord: Union[int, float], east_label: str, west_label: str) -> str:
    """
    Convert longitude to a formatted string with cardinal direction.

    Args:
        coord: Longitude in decimal degrees (negative for west).
        east_label: Label for east (e.g., "E").
        west_label: Label for west (e.g., "W").

    Returns:
        Formatted string (e.g., "2°59'30" W").
    """
    return _native.chart_coordinate(
        coord=coord,
        positive_label=east_label,
        negative_label=west_label,
    )

def draw_aspect_line(r: Union[int, float], ar: Union[int, float], aspect: Union[AspectModel, dict], color: str, seventh_house_degree_ut: Union[int, float], show_aspect_icon: bool=True, rendered_icon_positions: Optional[list[tuple[float, float, int]]]=None, icon_collision_threshold: float=16.0, show_aspect_movement: bool=False) -> str:
    """Draws svg aspects: ring, aspect ring, degreeA degreeB

    Args:
        - r (Union[int, float]): The value of r.
        - ar (Union[int, float]): The value of ar.
        - aspect_dict (dict): The aspect dictionary.
        - color (str): The color of the aspect.
        - seventh_house_degree_ut (Union[int, float]): The degree of the seventh house.
        - show_aspect_icon (bool): Whether to show the aspect icon at the center of the line.
        - rendered_icon_positions (list | None): List to track rendered icon positions (x, y, aspect_degrees)
            for collision detection. Only icons of the same aspect type will be checked for collision.
        - icon_collision_threshold (float): Minimum distance in pixels between icons to avoid overlap.

    Returns:
        str: The SVG line element as a string.
    """
    return _native.chart_utils_draw_aspect_line(
        r=r,
        ar=ar,
        aspect=aspect,
        color=color,
        seventh_house_degree_ut=seventh_house_degree_ut,
        show_aspect_icon=show_aspect_icon,
        rendered_icon_positions=rendered_icon_positions,
        icon_collision_threshold=icon_collision_threshold,
        show_aspect_movement=show_aspect_movement,
    )

def convert_decimal_to_degree_string(dec: float, format_type: Literal['1', '2', '3']='3') -> str:
    """
    Converts a decimal float to a degrees string in the specified format.

    Args:
        dec (float): The decimal float to convert.
        format_type (str): The format type:
            - "1": a°
            - "2": a°b'
            - "3": a°b'c" (default)

    Returns:
        str: The degrees string in the specified format.
    """
    return _native.chart_degree_text(dec=dec, format_type=format_type)

def draw_transit_ring_degree_steps(r: Union[int, float], seventh_house_degree_ut: Union[int, float]) -> str:
    """
    Draw degree tick marks around the transit ring.

    Creates 72 tick marks at 5° intervals for visual reference.

    Args:
        r: Chart radius in pixels.
        seventh_house_degree_ut: 7th house position for alignment.

    Returns:
        SVG group element containing the tick marks.
    """
    return _native.chart_utils_draw_transit_ring_degree_steps(
        r=r,
        seventh_house_degree_ut=seventh_house_degree_ut,
    )

def draw_degree_ring(r: Union[int, float], c1: Union[int, float], seventh_house_degree_ut: Union[int, float], stroke_color: str) -> str:
    """
    Draw degree tick marks around the main chart ring.

    Creates 72 tick marks at 5° intervals for visual reference.

    Args:
        r: Chart radius in pixels.
        c1: Inner offset in pixels.
        seventh_house_degree_ut: 7th house position for alignment.
        stroke_color: Color for the tick marks.

    Returns:
        str: The SVG path of the degree ring.
    """
    return _native.chart_utils_draw_degree_ring(
        r=r,
        c1=c1,
        seventh_house_degree_ut=seventh_house_degree_ut,
        stroke_color=stroke_color,
    )

def draw_transit_ring(r: Union[int, float], paper_1_color: str, zodiac_transit_ring_3_color: str) -> str:
    """
    Draw the transit ring for double-wheel charts.

    Args:
        r: Chart radius in pixels.
        paper_1_color: Color for the inner ring fill.
        zodiac_transit_ring_3_color: Color for the outer ring stroke.

    Returns:
        SVG circle elements for the transit ring.
    """
    return _native.chart_utils_draw_transit_ring(
        r=r,
        paper_1_color=paper_1_color,
        zodiac_transit_ring_3_color=zodiac_transit_ring_3_color,
    )

def draw_first_circle(r: Union[int, float], stroke_color: str, chart_type: ChartType, c1: Union[int, float, None]=None) -> str:
    """
    Draw the first (outer) structural circle of the chart.

    Args:
        r: Chart radius in pixels.
        stroke_color: Stroke color for the circle.
        chart_type: Type of chart being rendered.
        c1: Inner offset (required for single-wheel charts).

    Returns:
        SVG circle element.

    Raises:
        KerykeionException: If c1 is None for single-wheel charts.
    """
    return _native.chart_utils_draw_first_circle(
        r=r,
        stroke_color=stroke_color,
        chart_type=chart_type,
        c1=c1,
    )

def draw_background_circle(r: Union[int, float], stroke_color: str, fill_color: str) -> str:
    """
    Draws the background circle.

    Args:
        - r (Union[int, float]): The value of r.
        - stroke_color (str): The color of the stroke.
        - fill_color (str): The color of the fill.

    Returns:
        str: The SVG path of the background circle.
    """
    return _native.chart_utils_draw_background_circle(
        r=r,
        stroke_color=stroke_color,
        fill_color=fill_color,
    )

def draw_second_circle(r: Union[int, float], stroke_color: str, fill_color: str, chart_type: ChartType, c2: Union[int, float, None]=None) -> str:
    """
    Draws the second circle.

    Args:
        - r (Union[int, float]): The value of r.
        - stroke_color (str): The color of the stroke.
        - fill_color (str): The color of the fill.
        - chart_type (ChartType): The type of chart.
        - c2 (Union[int, float]): The value of c2.

    Returns:
        str: The SVG path of the second circle.
    """
    return _native.chart_utils_draw_second_circle(
        r=r,
        stroke_color=stroke_color,
        fill_color=fill_color,
        chart_type=chart_type,
        c2=c2,
    )

def draw_third_circle(radius: Union[int, float], stroke_color: str, fill_color: str, chart_type: ChartType, c3: Union[int, float]) -> str:
    """
    Draws the third circle in an SVG chart.

    Parameters:
    - radius (Union[int, float]): The radius of the circle.
    - stroke_color (str): The stroke color of the circle.
    - fill_color (str): The fill color of the circle.
    - chart_type (ChartType): The type of the chart.
    - c3 (Union[int, float, None], optional): The radius adjustment for non-Synastry and non-Transit charts.

    Returns:
    - str: The SVG element as a string.
    """
    return _native.chart_utils_draw_third_circle(
        r=radius,
        stroke_color=stroke_color,
        fill_color=fill_color,
        chart_type=chart_type,
        c3=c3,
    )

def draw_aspect_grid(stroke_color: str, available_planets: list, aspects: list, x_start: int=510, y_start: int=468, aspects_settings: Union[list, None]=None) -> str:
    """
    Draw the triangular aspect grid showing relationships between planets.

    This function generates a diagonal grid where each cell represents the
    aspect relationship between two planets. The grid is triangular because
    aspects are symmetric (A-B is the same as B-A).

    Args:
        stroke_color: CSS color for the grid lines.
        available_planets: List of planet dictionaries. Only planets with
            "is_active" set to True will be included in the grid.
        aspects: List of aspect dictionaries containing p1, p2, and aspect_degrees.
        x_start: X-coordinate for the bottom-left corner of the grid.
        y_start: Y-coordinate for the bottom-left corner of the grid.
        aspects_settings: Optional aspect settings list; when provided, aspects
            whose name has no settings entry (e.g. declination parallels, which
            have no orb glyph and would render as a conjunction) are skipped.

    Returns:
        SVG string containing the aspect grid rectangles and symbols.
    """
    return _native.chart_utils_draw_aspect_grid(
        stroke_color=stroke_color,
        available_planets=available_planets,
        aspects=aspects,
        x_start=x_start,
        y_start=y_start,
        aspects_settings=aspects_settings,
    )

def draw_houses_cusps_and_text_number(r: Union[int, float], first_subject_houses_list: list[KerykeionPointModel], standard_house_cusp_color: str, first_house_color: str, tenth_house_color: str, seventh_house_color: str, fourth_house_color: str, c1: Union[int, float], c3: Union[int, float], chart_type: ChartType, second_subject_houses_list: Union[list[KerykeionPointModel], None]=None, transit_house_cusp_color: Union[str, None]=None, external_view: bool=False) -> str:
    """
    Draw the house cusp lines and house numbers for a chart.

    This function renders the 12 house cusp lines radiating from the center
    of the chart, with special colors for angular houses (1st, 4th, 7th, 10th).
    For dual-wheel charts, it also draws the secondary subject's house cusps.

    Args:
        r: Radius of the chart in pixels.
        first_subject_houses_list: List of house models for the primary subject.
        standard_house_cusp_color: Default CSS color for house cusp lines.
        first_house_color: CSS color for the Ascendant (1st house) cusp.
        tenth_house_color: CSS color for the Midheaven (10th house) cusp.
        seventh_house_color: CSS color for the Descendant (7th house) cusp.
        fourth_house_color: CSS color for the IC (4th house) cusp.
        c1: Inner radius offset for cusp lines.
        c3: Outer radius offset for cusp lines.
        chart_type: Type of chart being rendered.
        second_subject_houses_list: House models for secondary subject (Transit/Synastry).
        transit_house_cusp_color: CSS color for transit house cusps.
        external_view: If True, renders for external/traditional view mode.

    Returns:
        SVG string containing house cusp lines and numbered labels.

    Raises:
        KerykeionException: If chart_type requires second_subject_houses_list
            or transit_house_cusp_color but they are None.
    """
    return _native.chart_utils_draw_houses_cusps_and_text_number(
        r=r,
        first_subject_houses_list=first_subject_houses_list,
        standard_house_cusp_color=standard_house_cusp_color,
        first_house_color=first_house_color,
        tenth_house_color=tenth_house_color,
        seventh_house_color=seventh_house_color,
        fourth_house_color=fourth_house_color,
        c1=c1,
        c3=c3,
        chart_type=chart_type,
        second_subject_houses_list=second_subject_houses_list,
        transit_house_cusp_color=transit_house_cusp_color,
        external_view=external_view,
    )

def draw_transit_aspect_list(grid_title: str, aspects_list: Union[list[AspectModel], list[dict]], celestial_point_language: Union[KerykeionLanguageCelestialPointModel, Mapping[str, Mapping[str, str]], Sequence[Mapping[str, str]]], aspects_settings: Sequence[Mapping[str, str]], *, aspects_per_column: int=14, column_width: int=100, line_height: int=14, max_columns: int=6, chart_height: Optional[Union[int, float]]=None, x_offset: int=565, y_offset: int=273) -> str:
    """
    Generate SVG output for the aspect list panel in transit/synastry charts.

    This function creates a multi-column list showing all active aspects
    between planets, with their orbs and aspect symbols. The layout
    dynamically adjusts columns based on the number of aspects.

    Args:
        grid_title: Title displayed above the aspect list.
        aspects_list: List of AspectModel instances or aspect dictionaries.
        celestial_point_language: Language model for translating planet names.
        aspects_settings: Dictionary mapping aspect names to their settings.
        aspects_per_column: Maximum aspects per column before wrapping.
        column_width: Width of each column in pixels.
        line_height: Vertical spacing between aspect rows in pixels.
        max_columns: Maximum columns before using vertical space optimization.
        chart_height: Total chart height for calculating extended column capacity.
        x_offset: Horizontal origin of the aspect list group (default 565).
        y_offset: Vertical origin of the aspect list group (default 273).

    Returns:
        SVG string containing the formatted aspect list with title.
    """
    return _native.chart_utils_draw_transit_aspect_list(
        grid_title=grid_title,
        aspects_list=aspects_list,
        celestial_point_language=celestial_point_language,
        aspects_settings=aspects_settings,
        aspects_per_column=aspects_per_column,
        column_width=column_width,
        line_height=line_height,
        max_columns=max_columns,
        chart_height=chart_height,
        x_offset=x_offset,
        y_offset=y_offset,
    )

def calculate_moon_phase_chart_params(degrees_between_sun_and_moon: float) -> dict:
    """
    Calculate normalized parameters used by the moon phase icon.

    This function computes the geometric parameters needed to render an accurate
    lunar phase visualization based on the angular separation between the Sun
    and Moon.

    Args:
        degrees_between_sun_and_moon: The elongation (angular separation) between
            the Sun and Moon in degrees. Values are normalized to 0-360 range.

    Returns:
        Dictionary containing:
            - phase_angle: Normalized angle (0-360 degrees)
            - illuminated_fraction: Fraction of moon illuminated (0.0 to 1.0)
            - shadow_ellipse_rx: Horizontal radius for the shadow ellipse

    Raises:
        KerykeionException: If degrees_between_sun_and_moon is not a finite number.
    """
    return _native.chart_moon_parameters(elongation=degrees_between_sun_and_moon)

def draw_main_house_grid(main_subject_houses_list: list[KerykeionPointModel], house_cusp_generale_name_label: str='Cusp', text_color: str='#000000', x_position: int=750, y_position: int=30) -> str:
    """
    Generate SVG code for a grid of astrological houses for the main subject.

    Parameters:
    - main_subject_houses_list (list[KerykeionPointModel]): List of houses for the main subject.
    - house_cusp_generale_name_label (str): Label for the house cusp. Defaults to "Cusp".
    - text_color (str): Color of the text. Defaults to "#000000".
    - x_position (int): X position for the grid. Defaults to 750.
    - y_position (int): Y position for the grid. Defaults to 30.

    Returns:
    - str: The SVG code for the grid of houses.
    """
    return _native.chart_utils_draw_main_house_grid(
        main_subject_houses_list=main_subject_houses_list,
        house_cusp_generale_name_label=house_cusp_generale_name_label,
        text_color=text_color,
        x_position=x_position,
        y_position=y_position,
    )

def draw_secondary_house_grid(secondary_subject_houses_list: list[KerykeionPointModel], house_cusp_generale_name_label: str='Cusp', text_color: str='#000000', x_position: int=1015, y_position: int=30) -> str:
    """
    Generate SVG code for a grid of astrological houses for the secondary subject.

    Parameters:
    - secondary_subject_houses_list (list[KerykeionPointModel]): List of houses for the secondary subject.
    - house_cusp_generale_name_label (str): Label for the house cusp. Defaults to "Cusp".
    - text_color (str): Color of the text. Defaults to "#000000".
    - x_position (int): X position for the grid. Defaults to 1015.
    - y_position (int): Y position for the grid. Defaults to 30.

    Returns:
    - str: The SVG code for the grid of houses.
    """
    return _native.chart_utils_draw_secondary_house_grid(
        secondary_subject_houses_list=secondary_subject_houses_list,
        house_cusp_generale_name_label=house_cusp_generale_name_label,
        text_color=text_color,
        x_position=x_position,
        y_position=y_position,
    )

def draw_gauquelin_unified_grid(celestial_points: list, text_color: str='#000000', x_position: int=645, y_position: int=0, celestial_point_language: Optional['KerykeionLanguageCelestialPointModel']=None, plus_zone_color: str='var(--kerykeion-color-warning, #e6a817)', show_out_of_bounds: bool=False) -> str:
    """Unified Gauquelin table replacing both planet grid and house cusp grid.

    Renders a single table showing for each celestial point:
    Name | Sign Glyph | Longitude | R | Declination | Sector

    Supports multi-column layout for >18 points (columns extend leftward,
    using the same pattern as the standard planet grid). Sector values in
    "plus zones" (36, 1, 9, 10, 18, 19, 27, 28) are highlighted.

    Args:
        celestial_points: All active KerykeionPointModel instances.
        text_color: Default text fill color.
        x_position: SVG X offset for the table.
        y_position: SVG Y offset for the table.
        celestial_point_language: Language model for localized point names.
        plus_zone_color: Color for plus-zone sector highlighting.

    Returns:
        SVG string with the unified Gauquelin table.
    """
    return _native.chart_utils_draw_gauquelin_unified_grid(
        celestial_points=celestial_points,
        text_color=text_color,
        x_position=x_position,
        y_position=y_position,
        celestial_point_language=celestial_point_language,
        plus_zone_color=plus_zone_color,
        show_out_of_bounds=show_out_of_bounds,
    )

def draw_main_planet_grid(planets_and_houses_grid_title: str, subject_name: str, available_kerykeion_celestial_points: list[KerykeionPointModel], chart_type: ChartType, celestial_point_language: KerykeionLanguageCelestialPointModel, text_color: str='#000000', x_position: int=645, y_position: int=0, show_out_of_bounds: bool=False) -> str:
    """
    Draw the planet grid (main subject) and optional title.

    The entire output is wrapped in a single SVG group `<g>` so the
    whole block can be repositioned by changing the group transform.

    Args:
        planets_and_houses_grid_title: Title prefix to show for eligible chart types.
        subject_name: Subject name to append to the title.
        available_kerykeion_celestial_points: Celestial points to render in the grid.
        chart_type: Chart type identifier (Literal string).
        celestial_point_language: Language model for celestial point decoding.
        text_color: Text color for labels (default: "#000000").
        x_position: X translation applied to the outer `<g>` (default: 645).
        y_position: Y translation applied to the outer `<g>` (default: 0).

    Returns:
        SVG string for the main planet grid wrapped in a `<g>`.
    """
    return _native.chart_utils_draw_main_planet_grid(
        planets_and_houses_grid_title=planets_and_houses_grid_title,
        subject_name=subject_name,
        available_kerykeion_celestial_points=available_kerykeion_celestial_points,
        chart_type=chart_type,
        celestial_point_language=celestial_point_language,
        text_color=text_color,
        x_position=x_position,
        y_position=y_position,
        show_out_of_bounds=show_out_of_bounds,
    )

def draw_secondary_planet_grid(planets_and_houses_grid_title: str, second_subject_name: str, second_subject_available_kerykeion_celestial_points: list[KerykeionPointModel], chart_type: ChartType, celestial_point_language: KerykeionLanguageCelestialPointModel, text_color: str='#000000', x_position: int=910, y_position: int=0, show_out_of_bounds: bool=False) -> str:
    """
    Draw the planet grid for the secondary subject and its title.

    The entire output is wrapped in a single SVG group `<g>` so the
    whole block can be repositioned by changing the group transform.

    Args:
        planets_and_houses_grid_title: Title prefix (used except for Transit charts).
        second_subject_name: Name of the secondary subject.
        second_subject_available_kerykeion_celestial_points: Celestial points to render for the secondary subject.
        chart_type: Chart type identifier (Literal string).
        celestial_point_language: Language model for celestial point decoding.
        text_color: Text color for labels (default: "#000000").
        x_position: X translation applied to the outer `<g>` (default: 910).
        y_position: Y translation applied to the outer `<g>` (default: 0).

    Returns:
        SVG string for the secondary planet grid wrapped in a `<g>`.
    """
    return _native.chart_utils_draw_secondary_planet_grid(
        planets_and_houses_grid_title=planets_and_houses_grid_title,
        second_subject_name=second_subject_name,
        second_subject_available_kerykeion_celestial_points=second_subject_available_kerykeion_celestial_points,
        chart_type=chart_type,
        celestial_point_language=celestial_point_language,
        text_color=text_color,
        x_position=x_position,
        y_position=y_position,
        show_out_of_bounds=show_out_of_bounds,
    )

def draw_transit_aspect_grid(stroke_color: str, available_planets: list, aspects: list, x_indent: int=50, y_indent: int=250, box_size: int=14, aspects_settings: Union[list, None]=None) -> str:
    """
    Draw a rectangular aspect grid for transit charts.

    Unlike the triangular natal aspect grid, this grid shows all planet
    combinations in a full matrix format, suitable for comparing aspects
    between natal and transit planets.

    Args:
        stroke_color: CSS color for the grid lines.
        available_planets: List of planet dictionaries. Only planets with
            "is_active" set to True will be included.
        aspects: List of aspect dictionaries containing p1, p2, and aspect_degrees.
        x_indent: X-coordinate for the grid's left edge.
        y_indent: Y-coordinate for the grid's top edge.
        box_size: Width and height of each grid cell in pixels.
        aspects_settings: Optional aspect settings list; when provided, aspects
            whose name has no settings entry (e.g. declination parallels, which
            have no orb glyph and would render as a conjunction) are skipped.

    Returns:
        SVG string containing the transit aspect grid.
        str: SVG string representing the aspect grid.
    """
    return _native.chart_utils_draw_transit_aspect_grid(
        stroke_color=stroke_color,
        available_planets=available_planets,
        aspects=aspects,
        x_indent=x_indent,
        y_indent=y_indent,
        box_size=box_size,
        aspects_settings=aspects_settings,
    )

def format_location_string(location: str, max_length: int=35) -> str:
    """
    Format a location string to ensure it fits within a specified maximum length.

    If the location is longer than max_length, it attempts to shorten by using only
    the first and last parts separated by commas. If still too long, it truncates
    and adds ellipsis.

    Args:
        location: The original location string
        max_length: Maximum allowed length for the output string (default: 35)

    Returns:
        Formatted location string that fits within max_length
    """
    return _native.chart_utils_format_location_string(location=location, max_length=max_length)

def format_datetime_with_timezone(iso_datetime_string: str) -> str:
    """
    Format an ISO datetime string with a custom format that includes properly formatted timezone.

    Supports BCE dates (negative years in ISO 8601 extended format) that Python's
    ``datetime.fromisoformat`` cannot parse.

    Args:
        iso_datetime_string: ISO formatted datetime string

    Returns:
        Formatted datetime string with properly formatted timezone offset (HH:MM)
    """
    return _native.chart_utils_format_datetime_with_timezone(
        iso_datetime_string=iso_datetime_string,
    )

def calculate_element_points(planets_settings: Sequence[KerykeionSettingsCelestialPointModel], celestial_points_names: Sequence[str], subject: Union[AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel], *, method: ElementQualityDistributionMethod='weighted', custom_weights: Optional[Mapping[str, float]]=None, include_fixed_stars: bool=False) -> dict[str, float]:
    """
    Calculate elemental totals for a subject using the selected strategy.

    Args:
        planets_settings: Planet configuration list (kept for API compatibility).
        celestial_points_names: Celestial point names to include.
        subject: Astrological subject with planetary data.
        method: Calculation method (pure_count or weighted). Defaults to weighted.
        custom_weights: Optional overrides for point weights keyed by name.
        include_fixed_stars: Also count the subject's active fixed stars (weight
            0.2 unless overridden in the table); off by default so the totals
            cover exactly the named points.

    Returns:
        Dictionary mapping each element to its accumulated total.
    """
    return _native.chart_utils_calculate_element_points(
        _planets_settings=planets_settings,
        celestial_points_names=celestial_points_names,
        subject=subject,
        method=method,
        custom_weights=custom_weights,
        include_fixed_stars=include_fixed_stars,
        default_weights=DEFAULT_WEIGHTED_POINT_WEIGHTS,
    )

def calculate_synastry_element_points(planets_settings: Sequence[KerykeionSettingsCelestialPointModel], celestial_points_names: Sequence[str], subject1: AstrologicalSubjectModel, subject2: AstrologicalSubjectModel, *, method: ElementQualityDistributionMethod='weighted', custom_weights: Optional[Mapping[str, float]]=None, include_fixed_stars: bool=False, as_percentages: bool=True) -> dict[str, float]:
    """
    Calculate combined element points for a synastry chart.

    With ``as_percentages=True`` (default, backward-compatible) the returned
    values are percentages summing to 100. With ``as_percentages=False`` they
    are the raw combined weighted point totals of both subjects — matching what
    every single-subject distribution helper returns, so a caller (the chart
    data factory) can populate the model's documented "points total" fields
    consistently and derive percentages itself.

    Args:
        planets_settings: Planet configuration list (unused but preserved).
        celestial_points_names: Celestial point names to process.
        subject1: First astrological subject.
        subject2: Second astrological subject.
        method: Calculation strategy (pure_count or weighted).
        custom_weights: Optional overrides for point weights.
        include_fixed_stars: Also count each subject's active fixed stars
            (weight 0.2 unless overridden); off by default so the totals cover
            exactly the named points.

    Returns:
        Dictionary with element percentages summing to 100.
    """
    return _native.chart_utils_calculate_synastry_element_points(
        _planets_settings=planets_settings,
        celestial_points_names=celestial_points_names,
        subject1=subject1,
        subject2=subject2,
        method=method,
        custom_weights=custom_weights,
        include_fixed_stars=include_fixed_stars,
        as_percentages=as_percentages,
        default_weights=DEFAULT_WEIGHTED_POINT_WEIGHTS,
    )

def draw_house_comparison_grid(house_comparison: 'HouseComparisonModel', celestial_point_language: KerykeionLanguageCelestialPointModel, active_points: list[AstrologicalPoint], *, points_owner_subject_number: Literal[1, 2]=1, text_color: str='var(--kerykeion-color-neutral-content)', house_position_comparison_label: str='House Position Comparison', return_point_label: str='Return Point', return_label: str='DualReturnChart', radix_label: str='Radix', x_position: int=1100, y_position: int=0) -> str:
    """
    Generate SVG code for displaying a comparison of points across houses between two charts.

    Parameters:
    - house_comparison ("HouseComparisonModel"): Model containing house comparison data,
      including first_subject_name, second_subject_name, and points in houses.
    - celestial_point_language (KerykeionLanguageCelestialPointModel): Language model for celestial points
    - active_celestial_points (list[KerykeionPointModel]): List of active celestial points to display
    - text_color (str): Color for the text elements

    Returns:
    - str: SVG code for the house comparison grid.
    """
    return _native.chart_utils_draw_house_comparison_grid(
        house_comparison=house_comparison,
        celestial_point_language=celestial_point_language,
        active_points=active_points,
        points_owner_subject_number=points_owner_subject_number,
        text_color=text_color,
        house_position_comparison_label=house_position_comparison_label,
        return_point_label=return_point_label,
        return_label=return_label,
        radix_label=radix_label,
        x_position=x_position,
        y_position=y_position,
    )

def draw_single_house_comparison_grid(house_comparison: 'HouseComparisonModel', celestial_point_language: KerykeionLanguageCelestialPointModel, active_points: list[AstrologicalPoint], *, points_owner_subject_number: Literal[1, 2]=1, text_color: str='var(--kerykeion-color-neutral-content)', house_position_comparison_label: str='House Position Comparison', return_point_label: str='Return Point', natal_house_label: str='Natal House', x_position: int=1030, y_position: int=0) -> str:
    """
    Generate SVG code for displaying celestial points and their house positions.

    Parameters:
    - house_comparison ("HouseComparisonModel"): Model containing house comparison data,
      including first_subject_name, second_subject_name, and points in houses.
    - celestial_point_language (KerykeionLanguageCelestialPointModel): Language model for celestial points
    - active_points (list[AstrologicalPoint]): List of active celestial points to display
    - points_owner_subject_number (Literal[1, 2]): Which subject's points to display (1 for first, 2 for second)
    - text_color (str): Color for the text elements
    - house_position_comparison_label (str): Label for the house position comparison grid
    - return_point_label (str): Label for the return point column
    - house_position_label (str): Label for the house position column
    - x_position (int): X position for the grid
    - y_position (int): Y position for the grid

    Returns:
    - str: SVG code for the house position grid.
    """
    return _native.chart_utils_draw_single_house_comparison_grid(
        house_comparison=house_comparison,
        celestial_point_language=celestial_point_language,
        active_points=active_points,
        points_owner_subject_number=points_owner_subject_number,
        text_color=text_color,
        house_position_comparison_label=house_position_comparison_label,
        return_point_label=return_point_label,
        natal_house_label=natal_house_label,
        x_position=x_position,
        y_position=y_position,
    )

def draw_cusp_comparison_grid(house_comparison: 'HouseComparisonModel', celestial_point_language: 'KerykeionLanguageCelestialPointModel', *, cusps_owner_subject_number: Literal[1, 2]=1, text_color: str='var(--kerykeion-color-neutral-content)', cusp_position_comparison_label: str='Cusp Position Comparison', owner_cusp_label: str='Owner Cusp', projected_house_label: str='Projected House', x_position: int=1030, y_position: int=0) -> str:
    """
    Generate SVG code for displaying house cusps and their positions in reciprocal houses.

    Parameters:
    - house_comparison (HouseComparisonModel): House comparison data
    - celestial_point_language (KerykeionLanguageCelestialPointModel): Language settings
    - cusps_owner_subject_number (int): Which subject's cusps to display (1 or 2)
    - text_color (str): Color for text elements
    - cusp_position_comparison_label (str): Label for the comparison section
    - owner_cusp_label (str): Label for owner cusp column
    - projected_house_label (str): Label for projected house column
    - x_position (int): X position for the grid
    - y_position (int): Y position for the grid

    Returns:
    - str: SVG representation of the cusp comparison grid
    """
    return _native.chart_utils_draw_cusp_comparison_grid(
        house_comparison=house_comparison,
        celestial_point_language=celestial_point_language,
        cusps_owner_subject_number=cusps_owner_subject_number,
        text_color=text_color,
        cusp_position_comparison_label=cusp_position_comparison_label,
        owner_cusp_label=owner_cusp_label,
        projected_house_label=projected_house_label,
        x_position=x_position,
        y_position=y_position,
    )

def draw_single_cusp_comparison_grid(house_comparison: 'HouseComparisonModel', celestial_point_language: 'KerykeionLanguageCelestialPointModel', *, cusps_owner_subject_number: Literal[1, 2]=1, text_color: str='var(--kerykeion-color-neutral-content)', cusp_position_comparison_label: str='Cusp Position Comparison', owner_cusp_label: str='Owner Cusp', projected_house_label: str='Projected House', x_position: int=1030, y_position: int=0) -> str:
    """
    Generate SVG code for displaying house cusps and their positions in reciprocal houses (single grid).

    Parameters:
    - house_comparison (HouseComparisonModel): House comparison data
    - celestial_point_language (KerykeionLanguageCelestialPointModel): Language settings
    - cusps_owner_subject_number (int): Which subject's cusps to display (1 or 2)
    - text_color (str): Color for text elements
    - cusp_position_comparison_label (str): Label for the comparison section
    - owner_cusp_label (str): Label for owner cusp column
    - projected_house_label (str): Label for projected house column
    - x_position (int): X position for the grid
    - y_position (int): Y position for the grid

    Returns:
    - str: SVG representation of the cusp comparison grid
    """
    return _native.chart_utils_draw_single_cusp_comparison_grid(
        house_comparison=house_comparison,
        celestial_point_language=celestial_point_language,
        cusps_owner_subject_number=cusps_owner_subject_number,
        text_color=text_color,
        cusp_position_comparison_label=cusp_position_comparison_label,
        owner_cusp_label=owner_cusp_label,
        projected_house_label=projected_house_label,
        x_position=x_position,
        y_position=y_position,
    )

def make_lunar_phase(degrees_between_sun_and_moon: float, latitude: float) -> str:
    """Build the SVG fragment that renders the Moon's illuminated phase.

    The phase geometry is derived purely from the Sun-Moon elongation; the
    terminator is drawn as an ellipse whose width tracks the illuminated
    fraction.

    Args:
        degrees_between_sun_and_moon: Sun-Moon elongation in degrees (0 = new
            moon, 180 = full moon).
        latitude: Observer's latitude. Unused; retained for backward
            compatibility with older call sites.

    Returns:
        An SVG string drawing the Moon disc with its bright/shadow regions.
    """
    return _native.chart_lunar_phase(
        elongation=degrees_between_sun_and_moon,
        latitude=latitude,
    )

def calculate_quality_points(planets_settings: Sequence[KerykeionSettingsCelestialPointModel], celestial_points_names: Sequence[str], subject: Union[AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel], *, method: ElementQualityDistributionMethod='weighted', custom_weights: Optional[Mapping[str, float]]=None, include_fixed_stars: bool=False) -> dict[str, float]:
    """
    Calculate modality totals for a subject using the selected strategy.

    Args:
        planets_settings: Planet configuration list (kept for API compatibility).
        celestial_points_names: Celestial point names to include.
        subject: Astrological subject with planetary data.
        method: Calculation method (pure_count or weighted). Defaults to weighted.
        custom_weights: Optional overrides for point weights keyed by name.
        include_fixed_stars: Also count the subject's active fixed stars (weight
            0.2 unless overridden in the table); off by default so the totals
            cover exactly the named points.

    Returns:
        Dictionary mapping each modality to its accumulated total.
    """
    return _native.chart_utils_calculate_quality_points(
        _planets_settings=planets_settings,
        celestial_points_names=celestial_points_names,
        subject=subject,
        method=method,
        custom_weights=custom_weights,
        include_fixed_stars=include_fixed_stars,
        default_weights=DEFAULT_WEIGHTED_POINT_WEIGHTS,
    )

def calculate_synastry_quality_points(planets_settings: Sequence[KerykeionSettingsCelestialPointModel], celestial_points_names: Sequence[str], subject1: AstrologicalSubjectModel, subject2: AstrologicalSubjectModel, *, method: ElementQualityDistributionMethod='weighted', custom_weights: Optional[Mapping[str, float]]=None, include_fixed_stars: bool=False, as_percentages: bool=True) -> dict[str, float]:
    """
    Calculate combined modality points for a synastry chart.

    With ``as_percentages=True`` (default) the values are percentages summing to
    100; with ``as_percentages=False`` they are raw combined point totals (see
    :func:`calculate_synastry_element_points`).

    Args:
        planets_settings: Planet configuration list (unused but preserved).
        celestial_points_names: Celestial point names to process.
        subject1: First astrological subject.
        subject2: Second astrological subject.
        method: Calculation strategy (pure_count or weighted).
        custom_weights: Optional overrides for point weights.
        include_fixed_stars: Also count each subject's active fixed stars
            (weight 0.2 unless overridden); off by default so the totals cover
            exactly the named points.

    Returns:
        Dictionary with modality percentages summing to 100.
    """
    return _native.chart_utils_calculate_synastry_quality_points(
        _planets_settings=planets_settings,
        celestial_points_names=celestial_points_names,
        subject1=subject1,
        subject2=subject2,
        method=method,
        custom_weights=custom_weights,
        include_fixed_stars=include_fixed_stars,
        as_percentages=as_percentages,
        default_weights=DEFAULT_WEIGHTED_POINT_WEIGHTS,
    )

def draw_gauquelin_sectors(r: Union[int, float], inner_r: Union[int, float], outer_r: Union[int, float], seventh_house_degree_ut: float, color: str='var(--kerykeion-color-secondary)', gauquelin_cusps: Optional[list[float]]=None) -> str:
    """Draw 36 Gauquelin sector divisions, replacing the 12-house system.

    The Gauquelin system divides the diurnal circle into 36 sectors
    numbered clockwise from the Ascendant (east horizon).
    When ``gauquelin_cusps`` are provided, sector lines are drawn at the
    actual diurnal-arc cusp positions (unequal zodiacal spacing).

    Args:
        r: Main chart radius (same as for house cusps).
        inner_r: Inner radius offset (first_circle_radius).
        outer_r: Outer radius offset (third_circle_radius).
        seventh_house_degree_ut: Descendant degree for chart orientation.
        color: CSS color for sector cusp lines.
        gauquelin_cusps: 36 zodiacal longitudes for actual sector boundaries.

    Returns:
        SVG string with 36 sector lines + sector numbers (replaces makeHouses).
    """
    return _native.chart_utils_draw_gauquelin_sectors(
        r=r,
        inner_r=inner_r,
        outer_r=outer_r,
        seventh_house_degree_ut=seventh_house_degree_ut,
        color=color,
        gauquelin_cusps=gauquelin_cusps,
    )

def draw_gauquelin_sector_hit_areas(r: Union[int, float], c1: Union[int, float], c3: Union[int, float], seventh_house_degree_ut: float, gauquelin_cusps: Optional[list[float]]=None) -> str:
    """Draw 36 transparent annular wedges for interactive Gauquelin sector highlighting.

    Each wedge spans a Gauquelin sector between the outer circle (c1)
    and the inner circle (c3). When ``gauquelin_cusps`` are provided,
    wedge boundaries match the actual diurnal-arc cusp positions.

    Args:
        r: Chart radius in pixels.
        c1: Outer boundary dropin offset (first_circle_radius).
        c3: Inner boundary dropin offset (third_circle_radius).
        seventh_house_degree_ut: Descendant absolute position for wheel orientation.
        gauquelin_cusps: 36 zodiacal longitudes for actual sector boundaries.

    Returns:
        SVG string containing 36 transparent annular wedge elements.
    """
    return _native.chart_utils_draw_gauquelin_sector_hit_areas(
        r=r,
        c1=c1,
        c3=c3,
        seventh_house_degree_ut=seventh_house_degree_ut,
        gauquelin_cusps=gauquelin_cusps,
    )
