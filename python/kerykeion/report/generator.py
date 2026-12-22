"""Human-readable ASCII report generation for astrological data.

Entry point: ``ReportGenerator`` (``generate_report`` / ``print_report``).
See https://www.kerykeion.net/python-library/docs/v6/report for covered inputs.
"""

from __future__ import annotations

from typing import Literal, Mapping, Optional, Sequence, Union

from simple_ascii_tables import AsciiTable as AsciiTable

from kerykeion import _native
from kerykeion.fixed_stars.catalog import FixedStarCatalog as FixedStarCatalog
from kerykeion.schemas.models import (
    AngularityModel,
    AstrologicalSubjectModel,
    ChartDataModel,
    CompositeSubjectModel,
    DominantScoreModel,
    DominantsModel,
    DualChartDataModel,
    FirdariaModel,
    HoraryIndicatorsModel,
    KerykeionPointModel,
    MoonPhaseOverviewModel,
    MutualReceptionModel,
    MutualReceptionsModel,
    PlanetReturnModel,
    PointInHouseModel,
    ProfectionsModel,
    RelationshipScoreModel as RelationshipScoreModel,
    SingleChartDataModel,
    StelliumModel,
    ZRPeriodModel,
    ZodiacalReleasingModel,
)
from kerykeion.settings.config_constants import (
    AXIAL_POINTS,
    LUNAR_NODES,
    MAIN_PLANETS,
)
from kerykeion.settings.config_constants import (
    return_label_keys as return_label_keys,
)
from kerykeion.settings.config_constants import (
    subject_states_a_diurnality as subject_states_a_diurnality,
)
from kerykeion.utilities.core import (
    format_absolute_degrees as format_absolute_degrees,
)
from kerykeion.utilities.core import (
    format_degrees_below_bound as format_degrees_below_bound,
)
from kerykeion.utilities.core import format_iso_display as format_iso_display
from kerykeion.utilities.core import (
    format_timedelta_hhmm as format_timedelta_hhmm,
)
from kerykeion.utilities.core import (
    get_available_astrological_points_list as get_available_astrological_points_list,
)
from kerykeion.utilities.core import get_houses_list as get_houses_list
from kerykeion.utilities.core import (
    strip_illegal_control_chars as strip_illegal_control_chars,
)

# Keys match the ``AspectName`` literal values in kerykeion.schemas.literals.
ASPECT_SYMBOLS = {
    "conjunction": "☌",
    "opposition": "☍",
    "trine": "△",
    "square": "□",
    "sextile": "⚹",
    "quincunx": "⚻",
    "semi-sextile": "⚺",
    "semi-square": "∠",
    "sesquiquadrate": "⚼",
    "quintile": "Q",
    "biquintile": "bQ",
    "parallel": "∥",
    "contra-parallel": "⋕",
}

MOVEMENT_SYMBOLS = {
    "Applying": "→",
    "Separating": "←",
    "Static": "=",
}


SubjectLike = Union[AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel]
LiteralReportKind = Literal[
    "subject",
    "single_chart",
    "dual_chart",
    "moon_phase_overview",
    "profections",
    "firdaria",
    "horary_indicators",
    "mutual_receptions",
    "dominants",
    "zodiacal_releasing",
]

# The horary model carries stable keys, not prose. These labels restate the
# FACT each key stands for and nothing else — the doctrinal reading travels
# in the model's own ``status`` field, so no tradition is asserted here.
HORARY_CONSIDERATION_LABELS = {
    "asc_early_degree": "Ascendant below 3°",
    "asc_late_degree": "Ascendant at or past 27°",
    "asc_judgeable": "Ascendant in the judgeable degrees",
    "moon_void": "Moon void of course",
    "moon_not_void": "Moon not void of course",
    "saturn_in_first": "Saturn in the 1st house",
    "saturn_in_seventh": "Saturn in the 7th house",
}


class ReportGenerator:
    """
    Generate textual reports for astrological data models with a structure that mirrors the
    chart-specific dispatch logic used in :class:`~kerykeion.charts.drawer.ChartDrawer`.

    The generator accepts any of the chart data models handled by ``ChartDrawer`` as well as
    raw ``AstrologicalSubjectModel`` instances. The ``print_report`` method automatically
    selects the appropriate layout and sections depending on the underlying chart type.
    """

    def __init__(
        self,
        model: Union[
            ChartDataModel,
            AstrologicalSubjectModel,
            MoonPhaseOverviewModel,
            ProfectionsModel,
            FirdariaModel,
            HoraryIndicatorsModel,
            MutualReceptionsModel,
            DominantsModel,
            ZodiacalReleasingModel,
        ],
        *,
        include_aspects: bool = True,
        max_aspects: Optional[int] = None,
    ) -> None:
        """Bind a supported public model and its report presentation options.

        model selects the report family listed on the class. include_aspects
        defaults to True; max_aspects=None keeps every reportable aspect, while
        a supplied count limits presentation rather than recalculating positions.
        Construction generates no report text; use generate_report or print_report.
        """
        self.__dict__.update(_native.report_initialize(
            model=model, include_aspects=include_aspects, max_aspects=max_aspects,
        ))

    def generate_report(
        self,
        *,
        include_aspects: Optional[bool] = None,
        max_aspects: Optional[int] = None,
    ) -> str:
        """
        Build the report content without printing it.

        Args:
            include_aspects: Override the default setting for including the aspects section.
            max_aspects: Override the default limit for the number of aspects displayed.
        """
        return _native.report_generate(
            state=self._state, model=self.model, chart_type=self.chart_type,
            include_aspects=include_aspects, max_aspects=max_aspects,
            aspect_symbols=ASPECT_SYMBOLS, movement_symbols=MOVEMENT_SYMBOLS,
            horary_labels=HORARY_CONSIDERATION_LABELS,
        )

    def print_report(
        self,
        *,
        include_aspects: Optional[bool] = None,
        max_aspects: Optional[int] = None,
    ) -> None:
        """
        Print the generated report to stdout.
        """
        return _native.report_print(
            state=self._state, model=self.model, chart_type=self.chart_type,
            include_aspects=include_aspects, max_aspects=max_aspects,
            aspect_symbols=ASPECT_SYMBOLS, movement_symbols=MOVEMENT_SYMBOLS,
            horary_labels=HORARY_CONSIDERATION_LABELS,
        )
