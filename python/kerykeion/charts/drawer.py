# -*- coding: utf-8 -*-
"""SVG chart rendering for already-computed chart data.

``ChartDrawer`` takes a ``ChartDataModel`` from ``ChartDataFactory`` and renders
natal, synastry, transit, return, composite and progression wheels in modern or
classic style. See https://www.kerykeion.net/python-library/docs/v6/charts and
https://www.kerykeion.net/python-library/docs/v6/chart_internals for options and the
``kr:`` metadata contract.

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from dataclasses import dataclass
from pathlib import Path
from typing import Any, List, Literal, Mapping, Optional, Protocol, Sequence, TYPE_CHECKING, Union, cast, get_args

from kerykeion import _native


from kerykeion.schemas import ActiveAspect, ChartType, KerykeionException
from kerykeion.schemas.models import (
    AstrologicalSubjectModel,
    CompositeSubjectModel,
    PlanetReturnModel,
    SingleChartDataModel,
    DualChartDataModel,
    ChartDataModel,
    KerykeionPointModel,
)
from kerykeion.settings.translations import LANGUAGE_SETTINGS
from kerykeion.settings.config_constants import DEFAULT_ACTIVE_POINTS
from kerykeion.schemas.literals import (
    AstrologicalPoint,
    Sign,
    KerykeionChartLanguage,
    KerykeionChartStyle,
    KerykeionChartTheme,
    KerykeionGlyphSize,
)
from kerykeion.settings.chart_defaults import (
    DEFAULT_CELESTIAL_POINTS_SETTINGS,
    DEFAULT_CHART_ASPECTS_SETTINGS,
    DEFAULT_CHART_COLORS,
    _CelestialPointSetting,
    _ChartAspectSetting,
)

# Type for subjects that can be the primary (first) subject in any chart type.
# - AstrologicalSubjectModel: Standard birth chart subject
# - CompositeSubjectModel: Midpoint composite of two subjects
# - PlanetReturnModel: Solar/Lunar return chart subject
FirstSubjectType = Union[AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel]
SecondSubjectType = Union[AstrologicalSubjectModel, PlanetReturnModel, None]

DIURNALITY_GLYPH_DROP: int = 14

DIURNALITY_ROW_CLEAR_WIDTH: float = 228.0

def info_row_clear_width(row_index: int, drop: float=0.0) -> float:
    """Clear width in px available to bottom-left row *row_index*, at 10px text.

    Derived from the geometry described above rather than tabulated, so the two
    cannot drift: the rows sit inside the wheel's chord, the chord narrows going
    upward, and text rises about 10px above its baseline — so the binding
    measurement for a row drawn at ``y`` is the chord at ``y - 10``.

    The spread is wide enough to matter. Row 5 has 229px and row 0 only 134,
    which is why a line that fits at the bottom of the panel can run under the
    wheel at the top of it. Anything written into these rows should be measured
    against its own row, never against the roomiest one.

    *drop* is how far the block has been slid down from the template baselines.
    The natal layout does that to close level with the aspect grid, and a row
    measured without it is charged for a chord it no longer sits on.
    """
    return _native.drawer_info_clear_width(row_index=row_index, drop=drop)

def truncate_to_width(text: str, budget: float, ellipsis_symbol: str='…', font_size: float=10.0) -> str:
    """Shorten *text* until :func:`estimate_text_width` fits *budget*.

    Keeps at least one character of a non-empty *text*, even when that overshoots:
    returning nothing would leave the value on the diurnality row with no owner,
    the very ambiguity the wheel names are there to remove. The overshoot is
    bounded by one glyph plus the ellipsis and is only reachable when the row's
    fixed text has already eaten the budget, which no shipped translation does —
    see the guard in :meth:`InfoSectionBuilder.build_dual_diurnality_info`.

    Empty text stays empty rather than becoming a bare ellipsis.

    *budget* is in pixels at *font_size*. Both default to the info panel's 10px,
    which is the only caller in this module — but a caller measuring 16px text
    against a pixel budget got a 53% overrun when the size was hardcoded here,
    so it is a parameter.

    Cuts by code point, not by grapheme cluster: a Devanagari conjunct or an
    emoji ZWJ sequence can lose its tail and leave a dangling virama or joiner
    before the ellipsis. It never overruns the budget — the pieces are charged
    individually — so this is a quality limit rather than a layout one.
    """
    return _native.drawer_truncate_info(
        text=text,
        budget=budget,
        ellipsis_symbol=ellipsis_symbol,
        font_size=font_size,
    )


#: Sentinel for per-render style/ring/glyph overrides (mirrors the pin:
#: omitted keeps the drawer default for that render).

#: Sentinel for a missing live attribute (distinct from a live ``None``,
#: which the source renders as empty and therefore wins over the cache).

#: Subject keys holding nested subject mappings (composite parents).
#: They recurse live per render; house-cusp/lunar/Gauquelin-cusp/
#: polar-fallback structures below also refresh live, while every other
#: mapping/list value is a computed structure (wheel points, comparison
#: grids, analysis, fixed-star/midpoint lists) pinned to the construction
#: snapshot.
#: The source snapshots wheel points and chart analysis at construction
#: while its info panels, houses grids and lunar disc read the captured
#: subject references live.

#: House-cusp point fields read live per render through the source's
#: ``get_houses_list`` (twelve cusp models).

#: Mapping/list subject structures that stay source-live per render alongside
#: scalars: the lunar-phase struct (info row + disc), the twelve house-cusp
#: models plus their ordered name list (houses grids + sectors), the
#: Gauquelin sector cusps (wheel ring + hit areas when Gauquelin points are
#: drawn), and the polar-fallback records (effective-system note). All other
#: lists/dicts stay pinned to the construction snapshot.


@dataclass
class VerticalOffsetsConfig:
    """
    Mutable configuration for vertical positioning of chart elements.

    These offsets control the Y-translation of different SVG groups within
    the chart. They are adjusted dynamically based on the number of active
    celestial points to prevent content overflow.

    The chart layout has two anchor strategies:
    1. Bottom-anchored elements (wheel, aspect_grid, lunar_phase): Stay pinned
       to the bottom of the SVG canvas.
    2. Top elements (title, elements, qualities): Shift partially to maintain
       visual balance.

    Attributes:
        wheel: Vertical offset for the main wheel group
        grid: Vertical offset for planet/house data grids
        aspect_grid: Vertical offset for aspect grid (table mode)
        aspect_list: Vertical offset for aspect list (list mode)
        title: Vertical offset for chart title
        elements: Vertical offset for element percentages display
        qualities: Vertical offset for quality percentages display
        lunar_phase: Vertical offset for lunar phase icon
        bottom_left: Vertical offset for bottom-left info section
    """

    wheel: float = 50.0
    grid: float = 0.0
    aspect_grid: float = 50.0
    aspect_list: float = 50.0
    title: float = 0.0
    elements: float = 0.0
    qualities: float = 0.0
    lunar_phase: float = 518.0
    bottom_left: float = 0.0

    def shift_bottom_anchored_elements(self, delta: float) -> None:
        """
        Shift all bottom-anchored elements by the specified delta.

        This method is used when the chart height increases due to additional
        active celestial points. Bottom-anchored elements need to move down
        by the full height increase to stay "pinned" to the SVG bottom.

        Args:
            delta: The number of pixels to shift elements down.
        """
        self.__dict__.update(_native.drawer_shift_bottom(delta=delta, values={
            "wheel": self.wheel,
            "grid": self.grid,
            "aspect_grid": self.aspect_grid,
            "aspect_list": self.aspect_list,
            "title": self.title,
            "elements": self.elements,
            "qualities": self.qualities,
            "lunar_phase": self.lunar_phase,
            "bottom_left": self.bottom_left,
        }))

    def shift_top_elements(self, shift: float) -> None:
        """
        Shift top elements (title, elements, qualities) by the specified amount.

        Top elements receive a partial shift to maintain visual balance when
        the chart height increases. This prevents excessive spacing while
        keeping content readable.

        Args:
            shift: The number of pixels to shift elements down.
        """
        self.__dict__.update(_native.drawer_shift_top(shift=shift, values={
            "wheel": self.wheel,
            "grid": self.grid,
            "aspect_grid": self.aspect_grid,
            "aspect_list": self.aspect_list,
            "title": self.title,
            "elements": self.elements,
            "qualities": self.qualities,
            "lunar_phase": self.lunar_phase,
            "bottom_left": self.bottom_left,
        }))

    def to_dict(self) -> dict[str, float]:
        """
        Convert offsets to a dictionary for template substitution.

        Returns:
            Dictionary mapping offset names to their float values.
        """
        return _native.drawer_get_offsets(values={
            "wheel": self.wheel,
            "grid": self.grid,
            "aspect_grid": self.aspect_grid,
            "aspect_list": self.aspect_list,
            "title": self.title,
            "elements": self.elements,
            "qualities": self.qualities,
            "lunar_phase": self.lunar_phase,
            "bottom_left": self.bottom_left,
        })


@dataclass(frozen=True)
class ChartDimensionsConfig:
    """
    Immutable configuration for SVG canvas dimensions.

    These dimensions define the default width and height for different chart types.
    Width varies based on the number of grids and elements displayed alongside
    the main wheel.

    Attributes:
        default_height: Standard height for all chart types (550px)
        natal_width: Single-wheel charts (Natal, Composite, SingleReturn)
        full_width: Dual-wheel charts with aspect list
        full_width_with_table: Dual-wheel charts with aspect table grid
        synastry_width: Synastry with house comparison grids
        ultra_wide_width: DualReturnChart with extended grids
    """

    default_height: int = 550
    natal_width: int = 870
    full_width: int = 1250
    full_width_with_table: int = 1250
    synastry_width: int = 1570
    ultra_wide_width: int = 1320


@dataclass(frozen=True)
class CircleRadiiConfig:
    """
    Immutable configuration for concentric circle radii.

    The astrological wheel is composed of concentric circles:
    - main_radius: Distance from center to outermost wheel edge
    - first_circle: Outer boundary (0 for internal view, >0 for external)
    - second_circle: Zodiac sign ring boundary
    - third_circle: Inner boundary for aspect lines

    Two layouts are supported:
    1. Internal view (default): Planets drawn inside the zodiac ring
    2. External view: Planets drawn outside the zodiac ring (Natal only)

    Attributes:
        main_radius: Main wheel radius (240px from center)
        single_wheel_first: First circle for internal/single-wheel layout
        single_wheel_second: Second circle for internal/single-wheel layout
        single_wheel_third: Third circle for internal/single-wheel layout
        external_view_first: First circle for external view layout
        external_view_second: Second circle for external view layout
        external_view_third: Third circle for external view layout
    """

    main_radius: int = 240
    # Single-wheel and dual-wheel internal layout (planets inside zodiac ring)
    single_wheel_first: int = 0
    single_wheel_second: int = 36
    single_wheel_third: int = 120
    # External view layout (planets outside zodiac ring, Natal only)
    external_view_first: int = 56
    external_view_second: int = 92
    external_view_third: int = 112


DEFAULT_DIMENSIONS = ChartDimensionsConfig()
DEFAULT_RADII = CircleRadiiConfig()


@dataclass(frozen=True)
class GridPositionsConfig:
    """
    Immutable configuration for horizontal grid positions.

    These X-coordinates define where each data grid starts on the SVG canvas.
    Grids are positioned right of the main wheel, with secondary grids
    (for dual-wheel charts) placed further right.

    Attributes:
        main_planet_x: X position for primary subject planets table
        main_houses_x: X position for primary subject houses table
        secondary_planet_x: X position for secondary subject planets table
        secondary_houses_x: X position for secondary subject houses table
        house_comparison_first_x: First comparison grid (Synastry/DualReturn)
        house_comparison_second_x: Second comparison grid (Synastry/DualReturn)
        transit_house_comparison_x: Transit house comparison position
        transit_aspect_grid_x: Aspect grid X position (table mode)
        transit_aspect_grid_y: Aspect grid Y position (table mode)
    """
    main_planet_x: int = 645
    main_houses_x: int = 750
    secondary_planet_x: int = 910
    secondary_houses_x: int = 1015
    house_comparison_first_x: int = 1090
    house_comparison_second_x: int = 1290
    transit_house_comparison_x: int = 980
    transit_aspect_grid_x: int = 550
    transit_aspect_grid_y: int = 450

DEFAULT_GRID_POSITIONS = GridPositionsConfig()


class InfoSectionBuilder:
    """Builder for top_left and bottom_left informational sections.

    This class extracts common patterns for building the info sections
    displayed in chart corners, reducing duplication across chart types.
    """

    def __init__(self, drawer: 'ChartDrawer'):
        """Initialize the builder with a drawer reference.

        Args:
            drawer: The ChartDrawer instance to build info sections for.
        """
        self.drawer = drawer


    def build_zodiac_info(self) -> str:
        """Build the zodiac/ayanamsa info string."""
        return _native.drawer_zodiac_info(owner=self.drawer)

    def zodiac_row_carries_an_ayanamsa(self) -> bool:
        """Whether the zodiac row is the long kind, and so wants the last line.

        Asked of the subject rather than of the string: matching on the word
        "Ayanamsa" would be right in English and wrong in the other nine
        languages the panel ships.
        """
        return _native.drawer_zodiac_displays_ayanamsa(owner=self.drawer)

    def build_lunar_phase_info_line(self, subject, prefix: str='') -> str:
        """The phase row on its own, for panels that lay their rows out as a list."""
        return _native.drawer_lunar_phase_line(
            owner=self.drawer,
            subject_model=subject,
            prefix=prefix,
        )


    def build_domification_info(self, second_subject=None, row_index: int=1) -> str:
        """Build the domification string, including both differing dual-wheel systems."""
        return _native.drawer_domification_info(
            owner=self.drawer,
            second_subject=second_subject,
            row_index=row_index,
        )

    def build_perspective_info(self, subject, row_index: Optional[int]=None, drop: float=0.0) -> str:
        """Build the perspective type string, fitted to its row when one is given.

        The fixed-slot renderers pass the slot the row lands on; the natal
        renderer passes nothing because it fits every row itself at placement.
        Without this the Russian apparent-geocentric string, 198px, ran 19px
        under the wheel from slot 3 (178.7px clear).

        *drop* is how far the panel's block sits below the template baselines
        when the row is drawn. The synastry and composite panels never draw a
        moon disc, so their block always takes the disc's 30px and their rows
        sit on a wider chord — fitted at the template height, the Russian
        string was cut in a slot it fit with 55px to spare. The disc-bearing
        panels pass nothing: exact when the disc is there, and merely a narrower
        budget — never an overrun — in the rare moonless render that drops too.
        """
        return _native.drawer_perspective_info(
            owner=self.drawer,
            subject_model=subject,
            row_index=row_index,
            drop=drop,
        )

    def refit_perspective_to_landing(self, template_dict: dict, subject, written_index: int, drop: float=0.0) -> None:
        """Rebuild the perspective row for the slot the packing lands it on.

        The fixed-slot renderers fit the row where they write it, but a row
        below can come back empty — every solar arc states no diurnality, a
        subject without a moon writes no phase line — and the packing then
        carries the perspective down onto a wider chord, still cut for the
        narrower one it left. Called last, once the rows below it are final.
        """
        return _native.drawer_refit_perspective(
            owner=self.drawer,
            template=template_dict,
            subject_model=subject,
            written_index=written_index,
            drop=drop,
        )

    def build_houses_system_info(self, subject, second_subject=None, row_index: int=1) -> str:
        """Build compact house-system text, including a differing second wheel."""
        return _native.drawer_houses_info(
            owner=self.drawer,
            subject_model=subject,
            second_subject=second_subject,
            row_index=row_index,
        )

    def build_lunar_phase_info(self, template_dict: dict, subject, prefix: str='', key_phase: str='bottom_left_5', row_index: Optional[int]=5) -> None:
        """Populate template_dict with the lunar phase name, if available.

        The lunation day used to print above this on its own row — "Lunation
        Day: 9", the moon's age in days since the new moon. It is gone: the
        phase already says where in the cycle the moon is, in the words a reader
        thinks in, and the disc drawn beside it says the same thing again in a
        picture. A number that has to be translated back into "waxing, about a
        third of the way" earns neither the row it took nor the width, which on
        this panel is the scarce thing — the wheel's chord narrows every line.

        Args:
            template_dict: Dictionary to populate.
            subject: Subject with potential lunar_phase data.
            prefix: Optional prefix for labels (e.g., "Transit ").
            key_phase: Template key for phase name.
        """
        return _native.drawer_set_lunar_phase_row(
            owner=self.drawer,
            template=template_dict,
            subject_model=subject,
            prefix=prefix,
            key=key_phase,
            row_index=row_index,
        )


    def build_diurnality_info(self, subject) -> str:
        """Build the diurnality line for a single-wheel chart.

        Whether the Sun stood above or below the horizon is an observable fact
        shared by every tradition, so the wording stays descriptive
        ("Diurnality: Nocturnal") and leaves any one school's vocabulary for what
        follows from it out of the neutral info panel.

        Args:
            subject: Subject exposing ``is_diurnal`` and ``perspective_type``.

        Returns:
            The formatted line, or ``""`` when diurnality does not apply.
        """
        return _native.drawer_diurnality_info(
            owner=self.drawer,
            subject_model=subject,
        )

    def build_relationship_score_info(self) -> tuple[str, str]:
        """Build the synastry relationship-score rows: the value, then its band.

        Returns two empty strings unless the option is on AND the chart data
        actually carries a score: ``create_synastry_chart_data`` computes one by
        default, but the generic factory does not, and a chart drawn from the
        generic path must print nothing rather than a zero it never measured.

        Two rows rather than one because of where they sit. The score is a count
        of weighted contacts, so the number means nothing without the band it
        falls in — but a synastry panel's first row has only ~134px of clear
        width before the wheel, and "Relationship Score: 12 (Important)" needs
        156 even in English. A synastry leaves rows 0 and 1 both empty, so the
        pair fits with room to spare in every shipped language instead of one
        row being truncated in most of them.
        """
        return _native.drawer_relationship_score_info(owner=self.drawer)


    def build_dual_diurnality_info(self, first: tuple, second: tuple, second_may_be_directed: bool=False, row_index: int=5) -> str:
        """Build one diurnality line covering both wheels of a dual chart.

        Diurnality belongs to a single chart: the same placement reads
        differently depending on the diurnality of the chart it sits in, so a
        two-wheel chart needs both values or neither is interpretable. They share
        one line, each behind the name of its own wheel, so a bare "Nocturnal"
        can never be read as a statement about the wrong chart.

        Everything on this row is fighting for about 228px — see
        :data:`DIURNALITY_ROW_CLEAR_WIDTH` — so two of its choices are about
        space rather than style. The separator is a single-spaced "·" rather
        than the wide one used elsewhere in this panel, and there is no
        "Diurnality:" label; the wheel names carry the meaning perfectly well on
        their own, since "Natal Nocturnal" needs no heading to be understood.

        The values and separators are shipped text and fixed, so the wheel names
        absorb whatever is left, cut to :func:`estimate_text_width` rather than to
        a character count. That distinction is the whole point: eight ideographs
        are twice the width of eight Latin letters, and a character cap sent a
        Chinese-named synastry clean under the wheel while its test stayed green.

        Args:
            first: ``(subject, wheel_name)`` for the first wheel.
            second: ``(subject, wheel_name)`` for the second wheel.

        Returns:
            The joined line, or ``""`` when neither wheel has an applicable value.
        """
        return _native.drawer_dual_diurnality_info(
            owner=self.drawer,
            first=first,
            second=second,
            second_may_be_directed=second_may_be_directed,
            row_index=row_index,
        )

    def build_location_coordinates(self, latitude: float, longitude: float, use_abbreviations: bool=False) -> tuple[str, str]:
        """Build formatted latitude and longitude strings.

        Args:
            latitude: Geographic latitude.
            longitude: Geographic longitude.
            use_abbreviations: Use N/S/E/W instead of full words.

        Returns:
            Tuple of (latitude_string, longitude_string).
        """
        return _native.drawer_location_coordinates(
            owner=self.drawer,
            latitude=latitude,
            longitude=longitude,
            use_abbreviations=use_abbreviations,
        )


class ChartRendererProtocol(Protocol):
    """Protocol defining the interface for chart type-specific renderers.

    Each chart type (Natal, Transit, Synastry, etc.) implements this protocol
    to provide specialized rendering logic while sharing common infrastructure
    from ChartDrawer.
    """

    def setup_wheel(self, template_dict: dict) -> None:
        """Configure all classic wheel fragments independently of panels."""
        ...

    def setup_circles(self, template_dict: dict) -> None:
        """Configure concentric circle SVG elements for the wheel."""
        ...

    def setup_aspects(self, template_dict: dict) -> None:
        """Configure aspect lines and grid/list display."""
        ...

    def setup_info_sections(self, template_dict: dict) -> None:
        """Configure top_left and bottom_left informational text."""
        ...

    def setup_grids(self, template_dict: dict) -> None:
        """Configure planet and house grid tables."""
        ...

    def setup_house_comparison(self, template_dict: dict) -> None:
        """Configure house comparison grid (dual-wheel charts only)."""
        ...

    def render(self, template_dict: dict, *, include_classic_wheel: bool = True) -> None:
        """Execute all setup methods in order to populate template_dict."""
        ...


class BaseChartRenderer:
    """Base class providing common functionality for chart renderers.

    Subclasses override specific setup methods to customize rendering
    for their chart type while inheriting shared infrastructure.

    Attributes:
        drawer: Reference to the parent ChartDrawer instance.
    """
    def __init__(self, drawer: "ChartDrawer"):
        """Retain the configured parent drawer without rendering a chart.

        ``drawer`` supplies chart data, layout options and translations for
        subsequent renderer methods. Initialization generates no SVG.
        """
        self.drawer = drawer
    def get_initial_width(self) -> float:
        """Return the single-wheel preset width in SVG units, before auto-sizing."""
        return _native.drawer_renderer_width(
            owner=self.drawer,
            chart_type="Natal",
            include_comparison=True,
        )
    def is_dual_wheel(self) -> bool:
        """Return False: this base layout has one wheel, not a natal/outer pair."""
        return False

    def get_width_without_comparison(self) -> float:
        """Return the preset SVG width without reserving house-comparison space."""
        # The initial-width hook belongs to the renderer, including user subclasses.
        return self.get_initial_width()

    def get_minimum_width(self, wheel_right: float) -> int:
        """Return the baseline minimum width to prevent compression."""
        return _native.drawer_renderer_minimum_width(
            owner=self.drawer,
            chart_type="Natal",
            wheel_right=wheel_right,
        )

    def get_comparison_point_label(self) -> str:
        """Label for the outer-wheel points in house comparison grids."""
        return ""

    def get_comparison_cusp_label(self) -> str:
        """Label for the outer-wheel cusps in cusp comparison grids."""
        return ""


    def render(self, template_dict: dict, *, include_classic_wheel: bool = True) -> None:
        """Execute all setup methods to populate the template dictionary.

        This is a Template Method that calls setup methods in a defined order.
        Subclasses override individual setup methods to customize behavior.

        Args:
            template_dict: Dictionary to populate with SVG template values.
            include_classic_wheel: Populate the classic wheel geometry when requested.
        """
        if include_classic_wheel:
            self.setup_wheel(template_dict)
        self.setup_aspects(template_dict)
        self.setup_info_sections(template_dict)
        self.setup_grids(template_dict)
        self.setup_house_comparison(template_dict)

    def setup_wheel(self, template_dict: dict) -> None:
        """Emit classic wheel geometry independently of the surrounding panels."""
        self.setup_circles(template_dict)
        return _native.drawer_render_wheel(drawer=self.drawer, fields=template_dict)

    def setup_house_comparison(self, template_dict: dict) -> None:
        """Configure house comparison. Default: no comparison grid."""
        return _native.drawer_empty_comparison(fields=template_dict)


    def setup_circles(self, template_dict: dict) -> None:
        """Configure circle elements. Override in subclasses."""
        return _native.drawer_setup_circles()

    def setup_aspects(self, template_dict: dict) -> None:
        """Configure aspect elements. Override in subclasses."""
        return _native.drawer_setup_aspects()

    def setup_info_sections(self, template_dict: dict) -> None:
        """Configure info sections. Override in subclasses."""
        return _native.drawer_setup_info_sections()

    def setup_grids(self, template_dict: dict) -> None:
        """Configure grid elements. Override in subclasses."""
        return _native.drawer_setup_grids()


class NatalChartRenderer(BaseChartRenderer):
    """Renderer for Natal (birth) charts.

    Single-wheel chart showing birth positions with triangular aspect grid.
    """

    def setup_circles(self, template_dict: dict) -> None:
        """Set up radix-style circles for single-wheel display."""
        return _native.drawer_render_circles(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_aspects(self, template_dict: dict) -> None:
        """Set up triangular aspect grid for single-chart aspects."""
        return _native.drawer_render_aspects(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_info_sections(self, template_dict: dict) -> None:
        """Set up location, birth info, and technical details."""
        return _native.drawer_render_info(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_grids(self, template_dict: dict) -> None:
        """Set up planet and house grids for single subject."""
        return _native.drawer_render_grids(
            drawer=self.drawer,
            fields=template_dict,
        )


class CompositeChartRenderer(BaseChartRenderer):
    """Renderer for Composite charts.

    Single-wheel chart showing midpoints between two subjects.
    """

    def setup_circles(self, template_dict: dict) -> None:
        """Set up radix-style circles."""
        return _native.drawer_render_circles(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_aspects(self, template_dict: dict) -> None:
        """Set up triangular aspect grid."""
        return _native.drawer_render_aspects(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_info_sections(self, template_dict: dict) -> None:
        """Set up info for both composite subjects."""
        return _native.drawer_render_info(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_grids(self, template_dict: dict) -> None:
        """Set up grids with combined subject name."""
        return _native.drawer_render_grids(
            drawer=self.drawer,
            fields=template_dict,
        )


class TransitChartRenderer(BaseChartRenderer):
    """Renderer for Transit charts.

    Dual-wheel chart showing natal (inner) vs transit (outer) positions.
    """

    def get_initial_width(self) -> float:
        """Return the transit preset SVG width for the selected aspect-grid style.

        Automatic content sizing may replace this width during rendering.
        """
        return _native.drawer_renderer_width(
            owner=self.drawer,
            chart_type="Transit",
            include_comparison=True,
        )
    def is_dual_wheel(self) -> bool:
        """Return True: the natal wheel is inside the transit or progressed wheel."""
        return True


    def get_minimum_width(self, wheel_right: float) -> int:
        """Return max(int(wheel_right), 450) SVG units for automatic sizing.

        ``wheel_right`` is the rightmost wheel edge in finite SVG units.
        Fractional coordinates truncate toward zero.
        """
        return _native.drawer_renderer_minimum_width(
            owner=self.drawer,
            chart_type="Transit",
            wheel_right=wheel_right,
        )

    def get_comparison_point_label(self) -> str:
        """Return the translated transit-point heading for the house-comparison grid."""
        return _native.drawer_comparison_point_label(owner=self.drawer)

    def get_comparison_cusp_label(self) -> str:
        """Return the translated outer-wheel cusp heading for house comparisons."""
        return _native.drawer_comparison_cusp_label(owner=self.drawer)


    def setup_circles(self, template_dict: dict) -> None:
        """Set up transit-style circles with outer ring."""
        return _native.drawer_render_circles(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_aspects(self, template_dict: dict) -> None:
        """Set up aspect list or grid for dual-wheel chart."""
        return _native.drawer_render_aspects(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_info_sections(self, template_dict: dict) -> None:
        """Set up natal and transit info sections."""
        return _native.drawer_render_info(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_grids(self, template_dict: dict) -> None:
        """Set up dual-wheel planet and house grids."""
        return _native.drawer_render_grids(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_house_comparison(self, template_dict: dict) -> None:
        """Set up single house comparison grid for Transit."""
        return _native.drawer_render_comparison(
            drawer=self.drawer,
            fields=template_dict,
        )


class ProgressionChartRenderer(TransitChartRenderer):
    """Renderer for Secondary Progression charts.

    Reuses the Transit dual-wheel layout (natal inner, progressed outer)
    via label hooks — no duplicated rendering logic.
    """


    def __init__(self, drawer: "ChartDrawer"):
        """Retain the configured natal/progressed drawer without generating SVG."""
        self.drawer = drawer


    def get_comparison_point_label(self) -> str:
        """Return the translated progressed-point heading instead of the transit label."""
        return _native.drawer_comparison_point_label(owner=self.drawer)


    def setup_info_sections(self, template_dict: dict) -> None:
        """Set up transit info, then relabel the second wheel as the progression."""
        return _native.drawer_render_info(
            drawer=self.drawer,
            fields=template_dict,
        )


class SynastryChartRenderer(BaseChartRenderer):
    """Renderer for Synastry charts.

    Dual-wheel chart comparing two birth charts.
    """
    def get_initial_width(self) -> float:
        """Return the initial synastry SVG width, reserving house-comparison space.

        The selected aspect-grid style determines the preset; auto-sizing may
        replace it once rendered content extents are known.
        """
        return _native.drawer_renderer_width(
            owner=self.drawer,
            chart_type="Synastry",
            include_comparison=True,
        )
    def is_dual_wheel(self) -> bool:
        """Return True: synastry compares inner and outer natal wheels."""
        return True
    def get_width_without_comparison(self) -> float:
        """Return the synastry preset SVG width without house-comparison columns."""
        return _native.drawer_renderer_width(
            owner=self.drawer,
            chart_type="Synastry",
            include_comparison=False,
        )


    def get_minimum_width(self, wheel_right: float) -> int:
        """Floor the SVG width at the wheel edge or half the synastry preset.

        ``wheel_right`` is finite SVG units and truncates toward zero. The
        returned integer prevents automatic sizing from compressing the wheel.
        """
        return _native.drawer_renderer_minimum_width(
            owner=self.drawer,
            chart_type="Synastry",
            wheel_right=wheel_right,
        )

    def get_comparison_point_label(self) -> str:
        """Return an empty heading: comparison grids already identify both subjects."""
        return ""

    def setup_circles(self, template_dict: dict) -> None:
        """Set up transit-style circles for dual-wheel display."""
        return _native.drawer_render_circles(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_aspects(self, template_dict: dict) -> None:
        """Set up aspect list or grid for synastry."""
        return _native.drawer_render_aspects(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_info_sections(self, template_dict: dict) -> None:
        """Set up info for both synastry subjects."""
        return _native.drawer_render_info(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_grids(self, template_dict: dict) -> None:
        """Set up dual-wheel grids for both subjects."""
        return _native.drawer_render_grids(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_house_comparison(self, template_dict: dict) -> None:
        """Set up dual house comparison grids for Synastry."""
        return _native.drawer_render_comparison(
            drawer=self.drawer,
            fields=template_dict,
        )


class SingleReturnChartRenderer(BaseChartRenderer):
    """Renderer for SingleReturnChart (Solar/Lunar Return without natal comparison).

    Single-wheel chart for the return moment only.
    """

    def setup_circles(self, template_dict: dict) -> None:
        """Set up radix-style circles."""
        return _native.drawer_render_circles(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_aspects(self, template_dict: dict) -> None:
        """Set up triangular aspect grid."""
        return _native.drawer_render_aspects(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_info_sections(self, template_dict: dict) -> None:
        """Set up return info section."""
        return _native.drawer_render_info(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_grids(self, template_dict: dict) -> None:
        """Set up grids for single return chart."""
        return _native.drawer_render_grids(
            drawer=self.drawer,
            fields=template_dict,
        )


class DualReturnChartRenderer(BaseChartRenderer):
    """Renderer for DualReturnChart.

    Dual-wheel chart showing natal (inner) vs return (outer) positions.
    """
    def get_initial_width(self) -> float:
        """Return the dual-return preset SVG width, including house comparisons.

        The selected aspect-grid style determines this pre-auto-sizing width.
        """
        return _native.drawer_renderer_width(
            owner=self.drawer,
            chart_type="DualReturnChart",
            include_comparison=True,
        )
    def is_dual_wheel(self) -> bool:
        """Return True: the natal wheel is inside the planetary-return wheel."""
        return True
    def get_width_without_comparison(self) -> float:
        """Return the dual-return preset SVG width without house-comparison columns."""
        return _native.drawer_renderer_width(
            owner=self.drawer,
            chart_type="DualReturnChart",
            include_comparison=False,
        )


    def get_minimum_width(self, wheel_right: float) -> int:
        """Floor the SVG width at the wheel edge or half the ultra-wide preset.

        ``wheel_right`` is finite SVG units and truncates toward zero. The
        returned integer is the minimum used by content auto-sizing.
        """
        return _native.drawer_renderer_minimum_width(
            owner=self.drawer,
            chart_type="DualReturnChart",
            wheel_right=wheel_right,
        )

    def get_comparison_point_label(self) -> str:
        """Return an empty heading for the natal/return house-comparison grid."""
        return ""

    def setup_circles(self, template_dict: dict) -> None:
        """Set up transit-style circles for dual-wheel display."""
        return _native.drawer_render_circles(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_aspects(self, template_dict: dict) -> None:
        """Set up aspect list or grid for return chart."""
        return _native.drawer_render_aspects(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_info_sections(self, template_dict: dict) -> None:
        """Set up natal and return info sections."""
        return _native.drawer_render_info(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_grids(self, template_dict: dict) -> None:
        """Set up dual-wheel grids for natal and return."""
        return _native.drawer_render_grids(
            drawer=self.drawer,
            fields=template_dict,
        )

    def setup_house_comparison(self, template_dict: dict) -> None:
        """Set up dual house comparison grids for DualReturnChart."""
        return _native.drawer_render_comparison(
            drawer=self.drawer,
            fields=template_dict,
        )


CHART_RENDERERS: dict[str, type[BaseChartRenderer]] = {
    "Natal": NatalChartRenderer, "Composite": CompositeChartRenderer,
    "Transit": TransitChartRenderer, "Synastry": SynastryChartRenderer,
    "SingleReturnChart": SingleReturnChartRenderer,
    "DualReturnChart": DualReturnChartRenderer, "Progression": ProgressionChartRenderer,
}

def get_chart_renderer(chart_type: str, drawer: "ChartDrawer") -> BaseChartRenderer:
    """Factory function to create the appropriate renderer for a chart type.

    Args:
        chart_type: The type of chart (e.g., "Natal", "Transit").
        drawer: The ChartDrawer instance to render for.

    Returns:
        An instance of the appropriate renderer class.

    Raises:
        ValueError: If chart_type is not recognized.
    """
    return _native.drawer_renderer_class(
        chart_type=chart_type,
        registry=CHART_RENDERERS,
    )(drawer)


class ChartDrawer:
    """
    ChartDrawer generates astrological chart visualizations as SVG files from pre-computed chart data.

    This class is designed for pure visualization and requires chart data to be pre-computed using
    ChartDataFactory. This separation ensures clean architecture where ChartDataFactory handles
    all calculations (aspects, element/quality distributions, subjects) while ChartDrawer focuses
    solely on rendering SVG visualizations.

    Architecture Overview:
    ----------------------
    The class is organized into several logical sections:

    1. **Configuration (Dataclasses)**: Configuration for dimensions, radii, and
       positions is managed through dataclasses defined at module level;
       VerticalOffsetsConfig is mutable:
       - ChartDimensionsConfig: SVG canvas dimensions
       - CircleRadiiConfig: Concentric circle radii for the wheel
       - VerticalOffsetsConfig: Vertical positioning of chart elements
       - GridPositionsConfig: Horizontal grid positions

    2. **Initialization**: The __init__ method is organized into discrete steps, each
       delegated to a helper method for clarity:
       - _store_basic_configuration(): Store constructor parameters
       - _extract_chart_data(): Parse ChartDataModel
       - _load_language_settings(): Initialize translations
       - _configure_active_celestial_points(): Set up active planets
       - _configure_dimensions_and_geometry(): Set width, height, radii
       - _extract_element_quality_distributions(): Store element/quality data

    3. **Template Generation**: The _create_template_dictionary() method assembles all
       chart data into a dictionary that is substituted into XML templates. Chart-type
       specific rendering is delegated to the renderer selected by the registry.

    4. **SVG Output**: Multiple output methods support different use cases:
       - generate_svg_string() / save_svg(): Full chart with all elements
       - generate_wheel_only_svg_string() / save_wheel_only_svg_file(): Just the wheel
       - generate_aspect_grid_only_svg_string() / save_aspect_grid_only_svg_file(): Just aspects

    Supported Chart Types:
    ----------------------
    - **Natal**: Single-wheel birth chart with triangular aspect grid
    - **Composite**: Single-wheel midpoint chart of two subjects
    - **Transit**: Dual-wheel with natal (inner) and transit (outer) positions
    - **Synastry**: Dual-wheel comparing two birth charts
    - **SingleReturnChart**: Single-wheel Solar/Lunar return chart
    - **DualReturnChart**: Dual-wheel with natal and return positions

    NOTE:
        The generated SVG files are optimized for web use, opening in browsers. If you want to
        use them in other applications, you might need to adjust the SVG settings or styles.

    Args:
        chart_data (ChartDataModel):
            Pre-computed chart data from ChartDataFactory containing all subjects, aspects,
            element/quality distributions, and other analytical data. This is the ONLY source
            of chart information - no calculations are performed by ChartDrawer.
        theme (KerykeionChartTheme, optional):
            CSS theme for the chart. Available: 'classic' (the light rainbow
            theme), 'dark', 'black-and-white'. If None, no styles are applied and
            the drawing takes its colours from the document that hosts it.
            Defaults to 'classic'.
        double_chart_aspect_grid_type (Literal['list', 'table'], optional):
            Specifies rendering style for double-chart aspect grids. Defaults to 'list'.
        chart_language (KerykeionChartLanguage, optional):
            Language code for chart labels. Defaults to 'EN'.
        language_pack (dict | None, optional):
            Additional translations. For one of the bundled languages the pack
            is merged over that language's defaults (partial packs override
            individual labels). For a NEW language code the pack itself is the
            language: it must be complete (clone the EN block and edit), or
            model validation fails listing the missing fields.
        external_view (bool, optional):
            For Natal charts only: place planets outside the zodiac ring
            (classic style only). Defaults to False.
        transparent_background (bool, optional):
            Whether to use a transparent background instead of the theme color.
            Defaults to False.
        colors_settings (dict, optional):
            Custom color settings. Defaults to DEFAULT_CHART_COLORS.
        celestial_points_settings (Sequence, optional):
            Custom celestial point settings. Defaults to DEFAULT_CELESTIAL_POINTS_SETTINGS.
        aspects_settings (Sequence, optional):
            Custom aspect settings. Defaults to DEFAULT_CHART_ASPECTS_SETTINGS.
        custom_title (str | None, optional):
            Override the auto-generated chart title.
        show_house_position_comparison (bool, optional):
            Show house comparison grid for supported chart types. Defaults to True.
        show_cusp_position_comparison (bool, optional):
            Show cusp comparison grid. Defaults to False.
        auto_size (bool, optional):
            Automatically adjust dimensions to fit content. Defaults to True.
        padding (int, optional):
            Padding in pixels around chart elements. Defaults to 20.
        show_degree_indicators (bool, optional):
            Show degree indicators on planets (classic style only). Defaults to True.
        show_aspect_icons (bool, optional):
            Show aspect icons on aspect lines (classic style only). Defaults to True.
        style (KerykeionChartStyle, optional):
            Chart wheel style — 'modern' (concentric rings) or 'classic'
            (traditional circles). Defaults to 'modern'.

    Public Methods:
        generate_svg_string(minify=False, remove_css_variables=False) -> str:
            Render the full chart SVG as a string without writing to disk.

        save_svg(output_path=None, filename=None, minify=False, remove_css_variables=False) -> None:
            Generate and write the full chart SVG file to the specified path.
            If output_path is None, saves to the user's home directory.
            If filename is None, uses default pattern:
            '{subject.name} - {chart_type} Chart - {Modern|Classic}.svg'.

        generate_wheel_only_svg_string(minify=False, remove_css_variables=False) -> str:
            Render only the chart wheel (no aspect grid) as an SVG string.

        save_wheel_only_svg_file(output_path=None, filename=None, ...) -> None:
            Generate and write the wheel-only SVG file to the specified path.

        generate_aspect_grid_only_svg_string(minify=False, remove_css_variables=False) -> str:
            Render only the aspect grid as an SVG string.

        save_aspect_grid_only_svg_file(output_path=None, filename=None, ...) -> None:
            Generate and write the aspect-grid-only SVG file to the specified path.

    Example:
        >>> from kerykeion.astrological_subject.factory import AstrologicalSubjectFactory
        >>> from kerykeion.chart_data.factory import ChartDataFactory
        >>> from kerykeion.charts.drawer import ChartDrawer
        >>>
        >>> # Step 1: Create subject
        >>> subject = AstrologicalSubjectFactory.from_birth_data(
        ...     "John", 1990, 1, 1, 12, 0, "London", "GB"
        ... )
        >>>
        >>> # Step 2: Pre-compute chart data
        >>> chart_data = ChartDataFactory.create_natal_chart_data(subject)
        >>>
        >>> # Step 3: Create visualization
        >>> chart_drawer = ChartDrawer(chart_data=chart_data, theme="classic")
        >>> chart_drawer.save_svg()  # Saves to home directory with default filename
        >>>
        >>> # Or specify custom path and filename:
        >>> chart_drawer.save_svg("/path/to/output/directory", "my_custom_chart")
    """


    first_obj: FirstSubjectType
    second_obj: SecondSubjectType
    chart_type: ChartType
    theme: Union[KerykeionChartTheme, None]
    double_chart_aspect_grid_type: Literal['list', 'table']
    chart_language: KerykeionChartLanguage
    active_points: List[Union[AstrologicalPoint, str]]
    active_aspects: List[ActiveAspect]
    transparent_background: bool
    external_view: bool
    show_house_position_comparison: bool
    custom_title: Union[str, None]
    fire: float
    earth: float
    air: float
    water: float
    first_circle_radius: float
    second_circle_radius: float
    third_circle_radius: float
    width: Union[float, int]
    language_settings: dict
    chart_colors_settings: dict
    planets_settings: list[dict[Any, Any]]
    aspects_settings: list[dict[Any, Any]]
    available_planets_setting: List[dict[Any, Any]]
    all_available_planets_setting: List[dict[Any, Any]]
    height: float
    location: str
    geolat: float
    geolon: float
    template: str

    def __init__(
        self,
        chart_data: "ChartDataModel",
        *,
        theme: Union[KerykeionChartTheme, None] = "classic",
        double_chart_aspect_grid_type: Literal["list", "table"] = "list",
        chart_language: KerykeionChartLanguage = "EN",
        language_pack: Optional[Mapping[str, Any]] = None,
        external_view: bool = False,
        transparent_background: bool = False,
        colors_settings: dict = DEFAULT_CHART_COLORS,
        celestial_points_settings: Sequence[_CelestialPointSetting] = DEFAULT_CELESTIAL_POINTS_SETTINGS,
        aspects_settings: Sequence[_ChartAspectSetting] = DEFAULT_CHART_ASPECTS_SETTINGS,
        custom_title: Union[str, None] = None,
        show_house_position_comparison: bool = True,
        show_cusp_position_comparison: bool = False,
        auto_size: bool = True,
        padding: int = 20,
        show_degree_indicators: bool = True,
        show_aspect_icons: bool = True,
        style: "KerykeionChartStyle" = "modern",
        show_zodiac_background_ring: bool = True,
        glyph_size: "KerykeionGlyphSize" = "medium",
        show_diurnality: bool = True,
        show_motion_state: bool = False,
        show_out_of_bounds: bool = False,
        show_aspect_movement: bool = False,
        show_relationship_score: bool = False,
        show_ayanamsa_value: bool = False,
        show_polar_fallback_note: bool = False,
        show_ephemeris_notes: bool = False,
    ):
        """
        Initialize the chart visualizer with pre-computed chart data.

        This constructor orchestrates the setup of all chart components through
        a series of well-defined initialization steps. Each step is delegated
        to a private helper method for clarity and maintainability.

        Args:
            chart_data (ChartDataModel):
                Pre-computed chart data from ChartDataFactory containing all subjects,
                aspects, element/quality distributions, and other analytical data.
            theme (KerykeionChartTheme or None, optional):
                CSS theme to apply; None for default styling. Defaults to 'classic'.
            double_chart_aspect_grid_type (Literal['list','table'], optional):
                Layout style for double-chart aspect grids. Defaults to 'list'.
            chart_language (KerykeionChartLanguage, optional):
                Language code for chart labels (e.g., 'EN', 'IT'). Defaults to 'EN'.
            language_pack (dict | None, optional):
                Additional translations. For one of the bundled languages the
                pack is merged over that language's defaults (partial packs
                override individual labels). For a NEW language code the pack
                itself is the language: it must be complete (clone the EN
                block and edit), or model validation fails listing the
                missing fields.
            external_view (bool, optional):
                Whether to use external visualization (planets on outer ring) for
                single-subject charts. Only applies to Natal charts, and only in
                the classic style — the modern style ignores it and warns.
                Defaults to False.
            transparent_background (bool, optional):
                Whether to use a transparent background instead of the theme color.
                Defaults to False.
            colors_settings (dict, optional):
                Custom color settings for chart elements. Defaults to DEFAULT_CHART_COLORS.
            celestial_points_settings (Sequence, optional):
                Custom celestial point settings. Defaults to DEFAULT_CELESTIAL_POINTS_SETTINGS.
            aspects_settings (Sequence, optional):
                Custom aspect settings. Defaults to DEFAULT_CHART_ASPECTS_SETTINGS.
            custom_title (str or None, optional):
                Custom title for the chart. If None, uses default based on chart type.
            show_house_position_comparison (bool, optional):
                Whether to render the house position comparison grid (when supported).
                Defaults to True. Set to False to hide and reclaim horizontal space.
            show_cusp_position_comparison (bool, optional):
                Whether to render the cusp position comparison grid alongside the house
                comparison. Defaults to False.
            auto_size (bool, optional):
                Whether to automatically adjust chart dimensions based on content.
                Defaults to True.
            padding (int, optional):
                Padding in pixels around chart elements. Defaults to 20.
            show_degree_indicators (bool, optional):
                Whether to show degree indicators on planets (classic style only).
                Defaults to True.
            show_aspect_icons (bool, optional):
                Whether to show aspect icons on aspect lines (classic style only).
                Defaults to True.
            style (KerykeionChartStyle, optional):
                Default chart wheel style — "modern" (concentric rings) or "classic"
                (traditional circles).  This default is used by generate_svg_string(),
                save_svg(), generate_wheel_only_svg_string(), and save_wheel_only_svg_file()
                unless overridden with an explicit ``style=`` argument at render time.
                Defaults to "modern".
            show_zodiac_background_ring (bool, optional):
                Default for whether to draw colored zodiac wedges (modern style only).
                Can be overridden at render time.  Defaults to True.
            glyph_size (KerykeionGlyphSize, optional):
                Default size of the planet cluster on the modern wheel — "small"
                (the medium cluster at 90%), "medium", or "large" (the planet
                glyph at the classic style's own size, in the default
                configuration: zodiac background ring active, per-glyph optical
                map applied). Modern style only; the classic wheel ignores it.
                Can be overridden at render time. Defaults to "medium".
            show_diurnality (bool, optional):
                Whether to print the chart's diurnality (whether the Sun stood
                above or below the horizon) in the bottom-left info panel.
                Set to False to omit the line; the panel then keeps exactly the
                spacing it had before the line existed. Defaults to True.
            show_motion_state (bool, optional):
                Mark planets at a station on the wheel — "SR" where the
                retrograde phase opens, "SD" where it closes. Defaults to False.
            show_out_of_bounds (bool, optional):
                Badge out-of-bounds planets in the point tables. The badge
                appears only in a table that has at least one such planet.
                Defaults to False.
            show_aspect_movement (bool, optional):
                Dash the aspect lines that are separating, leaving applying
                aspects solid. Defaults to False.
            show_relationship_score (bool, optional):
                Print the synastry relationship score in the info panel. The
                line needs a score on the chart data, which
                ``create_synastry_chart_data`` computes unless asked not to.
                Defaults to False.
            show_ayanamsa_value (bool, optional):
                Append the ayanamsa offset in degrees to the zodiac line of a
                sidereal chart. Defaults to False.
            show_polar_fallback_note (bool, optional):
                Mark the domification line when the requested house system
                could not be used at this latitude and another one stood in
                for it. Defaults to False.

            show_ephemeris_notes (bool, optional):
                Append a footer identifying unavailable points and positions whose
                provenance explicitly says approximate, for each subject. Applies
                to full, wheel-only and grid-only exports. No calculations or
                ephemeris requests are made to produce these notes. Defaults to False.

            Every option in this last group is off by default: each one adds
            marks a reader has not asked for, and a chart that gains them
            without being asked is a chart whose look changed under its owner.

        Raises:
            KerykeionException: If ``theme`` is not a valid KerykeionChartTheme
                (and not None), if ``chart_language`` is not a valid
                KerykeionChartLanguage (unless a ``language_pack`` supplies the
                custom language), or if ``double_chart_aspect_grid_type`` is
                not 'list' or 'table'.
        """
        _native.drawer_typed_initialize(
            drawer=self,
            chart_data=chart_data,
            registry=CHART_RENDERERS,
            builtin_types=(NatalChartRenderer, CompositeChartRenderer, TransitChartRenderer,
                           SynastryChartRenderer, SingleReturnChartRenderer,
                           DualReturnChartRenderer, ProgressionChartRenderer),
            values={
                "theme": theme,
                "double_chart_aspect_grid_type": double_chart_aspect_grid_type,
                "chart_language": chart_language,
                "language_pack": language_pack,
                "external_view": external_view,
                "transparent_background": transparent_background,
                "colors_settings": colors_settings,
                "celestial_points_settings": celestial_points_settings,
                "aspects_settings": aspects_settings,
                "custom_title": custom_title,
                "show_house_position_comparison": show_house_position_comparison,
                "show_cusp_position_comparison": show_cusp_position_comparison,
                "auto_size": auto_size,
                "padding": padding,
                "show_degree_indicators": show_degree_indicators,
                "show_aspect_icons": show_aspect_icons,
                "style": style,
                "show_zodiac_background_ring": show_zodiac_background_ring,
                "glyph_size": glyph_size,
                "show_diurnality": show_diurnality,
                "show_motion_state": show_motion_state,
                "show_out_of_bounds": show_out_of_bounds,
                "show_aspect_movement": show_aspect_movement,
                "show_relationship_score": show_relationship_score,
                "show_ayanamsa_value": show_ayanamsa_value,
                "show_polar_fallback_note": show_polar_fallback_note,
                "show_ephemeris_notes": show_ephemeris_notes,
            },
        )

    def set_up_theme(self, theme: Union[KerykeionChartTheme, None] = None) -> None:
        """
        Load and apply a CSS theme for the chart visualization.

        Args:
            theme (KerykeionChartTheme or None): Name of the theme to apply. If None, no CSS is applied.
        """
        self.color_style_tag = _native.drawer_typed_theme(state=self._state, theme=theme)


    def generate_svg_string(
        self,
        minify: bool = False,
        remove_css_variables=False,
        *,
        custom_title: Union[str, None] = None,
        style: "Union[KerykeionChartStyle, object]" = _native.DRAWER_UNSET,
        show_zodiac_background_ring: "Union[bool, object]" = _native.DRAWER_UNSET,
        glyph_size: "Union[KerykeionGlyphSize, object]" = _native.DRAWER_UNSET,
    ) -> str:
        """
        Render the full chart SVG as a string.

        Reads the XML template, substitutes variables, and optionally inlines CSS
        variables and minifies the output.

        Args:
            minify (bool): Remove whitespace and quotes for compactness.
            remove_css_variables (bool): Embed CSS variable definitions.
            custom_title (str or None): Optional override for the SVG title.
            style (KerykeionChartStyle): Chart wheel style — "classic" or "modern".
                If not provided, uses the default set in the constructor.
            show_zodiac_background_ring (bool): Draw colored zodiac wedges (modern only).
                If not provided, uses the default set in the constructor.
            glyph_size (KerykeionGlyphSize): Planet-cluster size (modern only) —
                "small", "medium" or "large". If not provided, uses the default
                set in the constructor.

        Returns:
        """
        return _native.drawer_typed_generate(
            inputs=self,
            variant="full",
            minify=minify,
            remove_css_variables=remove_css_variables,
            custom_title=custom_title,
            style=style,
            ring=show_zodiac_background_ring,
            glyph=glyph_size,
        )

    def save_svg(
        self,
        output_path: Union[str, Path, None] = None,
        filename: Union[str, None] = None,
        minify: bool = False,
        remove_css_variables=False,
        *,
        custom_title: Union[str, None] = None,
        style: "Union[KerykeionChartStyle, object]" = _native.DRAWER_UNSET,
        show_zodiac_background_ring: "Union[bool, object]" = _native.DRAWER_UNSET,
        glyph_size: "Union[KerykeionGlyphSize, object]" = _native.DRAWER_UNSET,
    ):
        """
        Generate and save the full chart SVG to disk.

        Calls generate_svg_string to render the SVG, then writes a file named
        "{subject.name} - {chart_type} Chart - Modern.svg" (or "... - Classic.svg"
        when the effective style is "classic") in the specified output directory.

        Args:
            output_path (str, Path, or None): Directory path where the SVG file will be saved.
                If None, defaults to the user's home directory.
            filename (str or None): Custom filename for the SVG file (without extension).
                If None, uses the default pattern:
                "{subject.name} - {chart_type} Chart - {Modern|Classic}".
            minify (bool): Pass-through to generate_svg_string for compact output.
            remove_css_variables (bool): Pass-through to generate_svg_string to embed CSS variables.
            custom_title (str or None): Optional override for the SVG title.
            style (KerykeionChartStyle): Chart wheel style — "classic" or "modern".
                If not provided, uses the default set in the constructor.
            show_zodiac_background_ring (bool): Draw colored zodiac wedges (modern only).
                If not provided, uses the default set in the constructor.
            glyph_size (KerykeionGlyphSize): Planet-cluster size (modern only) —
                "small", "medium" or "large". If not provided, uses the default
                set in the constructor.

        Returns:
            None
        """
        rendered = _native.drawer_typed_save(
            inputs=self,
            variant="full",
            output_path=output_path,
            filename=filename,
            minify=minify,
            remove_css_variables=remove_css_variables,
            custom_title=custom_title,
            style=style,
            ring=show_zodiac_background_ring,
            glyph=glyph_size,
        )
        self.template = rendered.svg
        return rendered.write()

    def generate_wheel_only_svg_string(
        self,
        minify: bool = False,
        remove_css_variables=False,
        *,
        style: "Union[KerykeionChartStyle, object]" = _native.DRAWER_UNSET,
        show_zodiac_background_ring: "Union[bool, object]" = _native.DRAWER_UNSET,
        glyph_size: "Union[KerykeionGlyphSize, object]" = _native.DRAWER_UNSET,
    ):
        """
        Render the wheel-only chart SVG as a string.

        Reads the wheel-only XML template, substitutes chart data, and applies optional
        CSS inlining and minification.

        Args:
            minify (bool): Remove whitespace and quotes for compactness.
            remove_css_variables (bool): Embed CSS variable definitions.
            style (KerykeionChartStyle): Chart wheel style — "classic" or "modern".
                If not provided, uses the default set in the constructor.
            show_zodiac_background_ring (bool): Draw colored zodiac wedges (modern only).
                If not provided, uses the default set in the constructor.
            glyph_size (KerykeionGlyphSize): Planet-cluster size (modern only) —
                "small", "medium" or "large". If not provided, uses the default
                set in the constructor.

        Returns:
            str: SVG markup for the chart wheel only.
        """
        return _native.drawer_typed_generate(
            inputs=self,
            variant="wheel",
            minify=minify,
            remove_css_variables=remove_css_variables,
            custom_title=None,
            style=style,
            ring=show_zodiac_background_ring,
            glyph=glyph_size,
        )

    def save_wheel_only_svg_file(
        self,
        output_path: Union[str, Path, None] = None,
        filename: Union[str, None] = None,
        minify: bool = False,
        remove_css_variables=False,
        *,
        style: "Union[KerykeionChartStyle, object]" = _native.DRAWER_UNSET,
        show_zodiac_background_ring: "Union[bool, object]" = _native.DRAWER_UNSET,
        glyph_size: "Union[KerykeionGlyphSize, object]" = _native.DRAWER_UNSET,
    ):
        """
        Generate and save wheel-only chart SVG to disk.

        Calls generate_wheel_only_svg_string and writes a file named
        "{subject.name} - {chart_type} Chart - Modern Wheel Only.svg" (or
        "... - Classic Wheel Only.svg" when the effective style is "classic")
        in the specified output directory.

        Args:
            output_path (str, Path, or None): Directory path where the SVG file will be saved.
                If None, defaults to the user's home directory.
            filename (str or None): Custom filename for the SVG file (without extension).
                If None, uses the default pattern:
                "{subject.name} - {chart_type} Chart - {Modern|Classic} Wheel Only".
            minify (bool): Pass-through to generate_wheel_only_svg_string for compact output.
            remove_css_variables (bool): Pass-through to generate_wheel_only_svg_string to embed CSS variables.
            style (KerykeionChartStyle): Chart wheel style — "classic" or "modern".
                If not provided, uses the default set in the constructor.
            show_zodiac_background_ring (bool): Draw colored zodiac wedges (modern only).
                If not provided, uses the default set in the constructor.
            glyph_size (KerykeionGlyphSize): Planet-cluster size (modern only) —
                "small", "medium" or "large". If not provided, uses the default
                set in the constructor.

        Returns:
            None
        """
        rendered = _native.drawer_typed_save(
            inputs=self,
            variant="wheel",
            output_path=output_path,
            filename=filename,
            minify=minify,
            remove_css_variables=remove_css_variables,
            custom_title=None,
            style=style,
            ring=show_zodiac_background_ring,
            glyph=glyph_size,
        )
        return rendered.write()

    def generate_aspect_grid_only_svg_string(self, minify: bool = False, remove_css_variables=False):
        """
        Render the aspect-grid-only chart SVG as a string.

        Reads the aspect-grid XML template, generates the aspect grid based on chart type,
        and applies optional CSS inlining and minification.

        Args:
            minify (bool): Remove whitespace and quotes for compactness.
            remove_css_variables (bool): Embed CSS variable definitions.

        Returns:
            str: SVG markup for the aspect grid only.
        """
        return _native.drawer_typed_generate(
            inputs=self,
            variant="grid",
            minify=minify,
            remove_css_variables=remove_css_variables,
            custom_title=None,
            style=None,
            ring=None,
            glyph=None,
        )

    def save_aspect_grid_only_svg_file(
        self,
        output_path: Union[str, Path, None] = None,
        filename: Union[str, None] = None,
        minify: bool = False,
        remove_css_variables=False,
    ):
        """
        Generate and save aspect-grid-only chart SVG to disk.

        Calls generate_aspect_grid_only_svg_string and writes a file named
        "{subject.name} - {chart_type} Chart - Aspect Grid Only.svg" in the specified output directory.

        Args:
            output_path (str, Path, or None): Directory path where the SVG file will be saved.
                If None, defaults to the user's home directory.
            filename (str or None): Custom filename for the SVG file (without extension).
                If None, uses the default pattern: "{subject.name} - {chart_type} Chart - Aspect Grid Only".
            minify (bool): Pass-through to generate_aspect_grid_only_svg_string for compact output.
            remove_css_variables (bool): Pass-through to generate_aspect_grid_only_svg_string to embed CSS variables.

        Returns:
            None
        """
        rendered = _native.drawer_typed_save(
            inputs=self,
            variant="grid",
            output_path=output_path,
            filename=filename,
            minify=minify,
            remove_css_variables=remove_css_variables,
            custom_title=None,
            style=None,
            ring=None,
            glyph=None,
        )
        return rendered.write()
