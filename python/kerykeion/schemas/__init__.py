# -*- coding: utf-8 -*-
"""
Canonical home of all public Kerykeion models, literals and settings.

Every public Pydantic model in the package is importable from
``kerykeion.schemas``. Models defined in this package (``models``,
``settings_models``, ...) are imported eagerly; models defined next to their
feature factory (lunations, eclipses, astro-cartography, ...) are re-exported
lazily via PEP 562 so that ``import kerykeion.schemas`` stays lightweight and
free of import cycles.

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from kerykeion import _native

from importlib import import_module
from typing import TYPE_CHECKING

from .exceptions import KerykeionException
from .literals import (
    ZodiacType,
    Sign,
    SIGN_CODES,
    SignNumbers,
    AspectMovementType,
    MotionState,
    ClassicalPlanet,
    VocAspectName,
    VocTargetPlanet,
    Houses,
    HouseNumbers,
    AstrologicalPoint,
    Element,
    Quality,
    ChartType,
    PointType,
    LunarPhaseEmoji,
    LunarPhaseName,
    LunarPhaseStage,
    SiderealMode,
    HousesSystemIdentifier,
    PerspectiveType,
    SignsEmoji,
    KerykeionChartTheme,
    KerykeionChartStyle,
    KerykeionGlyphSize,
    KerykeionChartLanguage,
    RelationshipScoreDescription,
    CompositeChartType,
    CompositeHouseAnchor,
    CompositeHouseFrame,
    AspectName,
    ReturnType,
    DominantMethod,
    SolarPhase,
    ApsisKind,
)
from .models import (
    SubscriptableBaseModel,
    LunarPhaseModel,
    KerykeionPointModel,
    NutationObliquityModel,
    EphemerisWarningModel,
    PolarHouseFallbackModel,
    AstrologicalBaseModel,
    AstrologicalSubjectModel,
    CompositeSubjectModel,
    PlanetReturnModel,
    EphemerisDictModel,
    AspectModel,
    ZodiacSignModel,
    RelationshipScoreAspectModel,
    ScoreBreakdownItemModel,
    RelationshipScoreModel,
    RelationshipScoreV2Model,
    ScoreContactV2Model,
    ScoreMetadataV2Model,
    ActiveAspect,
    TransitMomentModel,
    TransitsTimeRangeModel,
    DominantScoreModel,
    DominantBreakdownItemModel,
    DominantsModel,
    TriplicityLordsModel,
    # Chart data
    AngularityModel,
    StelliumModel,
    ChartDataModel,
    SingleChartDataModel,
    DualChartDataModel,
    SingleChartAspectsModel,
    DualChartAspectsModel,
    ElementDistributionModel,
    QualityDistributionModel,
    # House comparison
    HouseComparisonModel,
    PointInHouseModel,
    # Transit events (time-range scan)
    TransitEventModel,
    TransitEventsTimeRangeModel,
    # Sun times / planetary hours
    SunTimesModel,
    PlanetaryHourModel,
    PlanetaryHoursModel,
    # Void of course Moon
    VoidOfCourseAspectModel,
    VoidOfCourseMoonModel,
    VoidOfCourseWindowModel,
    VoidOfCourseWindowsCollectionModel,
    # Planetary phenomena
    SolarPhaseThresholdsModel,
    PlanetaryPhenomenaModel,
    PlanetaryPhenomenaCollectionModel,
    # Zodiacal releasing
    ZodiacalReleasingModel,
    ZRPeriodModel,
    # Annual profections
    ProfectionsModel,
    ProfectionYearModel,
    # Firdaria
    FirdariaModel,
    FirdariaPeriodModel,
    FirdariaSubPeriodModel,
    # Mutual receptions
    MutualReceptionModel,
    MutualReceptionsModel,
    # Horary indicators
    HoraryIndicatorsModel,
    HorarySignificatorModel,
    HoraryConsiderationModel,
    # Moon phase details
    MoonPhaseOverviewModel,
    MoonPhaseEclipseModel,
    MoonPhaseEventMomentModel,
    MoonPhaseEventsModel,
    MoonPhaseIlluminationDetailsModel,
    MoonPhaseLocationModel,
    MoonPhaseMajorPhaseWindowModel,
    MoonPhaseMoonDetailedModel,
    MoonPhaseMoonPositionModel,
    MoonPhaseMoonSummaryModel,
    MoonPhaseOptimalViewingPeriodModel,
    MoonPhaseSolarEclipseModel,
    MoonPhaseSunInfoModel,
    MoonPhaseSunPositionModel,
    MoonPhaseUpcomingPhasesModel,
    MoonPhaseViewingConditionsModel,
    MoonPhaseViewingEquipmentModel,
    MoonPhaseVisibilityModel,
    MoonPhaseZodiacModel,
)
from .chart_template_model import ChartTemplateModel
from .settings_models import (
    KerykeionSettingsModel,
    KerykeionSettingsCelestialPointModel,
    KerykeionLanguageCelestialPointModel,
    KerykeionLanguageModel,
)

if TYPE_CHECKING:  # static analyzers see the lazy re-exports as plain imports
    from kerykeion.lunations.factory import LunationModel, LunationsCollectionModel
    from kerykeion.retrograde_stations.factory import (
        StationModel,
        RetrogradeStationsCollectionModel,
        RetrogradePeriodModel,
        RetrogradePeriodsCollectionModel,
    )
    from kerykeion.sign_ingresses.factory import (
        IngressModel,
        SignIngressesCollectionModel,
        SignPeriodModel,
        SignPeriodsCollectionModel,
    )
    from kerykeion.mundane_aspects.factory import MundaneAspectModel, MundaneAspectsCollectionModel
    from kerykeion.midpoints.factory import MidpointModel, MidpointAspectModel
    from kerykeion.secondary_progressions.factory import (
        ProgressedPointModel,
        ProgressedToNatalAspectModel,
        SecondaryProgressionsResultModel,
    )
    from kerykeion.secondary_progressions.solar_arc import (
        SolarArcDirectedAspectModel,
        SolarArcDirectedPointModel,
        SolarArcSubjectModel,
    )
    from kerykeion.eclipses.factory import (
        SolarEclipseModel,
        LunarEclipseModel,
        EclipseSearchResultModel,
    )
    from kerykeion.occultations.factory import OccultationModel
    from kerykeion.heliacal.factory import HeliacalEventModel
    from kerykeion.planetary_nodes.factory import PlanetaryNodeModel, PlanetaryNodesCollectionModel
    from kerykeion.primary_directions.factory import PrimaryDirectionModel, SpeculumEntryModel
    from kerykeion.astro_cartography.factory import ACGLineModel, ACGLinePointModel
    from kerykeion.fixed_stars.catalog import FixedStarMetadataModel


def __getattr__(name: str):
    """Resolve a canonical schema export lazily; unknown names raise AttributeError."""
    return _native.schema_export(name=name)


def __dir__():
    """Return the schema namespace's discoverable names without constructing models."""
    return _native.schema_exports()


__all__ = [
    # Exceptions
    "KerykeionException",
    # Settings and Chart Types
    "ChartTemplateModel",
    "KerykeionSettingsModel",
    "KerykeionSettingsCelestialPointModel",
    "KerykeionLanguageCelestialPointModel",
    "KerykeionLanguageModel",
    # Main Literal Types (from literals)
    "ZodiacType",
    "Sign",
    "SIGN_CODES",
    "SignNumbers",
    "AspectMovementType",
    "MotionState",
    "ClassicalPlanet",
    "VocAspectName",
    "VocTargetPlanet",
    "Houses",
    "HouseNumbers",
    "AstrologicalPoint",
    "Element",
    "Quality",
    "ChartType",
    "PointType",
    "LunarPhaseEmoji",
    "LunarPhaseName",
    "LunarPhaseStage",
    "SiderealMode",
    "HousesSystemIdentifier",
    "PerspectiveType",
    "SignsEmoji",
    "KerykeionChartTheme",
    "KerykeionChartStyle",
    "KerykeionGlyphSize",
    "KerykeionChartLanguage",
    "RelationshipScoreDescription",
    "CompositeChartType",
    "CompositeHouseAnchor",
    "CompositeHouseFrame",
    "AspectName",
    "ReturnType",
    "DominantMethod",
    # Main Model Classes (from models)
    "SubscriptableBaseModel",
    "LunarPhaseModel",
    "KerykeionPointModel",
    "EphemerisWarningModel",
    "PolarHouseFallbackModel",
    "AstrologicalBaseModel",
    "AstrologicalSubjectModel",
    "CompositeSubjectModel",
    "PlanetReturnModel",
    "EphemerisDictModel",
    "AspectModel",
    "ZodiacSignModel",
    "RelationshipScoreAspectModel",
    "ScoreBreakdownItemModel",
    "RelationshipScoreModel",
    "RelationshipScoreV2Model",
    "ScoreContactV2Model",
    "ScoreMetadataV2Model",
    "ActiveAspect",
    "NutationObliquityModel",
    "TransitMomentModel",
    "TransitsTimeRangeModel",
    "DominantScoreModel",
    "DominantBreakdownItemModel",
    "DominantsModel",
    "TriplicityLordsModel",
    # Chart data (from models)
    "ChartDataModel",
    "AngularityModel",
    "StelliumModel",
    "SingleChartDataModel",
    "DualChartDataModel",
    "SingleChartAspectsModel",
    "DualChartAspectsModel",
    "ElementDistributionModel",
    "QualityDistributionModel",
    # House comparison (from models)
    "HouseComparisonModel",
    "PointInHouseModel",
    # Transit events (from models)
    "TransitEventModel",
    "TransitEventsTimeRangeModel",
    # Sun times / planetary hours (from models)
    "SunTimesModel",
    "PlanetaryHourModel",
    "PlanetaryHoursModel",
    # Void of course Moon (from models)
    "VoidOfCourseAspectModel",
    "VoidOfCourseMoonModel",
    "VoidOfCourseWindowModel",
    "VoidOfCourseWindowsCollectionModel",
    # Planetary phenomena (from models)
    "SolarPhase",
    "SolarPhaseThresholdsModel",
    "ApsisKind",
    "PlanetaryPhenomenaModel",
    "PlanetaryPhenomenaCollectionModel",
    # Zodiacal releasing (from models)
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
    # Moon phase details (from models)
    "MoonPhaseOverviewModel",
    "MoonPhaseEclipseModel",
    "MoonPhaseEventMomentModel",
    "MoonPhaseEventsModel",
    "MoonPhaseIlluminationDetailsModel",
    "MoonPhaseLocationModel",
    "MoonPhaseMajorPhaseWindowModel",
    "MoonPhaseMoonDetailedModel",
    "MoonPhaseMoonPositionModel",
    "MoonPhaseMoonSummaryModel",
    "MoonPhaseOptimalViewingPeriodModel",
    "MoonPhaseSolarEclipseModel",
    "MoonPhaseSunInfoModel",
    "MoonPhaseSunPositionModel",
    "MoonPhaseUpcomingPhasesModel",
    "MoonPhaseViewingConditionsModel",
    "MoonPhaseViewingEquipmentModel",
    "MoonPhaseVisibilityModel",
    "MoonPhaseZodiacModel",
    # Feature-module models (lazy re-exports, defined next to their factory)
    "LunationModel",
    "LunationsCollectionModel",
    "StationModel",
    "RetrogradeStationsCollectionModel",
    "RetrogradePeriodModel",
    "RetrogradePeriodsCollectionModel",
    "IngressModel",
    "SignIngressesCollectionModel",
    "SignPeriodModel",
    "SignPeriodsCollectionModel",
    "MundaneAspectModel",
    "MundaneAspectsCollectionModel",
    "MidpointModel",
    "MidpointAspectModel",
    "ProgressedPointModel",
    "ProgressedToNatalAspectModel",
    "SecondaryProgressionsResultModel",
    "SolarArcDirectedAspectModel",
    "SolarArcDirectedPointModel",
    "SolarArcSubjectModel",
    "SolarEclipseModel",
    "LunarEclipseModel",
    "EclipseSearchResultModel",
    "OccultationModel",
    "HeliacalEventModel",
    "PlanetaryNodeModel",
    "PlanetaryNodesCollectionModel",
    "PrimaryDirectionModel",
    "SpeculumEntryModel",
    "ACGLineModel",
    "ACGLinePointModel",
    "FixedStarMetadataModel",
]
