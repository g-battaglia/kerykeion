"""
Chart Data Factory Module

This module provides factory classes for creating comprehensive chart data models that include
all the pure data from astrological charts, including subjects, aspects, house comparisons,
and other analytical data without the visual rendering components.

This is designed to be the "pure data" counterpart to ChartDrawer, providing structured
access to all chart information for API consumption, data analysis, or other programmatic uses.

Key Features:
    - Comprehensive chart data including subjects and aspects
    - House comparison analysis for dual charts
    - Element and quality distributions
    - Relationship scoring for synastry charts
    - Flexible point and aspect filtering
    - Support for all chart types (Natal, Transit, Synastry, Composite, Return)

Classes:
    ElementDistributionModel: Model for element distribution analysis
    QualityDistributionModel: Model for quality distribution analysis
    SingleChartDataModel: Model for single-subject chart data
    DualChartDataModel: Model for dual-subject chart data
    ChartDataFactory: Factory for creating chart data models

Author: Giacomo Battaglia
Copyright: (C) 2025 Kerykeion Project
License: AGPL-3.0
"""


import logging


from typing import Collection, Mapping, Union, Optional, Literal, cast, get_args


from kerykeion.aspects import AspectsFactory


from kerykeion.house_comparison.factory import HouseComparisonFactory


from kerykeion.relationship_score.factory import RelationshipScoreFactory
import kerykeion.charts.utils
import kerykeion.relationship_score.factory


from kerykeion.schemas import KerykeionException, ChartType, ActiveAspect


from kerykeion.schemas.models import (
    AngularityModel,
    AstrologicalSubjectModel,
    CompositeSubjectModel,
    PlanetReturnModel,
    SingleChartAspectsModel,
    DualChartAspectsModel,
    ElementDistributionModel,
    QualityDistributionModel,
    SingleChartDataModel,
    DualChartDataModel,
    ChartDataModel,
    StelliumModel,
)


from kerykeion.schemas.settings_models import KerykeionSettingsCelestialPointModel


from kerykeion.schemas.literals import (
    AstrologicalPoint,
)


from kerykeion.utilities.core import find_common_active_points, distribute_percentages_to_100, has_terrestrial_frame


from kerykeion.settings.config_constants import (
    DEFAULT_ACTIVE_ASPECTS,
    PREDICTIVE_ACTIVE_ASPECTS,
    DEFAULT_NATAL_POINT_ORB_ADJUSTMENTS,
    NO_POINT_ORB_ADJUSTMENTS,
)


from kerykeion.aspects.orb_utils import OrbAdjustmentStrategy, PointOrbAdjustment


from kerykeion.settings.chart_defaults import DEFAULT_CELESTIAL_POINTS_SETTINGS


from kerykeion.charts.utils import (
    DOUBLE_CHART_TYPES,
    ElementQualityDistributionMethod,
    calculate_element_points,
    calculate_quality_points,
    calculate_synastry_element_points,
    calculate_synastry_quality_points,
)


from kerykeion import _native


ANGULARITY_ORB_DEGREES = 8.0


STELLIUM_MIN_POINTS = 3


class ChartDataFactory:
    """
    Factory class for creating comprehensive chart data models.

    This factory creates ChartDataModel instances containing all the pure data
    from astrological charts, including subjects, aspects, house comparisons,
    and analytical metrics. It provides the structured data equivalent of
    ChartDrawer's visual output.

    The factory handles all chart types and automatically includes relevant
    analyses based on chart type (e.g., house comparison for dual charts,
    relationship scoring for synastry charts).

    Example:
        >>> # Create natal chart data
        >>> john = AstrologicalSubjectFactory.from_birth_data("John", 1990, 1, 1, 12, 0, "London", "GB")
        >>> natal_data = ChartDataFactory.create_chart_data("Natal", john)
        >>> print(f"Elements: Fire {natal_data.element_distribution.fire_percentage}%")
        >>>
        >>> # Create synastry chart data (relationship_score is opt-in on
        >>> # create_chart_data; create_synastry_chart_data enables it by default)
        >>> jane = AstrologicalSubjectFactory.from_birth_data("Jane", 1992, 6, 15, 14, 30, "Paris", "FR")
        >>> synastry_data = ChartDataFactory.create_chart_data(
        ...     "Synastry", john, jane, include_relationship_score=True
        ... )
        >>> print(f"Relationship score: {synastry_data.relationship_score.score_value}")
    """

    @staticmethod
    def create_chart_data(chart_type: ChartType, first_subject: Union[AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel], second_subject: Optional[Union[AstrologicalSubjectModel, PlanetReturnModel]]=None, active_points: Optional[list[AstrologicalPoint]]=None, active_aspects: Optional[list[ActiveAspect]]=None, include_house_comparison: bool=True, include_relationship_score: bool=False, *, axis_orb_limit: Optional[float]=None, point_orb_adjustments: Optional[Mapping[str, PointOrbAdjustment]]=None, point_orb_adjustment_strategy: OrbAdjustmentStrategy='max_explicit', distribution_method: ElementQualityDistributionMethod='weighted', custom_distribution_weights: Optional[Mapping[str, float]]=None, score_version: str="v2") -> ChartDataModel:
        """
        Create comprehensive chart data for the specified chart type.

        Args:
            score_version: "v2" (default) or explicit legacy "v1" for a requested
                relationship score. V2 requires the five Tropical/Apparent
                Geocentric points; disabling score inclusion skips scoring.
            chart_type: Type of chart to create data for
            first_subject: Primary astrological subject
            second_subject: Secondary subject (required for dual charts)
            active_points: Points to include in calculations (defaults to first_subject.active_points)
            active_aspects: Aspect types and orbs to use. When ``None``, the
                per-chart-type default applies — natal/synastry/composite use
                ``DEFAULT_ACTIVE_ASPECTS``, every other type uses the tight
                ``PREDICTIVE_ACTIVE_ASPECTS``.
            include_house_comparison: Whether to include house comparison for dual charts
            include_relationship_score: Whether to include relationship scoring for synastry
            axis_orb_limit: Optional orb threshold for chart axes (Ascendant,
                Medium_Coeli, Descendant, Imum_Coeli). When set, aspects involving
                an axis are kept only if their orb is below this limit; the tighter
                orb is applied uniformly to both single-chart and dual-chart
                (synastry/transit) aspects. ``None`` (default) disables it.
            point_orb_adjustments: Optional per-point orb adjustment table (e.g.
                ``{"Sun": 1.5, "Moon": 1.5}``). When ``None``, the per-chart-type
                default applies — natal/synastry/composite use
                ``DEFAULT_NATAL_POINT_ORB_ADJUSTMENTS``, every other type uses none.
                An entry can also vary by aspect:
                ``{"Sun": {"*": 1.5, "conjunction": 3.0}}`` applies 3.0° to Sun
                conjunctions and 1.5° to every other Sun aspect (``"*"`` is the
                default for unlisted aspects; without it the point is
                unconfigured for those aspects).
            point_orb_adjustment_strategy: How to combine the two points'
                adjustments (default ``"max_explicit"``)
            distribution_method: Strategy for element/modality weighting ("pure_count" or "weighted")
            custom_distribution_weights: Optional overrides for the distribution weights

        Returns:
            ChartDataModel: Comprehensive chart data model

        Raises:
            KerykeionException: If ``chart_type`` is not a valid ``ChartType``,
                or if chart type requirements are not met (e.g. a missing
                second subject for dual charts)
        """
        return _native.chart_factory_create(
            chart_type=chart_type,
            first_subject=first_subject,
            second_subject=second_subject,
            active_points=active_points,
            active_aspects=active_aspects,
            include_house_comparison=include_house_comparison,
            include_relationship_score=include_relationship_score,
            axis_orb_limit=axis_orb_limit,
            point_orb_adjustments=point_orb_adjustments,
            point_orb_adjustment_strategy=point_orb_adjustment_strategy,
            distribution_method=distribution_method,
            custom_distribution_weights=custom_distribution_weights,
            default_distribution_weights=kerykeion.charts.utils.DEFAULT_WEIGHTED_POINT_WEIGHTS,
            score_active=kerykeion.relationship_score.factory.DISCEPOLO_SCORE_ACTIVE_ASPECTS,
            score_settings_input=(kerykeion.relationship_score.factory.DESTINY_SIGN_POINTS, kerykeion.relationship_score.factory.HIGH_PRECISION_ORBIT_THRESHOLD, kerykeion.relationship_score.factory.MAJOR_ASPECT_POINTS_HIGH_PRECISION, kerykeion.relationship_score.factory.MAJOR_ASPECT_POINTS_STANDARD, kerykeion.relationship_score.factory.MINOR_ASPECT_POINTS, kerykeion.relationship_score.factory.SUN_ASCENDANT_ASPECT_POINTS, kerykeion.relationship_score.factory.MOON_ASCENDANT_ASPECT_POINTS, kerykeion.relationship_score.factory.VENUS_MARS_ASPECT_POINTS, RelationshipScoreFactory.MAJOR_ASPECTS, RelationshipScoreFactory.SCORE_MAPPING),
            score_version=score_version,
        )

    @staticmethod
    def create_natal_chart_data(subject: Union[AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel], active_points: Optional[list[AstrologicalPoint]]=None, active_aspects: Optional[list[ActiveAspect]]=None, *, axis_orb_limit: Optional[float]=None, point_orb_adjustments: Optional[Mapping[str, PointOrbAdjustment]]=None, point_orb_adjustment_strategy: OrbAdjustmentStrategy='max_explicit', distribution_method: ElementQualityDistributionMethod='weighted', custom_distribution_weights: Optional[Mapping[str, float]]=None) -> ChartDataModel:
        """
        Convenience method for creating natal chart data.

        Args:
            subject: Astrological subject
            active_points: Points to include in calculations
            active_aspects: Aspect types and orbs to use
            axis_orb_limit: Optional orb threshold for chart axes (Ascendant,
                Medium_Coeli, Descendant, Imum_Coeli). ``None`` (default) disables it.
            point_orb_adjustments: Per-point orb adjustment table. ``None`` uses
                the natal default (Sun/Moon +1.5°, the luminary-widening rule);
                pass ``{}`` to disable.
            point_orb_adjustment_strategy: How to combine the two points' adjustments
            distribution_method: Strategy for element/modality weighting
            custom_distribution_weights: Optional overrides for distribution weights

        Returns:
            ChartDataModel: Natal chart data
        """
        return _native.chart_factory_create(
            chart_type="Natal",
            first_subject=subject,
            second_subject=None,
            active_points=active_points,
            active_aspects=active_aspects,
            include_house_comparison=True,
            include_relationship_score=False,
            axis_orb_limit=axis_orb_limit,
            point_orb_adjustments=point_orb_adjustments,
            point_orb_adjustment_strategy=point_orb_adjustment_strategy,
            distribution_method=distribution_method,
            custom_distribution_weights=custom_distribution_weights,
            default_distribution_weights=kerykeion.charts.utils.DEFAULT_WEIGHTED_POINT_WEIGHTS,
            score_active=kerykeion.relationship_score.factory.DISCEPOLO_SCORE_ACTIVE_ASPECTS,
            score_settings_input=(kerykeion.relationship_score.factory.DESTINY_SIGN_POINTS, kerykeion.relationship_score.factory.HIGH_PRECISION_ORBIT_THRESHOLD, kerykeion.relationship_score.factory.MAJOR_ASPECT_POINTS_HIGH_PRECISION, kerykeion.relationship_score.factory.MAJOR_ASPECT_POINTS_STANDARD, kerykeion.relationship_score.factory.MINOR_ASPECT_POINTS, kerykeion.relationship_score.factory.SUN_ASCENDANT_ASPECT_POINTS, kerykeion.relationship_score.factory.MOON_ASCENDANT_ASPECT_POINTS, kerykeion.relationship_score.factory.VENUS_MARS_ASPECT_POINTS, RelationshipScoreFactory.MAJOR_ASPECTS, RelationshipScoreFactory.SCORE_MAPPING),
        )

    @staticmethod
    def create_synastry_chart_data(first_subject: AstrologicalSubjectModel, second_subject: AstrologicalSubjectModel, active_points: Optional[list[AstrologicalPoint]]=None, active_aspects: Optional[list[ActiveAspect]]=None, include_house_comparison: bool=True, include_relationship_score: bool=True, *, axis_orb_limit: Optional[float]=None, point_orb_adjustments: Optional[Mapping[str, PointOrbAdjustment]]=None, point_orb_adjustment_strategy: OrbAdjustmentStrategy='max_explicit', distribution_method: ElementQualityDistributionMethod='weighted', custom_distribution_weights: Optional[Mapping[str, float]]=None, score_version: str="v2") -> ChartDataModel:
        """
        Convenience method for creating synastry chart data.

        Args:
            score_version: "v2" (default) or explicit legacy "v1" for a requested
                relationship score. V2 requires the five Tropical/Apparent
                Geocentric points; disabling score inclusion skips scoring.
            first_subject: First astrological subject
            second_subject: Second astrological subject
            active_points: Points to include in calculations
            active_aspects: Aspect types and orbs to use
            include_house_comparison: Whether to include house comparison
            include_relationship_score: Whether to include relationship scoring
            axis_orb_limit: Optional orb threshold for chart axes (Ascendant,
                Medium_Coeli, Descendant, Imum_Coeli). Applied to dual-chart
                aspects and the V1 relationship score. V2 uses its fixed profile.
                ``None`` (default) disables it.
            point_orb_adjustments: Per-point orb adjustment table. ``None`` uses
                the natal default (Sun/Moon +1.5°); pass ``{}`` to disable.
            point_orb_adjustment_strategy: How to combine the two points' adjustments
            distribution_method: Strategy for element/modality weighting
            custom_distribution_weights: Optional overrides for distribution weights

        Returns:
            ChartDataModel: Synastry chart data
        """
        return _native.chart_factory_create(
            chart_type="Synastry",
            first_subject=first_subject,
            second_subject=second_subject,
            active_points=active_points,
            active_aspects=active_aspects,
            include_house_comparison=include_house_comparison,
            include_relationship_score=include_relationship_score,
            axis_orb_limit=axis_orb_limit,
            point_orb_adjustments=point_orb_adjustments,
            point_orb_adjustment_strategy=point_orb_adjustment_strategy,
            distribution_method=distribution_method,
            custom_distribution_weights=custom_distribution_weights,
            default_distribution_weights=kerykeion.charts.utils.DEFAULT_WEIGHTED_POINT_WEIGHTS,
            score_active=kerykeion.relationship_score.factory.DISCEPOLO_SCORE_ACTIVE_ASPECTS,
            score_settings_input=(kerykeion.relationship_score.factory.DESTINY_SIGN_POINTS, kerykeion.relationship_score.factory.HIGH_PRECISION_ORBIT_THRESHOLD, kerykeion.relationship_score.factory.MAJOR_ASPECT_POINTS_HIGH_PRECISION, kerykeion.relationship_score.factory.MAJOR_ASPECT_POINTS_STANDARD, kerykeion.relationship_score.factory.MINOR_ASPECT_POINTS, kerykeion.relationship_score.factory.SUN_ASCENDANT_ASPECT_POINTS, kerykeion.relationship_score.factory.MOON_ASCENDANT_ASPECT_POINTS, kerykeion.relationship_score.factory.VENUS_MARS_ASPECT_POINTS, RelationshipScoreFactory.MAJOR_ASPECTS, RelationshipScoreFactory.SCORE_MAPPING),
            score_version=score_version,
        )

    @staticmethod
    def create_transit_chart_data(natal_subject: AstrologicalSubjectModel, transit_subject: AstrologicalSubjectModel, active_points: Optional[list[AstrologicalPoint]]=None, active_aspects: Optional[list[ActiveAspect]]=None, include_house_comparison: bool=True, *, axis_orb_limit: Optional[float]=None, point_orb_adjustments: Optional[Mapping[str, PointOrbAdjustment]]=None, point_orb_adjustment_strategy: OrbAdjustmentStrategy='max_explicit', distribution_method: ElementQualityDistributionMethod='weighted', custom_distribution_weights: Optional[Mapping[str, float]]=None) -> ChartDataModel:
        """
        Convenience method for creating transit chart data.

        Args:
            natal_subject: Natal astrological subject
            transit_subject: Transit astrological subject
            active_points: Points to include in calculations
            active_aspects: Aspect types and orbs to use
            include_house_comparison: Whether to include house comparison
            axis_orb_limit: Optional orb threshold for chart axes (Ascendant,
                Medium_Coeli, Descendant, Imum_Coeli). ``None`` (default) disables it.
            point_orb_adjustments: Per-point orb adjustment table. ``None`` means
                no adjustment — transits use a flat tight orb by convention.
            point_orb_adjustment_strategy: How to combine the two points' adjustments
            distribution_method: Strategy for element/modality weighting
            custom_distribution_weights: Optional overrides for distribution weights

        Returns:
            ChartDataModel: Transit chart data
        """
        return _native.chart_factory_create(
            chart_type="Transit",
            first_subject=natal_subject,
            second_subject=transit_subject,
            active_points=active_points,
            active_aspects=active_aspects,
            include_house_comparison=include_house_comparison,
            include_relationship_score=False,
            axis_orb_limit=axis_orb_limit,
            point_orb_adjustments=point_orb_adjustments,
            point_orb_adjustment_strategy=point_orb_adjustment_strategy,
            distribution_method=distribution_method,
            custom_distribution_weights=custom_distribution_weights,
            default_distribution_weights=kerykeion.charts.utils.DEFAULT_WEIGHTED_POINT_WEIGHTS,
            score_active=kerykeion.relationship_score.factory.DISCEPOLO_SCORE_ACTIVE_ASPECTS,
            score_settings_input=(kerykeion.relationship_score.factory.DESTINY_SIGN_POINTS, kerykeion.relationship_score.factory.HIGH_PRECISION_ORBIT_THRESHOLD, kerykeion.relationship_score.factory.MAJOR_ASPECT_POINTS_HIGH_PRECISION, kerykeion.relationship_score.factory.MAJOR_ASPECT_POINTS_STANDARD, kerykeion.relationship_score.factory.MINOR_ASPECT_POINTS, kerykeion.relationship_score.factory.SUN_ASCENDANT_ASPECT_POINTS, kerykeion.relationship_score.factory.MOON_ASCENDANT_ASPECT_POINTS, kerykeion.relationship_score.factory.VENUS_MARS_ASPECT_POINTS, RelationshipScoreFactory.MAJOR_ASPECTS, RelationshipScoreFactory.SCORE_MAPPING),
        )

    @staticmethod
    def create_composite_chart_data(composite_subject: CompositeSubjectModel, active_points: Optional[list[AstrologicalPoint]]=None, active_aspects: Optional[list[ActiveAspect]]=None, *, axis_orb_limit: Optional[float]=None, point_orb_adjustments: Optional[Mapping[str, PointOrbAdjustment]]=None, point_orb_adjustment_strategy: OrbAdjustmentStrategy='max_explicit', distribution_method: ElementQualityDistributionMethod='weighted', custom_distribution_weights: Optional[Mapping[str, float]]=None) -> ChartDataModel:
        """
        Convenience method for creating composite chart data.

        Args:
            composite_subject: Composite astrological subject
            active_points: Points to include in calculations
            active_aspects: Aspect types and orbs to use
            axis_orb_limit: Optional orb threshold for chart axes (Ascendant,
                Medium_Coeli, Descendant, Imum_Coeli). ``None`` (default) disables it.
            point_orb_adjustments: Per-point orb adjustment table. ``None`` uses
                the natal default (Sun/Moon +1.5°); pass ``{}`` to disable.
            point_orb_adjustment_strategy: How to combine the two points' adjustments
            distribution_method: Strategy for element/modality weighting
            custom_distribution_weights: Optional overrides for distribution weights

        Returns:
            ChartDataModel: Composite chart data
        """
        return _native.chart_factory_create(
            chart_type="Composite",
            first_subject=composite_subject,
            second_subject=None,
            active_points=active_points,
            active_aspects=active_aspects,
            include_house_comparison=True,
            include_relationship_score=False,
            axis_orb_limit=axis_orb_limit,
            point_orb_adjustments=point_orb_adjustments,
            point_orb_adjustment_strategy=point_orb_adjustment_strategy,
            distribution_method=distribution_method,
            custom_distribution_weights=custom_distribution_weights,
            default_distribution_weights=kerykeion.charts.utils.DEFAULT_WEIGHTED_POINT_WEIGHTS,
            score_active=kerykeion.relationship_score.factory.DISCEPOLO_SCORE_ACTIVE_ASPECTS,
            score_settings_input=(kerykeion.relationship_score.factory.DESTINY_SIGN_POINTS, kerykeion.relationship_score.factory.HIGH_PRECISION_ORBIT_THRESHOLD, kerykeion.relationship_score.factory.MAJOR_ASPECT_POINTS_HIGH_PRECISION, kerykeion.relationship_score.factory.MAJOR_ASPECT_POINTS_STANDARD, kerykeion.relationship_score.factory.MINOR_ASPECT_POINTS, kerykeion.relationship_score.factory.SUN_ASCENDANT_ASPECT_POINTS, kerykeion.relationship_score.factory.MOON_ASCENDANT_ASPECT_POINTS, kerykeion.relationship_score.factory.VENUS_MARS_ASPECT_POINTS, RelationshipScoreFactory.MAJOR_ASPECTS, RelationshipScoreFactory.SCORE_MAPPING),
        )

    @staticmethod
    def create_return_chart_data(natal_subject: AstrologicalSubjectModel, return_subject: PlanetReturnModel, active_points: Optional[list[AstrologicalPoint]]=None, active_aspects: Optional[list[ActiveAspect]]=None, include_house_comparison: bool=True, *, axis_orb_limit: Optional[float]=None, point_orb_adjustments: Optional[Mapping[str, PointOrbAdjustment]]=None, point_orb_adjustment_strategy: OrbAdjustmentStrategy='max_explicit', distribution_method: ElementQualityDistributionMethod='weighted', custom_distribution_weights: Optional[Mapping[str, float]]=None) -> ChartDataModel:
        """
        Convenience method for creating planetary return chart data.

        Args:
            natal_subject: Natal astrological subject
            return_subject: Planetary return subject
            active_points: Points to include in calculations
            active_aspects: Aspect types and orbs to use. Defaults to the
                predictive set (3° orb) — the conventional return-chart default.
            include_house_comparison: Whether to include house comparison
            axis_orb_limit: Optional orb threshold for chart axes (Ascendant,
                Medium_Coeli, Descendant, Imum_Coeli). ``None`` (default) disables it.
            point_orb_adjustments: Per-point orb adjustment table. ``None`` means
                no adjustment — returns use a flat tight orb by convention.
            point_orb_adjustment_strategy: How to combine the two points' adjustments
            distribution_method: Strategy for element/modality weighting
            custom_distribution_weights: Optional overrides for distribution weights

        Returns:
            ChartDataModel: Return chart data
        """
        return _native.chart_factory_create(
            chart_type="DualReturnChart",
            first_subject=natal_subject,
            second_subject=return_subject,
            active_points=active_points,
            active_aspects=active_aspects,
            include_house_comparison=include_house_comparison,
            include_relationship_score=False,
            axis_orb_limit=axis_orb_limit,
            point_orb_adjustments=point_orb_adjustments,
            point_orb_adjustment_strategy=point_orb_adjustment_strategy,
            distribution_method=distribution_method,
            custom_distribution_weights=custom_distribution_weights,
            default_distribution_weights=kerykeion.charts.utils.DEFAULT_WEIGHTED_POINT_WEIGHTS,
            score_active=kerykeion.relationship_score.factory.DISCEPOLO_SCORE_ACTIVE_ASPECTS,
            score_settings_input=(kerykeion.relationship_score.factory.DESTINY_SIGN_POINTS, kerykeion.relationship_score.factory.HIGH_PRECISION_ORBIT_THRESHOLD, kerykeion.relationship_score.factory.MAJOR_ASPECT_POINTS_HIGH_PRECISION, kerykeion.relationship_score.factory.MAJOR_ASPECT_POINTS_STANDARD, kerykeion.relationship_score.factory.MINOR_ASPECT_POINTS, kerykeion.relationship_score.factory.SUN_ASCENDANT_ASPECT_POINTS, kerykeion.relationship_score.factory.MOON_ASCENDANT_ASPECT_POINTS, kerykeion.relationship_score.factory.VENUS_MARS_ASPECT_POINTS, RelationshipScoreFactory.MAJOR_ASPECTS, RelationshipScoreFactory.SCORE_MAPPING),
        )

    @staticmethod
    def create_single_wheel_return_chart_data(return_subject: PlanetReturnModel, active_points: Optional[list[AstrologicalPoint]]=None, active_aspects: Optional[list[ActiveAspect]]=None, *, axis_orb_limit: Optional[float]=None, point_orb_adjustments: Optional[Mapping[str, PointOrbAdjustment]]=None, point_orb_adjustment_strategy: OrbAdjustmentStrategy='max_explicit', distribution_method: ElementQualityDistributionMethod='weighted', custom_distribution_weights: Optional[Mapping[str, float]]=None) -> ChartDataModel:
        """
        Convenience method for creating single wheel planetary return chart data.

        Args:
            return_subject: Planetary return subject
            active_points: Points to include in calculations
            active_aspects: Aspect types and orbs to use. Defaults to the
                predictive set (3° orb) — the conventional return-chart default.
            axis_orb_limit: Optional orb threshold for chart axes (Ascendant,
                Medium_Coeli, Descendant, Imum_Coeli). ``None`` (default) disables it.
            point_orb_adjustments: Per-point orb adjustment table. ``None`` means
                no adjustment — returns use a flat tight orb by convention.
            point_orb_adjustment_strategy: How to combine the two points' adjustments
            distribution_method: Strategy for element/modality weighting
            custom_distribution_weights: Optional overrides for distribution weights

        Returns:
            ChartDataModel: Single wheel return chart data
        """
        return _native.chart_factory_create(
            chart_type="SingleReturnChart",
            first_subject=return_subject,
            second_subject=None,
            active_points=active_points,
            active_aspects=active_aspects,
            include_house_comparison=True,
            include_relationship_score=False,
            axis_orb_limit=axis_orb_limit,
            point_orb_adjustments=point_orb_adjustments,
            point_orb_adjustment_strategy=point_orb_adjustment_strategy,
            distribution_method=distribution_method,
            custom_distribution_weights=custom_distribution_weights,
            default_distribution_weights=kerykeion.charts.utils.DEFAULT_WEIGHTED_POINT_WEIGHTS,
            score_active=kerykeion.relationship_score.factory.DISCEPOLO_SCORE_ACTIVE_ASPECTS,
            score_settings_input=(kerykeion.relationship_score.factory.DESTINY_SIGN_POINTS, kerykeion.relationship_score.factory.HIGH_PRECISION_ORBIT_THRESHOLD, kerykeion.relationship_score.factory.MAJOR_ASPECT_POINTS_HIGH_PRECISION, kerykeion.relationship_score.factory.MAJOR_ASPECT_POINTS_STANDARD, kerykeion.relationship_score.factory.MINOR_ASPECT_POINTS, kerykeion.relationship_score.factory.SUN_ASCENDANT_ASPECT_POINTS, kerykeion.relationship_score.factory.MOON_ASCENDANT_ASPECT_POINTS, kerykeion.relationship_score.factory.VENUS_MARS_ASPECT_POINTS, RelationshipScoreFactory.MAJOR_ASPECTS, RelationshipScoreFactory.SCORE_MAPPING),
        )

    @staticmethod
    def create_progression_chart_data(natal_subject: AstrologicalSubjectModel, progressed_subject: AstrologicalSubjectModel, active_points: Optional[list[AstrologicalPoint]]=None, active_aspects: Optional[list[ActiveAspect]]=None, include_house_comparison: bool=True, *, axis_orb_limit: Optional[float]=None, point_orb_adjustments: Optional[Mapping[str, PointOrbAdjustment]]=None, point_orb_adjustment_strategy: OrbAdjustmentStrategy='max_explicit', distribution_method: ElementQualityDistributionMethod='weighted', custom_distribution_weights: Optional[Mapping[str, float]]=None) -> ChartDataModel:
        """
        Convenience method for creating secondary progression chart data.

        Produces a dual-wheel chart with the natal chart as the inner ring
        and the day-for-a-year progressed chart as the outer ring.

        Args:
            natal_subject: The natal AstrologicalSubjectModel (inner ring).
            progressed_subject: The progressed AstrologicalSubjectModel (outer ring),
                typically from ``SecondaryProgressionFactory.compute()``.
            active_points: Points to include in calculations.
            active_aspects: Aspect types and orbs to use.
            include_house_comparison: Whether to include house overlay analysis.
            axis_orb_limit: Optional orb limit for axis aspects.
            point_orb_adjustments: Per-point orb adjustment table. ``None`` means
                no adjustment — progressions use a flat tight orb.
            point_orb_adjustment_strategy: How to combine the two points' adjustments
            distribution_method: Strategy for element/modality weighting.
            custom_distribution_weights: Optional overrides for distribution weights.

        Returns:
            ChartDataModel: Dual-wheel progression chart data.
        """
        return _native.chart_factory_create(
            chart_type="Progression",
            first_subject=natal_subject,
            second_subject=progressed_subject,
            active_points=active_points,
            active_aspects=active_aspects,
            include_house_comparison=include_house_comparison,
            include_relationship_score=False,
            axis_orb_limit=axis_orb_limit,
            point_orb_adjustments=point_orb_adjustments,
            point_orb_adjustment_strategy=point_orb_adjustment_strategy,
            distribution_method=distribution_method,
            custom_distribution_weights=custom_distribution_weights,
            default_distribution_weights=kerykeion.charts.utils.DEFAULT_WEIGHTED_POINT_WEIGHTS,
            score_active=kerykeion.relationship_score.factory.DISCEPOLO_SCORE_ACTIVE_ASPECTS,
            score_settings_input=(kerykeion.relationship_score.factory.DESTINY_SIGN_POINTS, kerykeion.relationship_score.factory.HIGH_PRECISION_ORBIT_THRESHOLD, kerykeion.relationship_score.factory.MAJOR_ASPECT_POINTS_HIGH_PRECISION, kerykeion.relationship_score.factory.MAJOR_ASPECT_POINTS_STANDARD, kerykeion.relationship_score.factory.MINOR_ASPECT_POINTS, kerykeion.relationship_score.factory.SUN_ASCENDANT_ASPECT_POINTS, kerykeion.relationship_score.factory.MOON_ASCENDANT_ASPECT_POINTS, kerykeion.relationship_score.factory.VENUS_MARS_ASPECT_POINTS, RelationshipScoreFactory.MAJOR_ASPECTS, RelationshipScoreFactory.SCORE_MAPPING),
        )
