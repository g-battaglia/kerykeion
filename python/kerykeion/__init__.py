"""Kerykeion 7 Python library with a native PyO3 kernel.

The public namespace mirrors the pinned 6.1.1 factories, chart/report entry points,
canonical mutable models, settings and predictive constants in their original
order. Native LibEphemeris is the only included engine. Unsupported engine
requests fail without switching engines.
No Python astronomy engine is used as fallback. The version identifies this build.
"""

from . import _native as _native

__version__ = _native.KERYKEION_VERSION

# =============================================================================
# CORE FACTORIES
# =============================================================================
from .astrological_subject import AstrologicalSubjectFactory
from .composite_subject import CompositeSubjectFactory
from .planetary_returns import PlanetaryReturnFactory
from .chart_data import ChartDataFactory
from .ephemeris_data import EphemerisDataFactory
from .transits import TransitsTimeRangeFactory
from .moon_phase_details import MoonPhaseDetailsFactory
from .sun_times import SunTimesFactory
from .planetary_hours import PlanetaryHoursFactory
from .void_of_course_moon import VoidOfCourseMoonFactory

# =============================================================================
# STANDALONE FACTORIES
# =============================================================================
from .planetary_phenomena import PlanetaryPhenomenaFactory
from .eclipses import (
    EclipseFactory,
    EclipseSearchResultModel,
    LunarEclipseModel,
    SolarEclipseModel,
)
from .lunations import LunationFinderFactory, LunationModel, LunationsCollectionModel
from .retrograde_stations import (
    RetrogradeStationFactory,
    StationModel,
    RetrogradePeriodModel,
    RetrogradePeriodsCollectionModel,
    RetrogradeStationsCollectionModel,
)
from .sign_ingresses import (
    SignIngressFactory,
    IngressModel,
    SignPeriodModel,
    SignPeriodsCollectionModel,
    SignIngressesCollectionModel,
)
from .longitude_events import (
    LongitudeArc,
    LongitudeAspect,
    LongitudeCrossing,
    LongitudeEventsFactory,
    LongitudeEventsModel,
)
from .mundane_aspects import (
    MundaneAspectFactory,
    MundaneAspectModel,
    MundaneAspectsCollectionModel,
)
from .planetary_nodes import PlanetaryNodesFactory, PlanetaryNodeModel, PlanetaryNodesCollectionModel
from .heliacal import HeliacalFactory, HeliacalEventModel
from .occultations import OccultationFactory, OccultationModel
from .relocated_chart import RelocatedChartFactory
from .fixed_stars import FixedStarDiscoveryFactory, FixedStarMetadataModel
from .primary_directions import PrimaryDirectionsFactory, PrimaryDirectionModel, SpeculumEntryModel
from .astro_cartography import AstroCartographyFactory, ACGLineModel, ACGLinePointModel
from .midpoints import MidpointFactory, MidpointModel, MidpointAspectModel
from .secondary_progressions import (
    ProgressedPointModel,
    ProgressedToNatalAspectModel,
    SecondaryProgressionFactory,
    SecondaryProgressionsResultModel,
    SolarArcFactory,
    SolarArcDirectedAspectModel,
    SolarArcSubjectModel,
    SolarArcDirectedPointModel,
)

# =============================================================================
# ANALYSIS FACTORIES
# =============================================================================
from .aspects import AspectsFactory
from .relationship_score import RelationshipScoreFactory, RelationshipScoreFactoryV1, RelationshipScoreFactoryV2
from .house_comparison import HouseComparisonFactory
from .dominants import DominantsFactory, DominantStrategy, BaseDominantStrategy
from .zodiacal_releasing import ZodiacalReleasingFactory
from .profections import ProfectionsFactory
from .firdaria import FirdariaFactory
from .receptions import MutualReceptionsFactory
from .horary import HoraryIndicatorsFactory

# =============================================================================
# VISUALIZATION
# =============================================================================
from .charts import ChartDrawer
from .report import ReportGenerator

# =============================================================================
# DATA MODELS
# =============================================================================
from .schemas import KerykeionException
from .schemas.models import (
    AstrologicalSubjectModel,
    CompositeSubjectModel,
    KerykeionPointModel,
    EphemerisWarningModel,
    AspectModel,
    MoonPhaseOverviewModel,
    ChartDataModel,
    AngularityModel,
    StelliumModel,
    SingleChartDataModel,
    DualChartDataModel,
    SingleChartAspectsModel,
    DualChartAspectsModel,
    ElementDistributionModel,
    QualityDistributionModel,
    HouseComparisonModel,
    PlanetReturnModel,
    TransitEventModel,
    TransitEventsTimeRangeModel,
    TransitsTimeRangeModel,
    PlanetaryPhenomenaModel,
    PlanetaryPhenomenaCollectionModel,
    SunTimesModel,
    PlanetaryHourModel,
    PlanetaryHoursModel,
    VoidOfCourseAspectModel,
    VoidOfCourseMoonModel,
    VoidOfCourseWindowModel,
    VoidOfCourseWindowsCollectionModel,
    DominantsModel,
    DominantScoreModel,
    DominantBreakdownItemModel,
    TriplicityLordsModel,
    ZodiacalReleasingModel,
    ZRPeriodModel,
    ProfectionsModel,
    ProfectionYearModel,
    FirdariaModel,
    FirdariaPeriodModel,
    FirdariaSubPeriodModel,
    MutualReceptionModel,
    MutualReceptionsModel,
    HoraryIndicatorsModel,
    HorarySignificatorModel,
    HoraryConsiderationModel,
    RelationshipScoreModel,
    RelationshipScoreV2Model,
    EphemerisDictModel,
)
from .schemas.literals import DominantMethod

# =============================================================================
# SETTINGS AND UTILITIES
# =============================================================================
from .settings import KerykeionSettingsModel
from .context import to_context
from .predictive import PTOLEMAIC_ASPECTS

# =============================================================================
# EPHEMERIS BACKEND
# =============================================================================
from .ephemeris_backend import BACKEND_NAME


__all__ = [
    # Core Factories
    "AstrologicalSubjectFactory",
    "CompositeSubjectFactory",
    "PlanetaryReturnFactory",
    "ChartDataFactory",
    "EphemerisDataFactory",
    "TransitsTimeRangeFactory",
    "MoonPhaseDetailsFactory",
    "SunTimesFactory",
    "PlanetaryHoursFactory",
    "VoidOfCourseMoonFactory",
    # Standalone Factories
    "PlanetaryPhenomenaFactory",
    "EclipseFactory",
    "EclipseSearchResultModel",
    "SolarEclipseModel",
    "LunarEclipseModel",
    "LunationFinderFactory",
    "LunationModel",
    "LunationsCollectionModel",
    "RetrogradeStationFactory",
    "StationModel",
    "RetrogradePeriodModel",
    "RetrogradePeriodsCollectionModel",
    "RetrogradeStationsCollectionModel",
    "SignIngressFactory",
    "IngressModel",
    "SignPeriodModel",
    "SignPeriodsCollectionModel",
    "SignIngressesCollectionModel",
    "LongitudeArc",
    "LongitudeAspect",
    "LongitudeCrossing",
    "LongitudeEventsFactory",
    "LongitudeEventsModel",
    "MundaneAspectFactory",
    "MundaneAspectModel",
    "MundaneAspectsCollectionModel",
    "PlanetaryNodesFactory",
    "PlanetaryNodeModel",
    "PlanetaryNodesCollectionModel",
    "HeliacalFactory",
    "HeliacalEventModel",
    "OccultationFactory",
    "OccultationModel",
    "RelocatedChartFactory",
    "FixedStarDiscoveryFactory",
    "FixedStarMetadataModel",
    "PrimaryDirectionsFactory",
    "PrimaryDirectionModel",
    "SpeculumEntryModel",
    "AstroCartographyFactory",
    "ACGLineModel",
    "ACGLinePointModel",
    "MidpointFactory",
    "MidpointModel",
    "MidpointAspectModel",
    "ProgressedPointModel",
    "ProgressedToNatalAspectModel",
    "SecondaryProgressionFactory",
    "SecondaryProgressionsResultModel",
    "SolarArcFactory",
    "SolarArcDirectedAspectModel",
    "SolarArcDirectedPointModel",
    "SolarArcSubjectModel",
    # Analysis Factories
    "AspectsFactory",
    "RelationshipScoreFactory",
    "RelationshipScoreFactoryV1",
    "RelationshipScoreFactoryV2",
    "HouseComparisonFactory",
    "DominantsFactory",
    "DominantStrategy",
    "BaseDominantStrategy",
    "ZodiacalReleasingFactory",
    "ProfectionsFactory",
    "FirdariaFactory",
    "MutualReceptionsFactory",
    "HoraryIndicatorsFactory",
    # Visualization
    "ChartDrawer",
    "ReportGenerator",
    # Data Models
    "KerykeionException",
    "AstrologicalSubjectModel",
    "CompositeSubjectModel",
    "KerykeionPointModel",
    "EphemerisWarningModel",
    "AspectModel",
    "ChartDataModel",
    "AngularityModel",
    "StelliumModel",
    "SingleChartDataModel",
    "DualChartDataModel",
    "SingleChartAspectsModel",
    "DualChartAspectsModel",
    "ElementDistributionModel",
    "QualityDistributionModel",
    "HouseComparisonModel",
    "PlanetReturnModel",
    "TransitEventModel",
    "TransitEventsTimeRangeModel",
    "TransitsTimeRangeModel",
    "PlanetaryPhenomenaModel",
    "PlanetaryPhenomenaCollectionModel",
    "MoonPhaseOverviewModel",
    "SunTimesModel",
    "PlanetaryHourModel",
    "PlanetaryHoursModel",
    "VoidOfCourseAspectModel",
    "VoidOfCourseMoonModel",
    "VoidOfCourseWindowModel",
    "VoidOfCourseWindowsCollectionModel",
    "DominantsModel",
    "TriplicityLordsModel",
    "DominantScoreModel",
    "DominantBreakdownItemModel",
    "ZodiacalReleasingModel",
    "ZRPeriodModel",
    "ProfectionsModel",
    "ProfectionYearModel",
    "FirdariaModel",
    "FirdariaPeriodModel",
    "FirdariaSubPeriodModel",
    "MutualReceptionModel",
    "MutualReceptionsModel",
    "HoraryIndicatorsModel",
    "HorarySignificatorModel",
    "HoraryConsiderationModel",
    "RelationshipScoreModel",
    "RelationshipScoreV2Model",
    "EphemerisDictModel",
    "DominantMethod",
    # Settings and Utilities
    "KerykeionSettingsModel",
    "to_context",
    "PTOLEMAIC_ASPECTS",
    # Ephemeris Backend
    "BACKEND_NAME",
]


def __getattr__(name: str):
    """Resolve a declared lazy package export or raise AttributeError for an unknown name."""
    return _native.package_export_getattr(name=name)
