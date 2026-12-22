# -*- coding: utf-8 -*-
# ruff: noqa: F401 -- original imports are public aliases read by native policy.
"""Longitudinal and declination aspects within one chart or between two charts.

Entry points: ``AspectsFactory.single_chart_aspects`` / ``dual_chart_aspects``
(plus the declination variants). See
https://www.kerykeion.net/python-library/docs/v6/aspects for the full reference.

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

import logging

from kerykeion import _native
import math
from typing import Any, Callable, Mapping, Sequence, Union, List, Optional, cast

from kerykeion.astrological_subject.factory import AstrologicalSubjectFactory, OPPOSITE_PAIRS
from kerykeion.aspects.utils import (
    get_aspect_from_two_points,
    get_active_points_list,
    calculate_aspect_movement,
)
from kerykeion.aspects.orb_utils import (
    OrbAdjustmentStrategy,
    PointOrbAdjustment,
    has_aspect_keyed_adjustments,
    resolve_pair_orb_adjustment,
    resolve_pair_orb_adjustments_for_aspects,
    validate_point_orb_adjustments,
)
from kerykeion.schemas.models import (
    AstrologicalSubjectModel,
    AspectModel,
    ActiveAspect,
    CompositeSubjectModel,
    PlanetReturnModel,
    SingleChartAspectsModel,
    DualChartAspectsModel,
)
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.schemas.literals import AstrologicalPoint, AspectMovementType
from kerykeion.settings.config_constants import DEFAULT_ACTIVE_ASPECTS, AXIAL_POINTS
from kerykeion.settings.chart_defaults import (
    DEFAULT_CELESTIAL_POINTS_SETTINGS,
    DEFAULT_CHART_ASPECTS_SETTINGS,
)
from kerykeion.utilities.core import find_common_active_points, require_same_frame


# Axes used for orb filtering. Alias the codebase-wide single source of truth
# (AXIAL_POINTS) so the axis set can never drift from the rest of the package.
AXES_LIST = AXIAL_POINTS

# Geometrically locked opposite pairs, derived from the subject factory's
# OPPOSITE_PAIRS mapping (each derived point is rigidly primary + 180°).
# Within a single chart, any longitudinal aspect between such a pair is an
# artifact (a permanent 0.0-orb opposition), and their shared/mirrored
# declinations likewise produce a permanent parallel or contra-parallel —
# so both calculation paths skip these pairs. Cross-chart pairs (synastry,
# transits, ...) remain meaningful and are NOT skipped.
GEOMETRIC_OPPOSITE_PAIRS: frozenset = frozenset((frozenset(('Descendant', 'Ascendant')), frozenset(('Imum_Coeli', 'Medium_Coeli')), frozenset(('Anti_Vertex', 'Vertex')), frozenset(('Mean_South_Lunar_Node', 'Mean_North_Lunar_Node')), frozenset(('True_South_Lunar_Node', 'True_North_Lunar_Node')), frozenset(('Mean_Priapus', 'Mean_Lilith')), frozenset(('True_Priapus', 'True_Lilith')),))

# Mean/true variants of the same lunar node never separate by more than ~1.75°:
# within a single chart every mean×true node pair reports a permanent
# conjunction (same end) or opposition (opposite ends) — configuration
# artifacts, exactly like the rigid pairs above. Cross-chart pairs (synastry,
# transits) remain meaningful and are NOT skipped.
MEAN_TRUE_NODE_ARTIFACT_PAIRS: frozenset = frozenset((frozenset(('Mean_North_Lunar_Node', 'True_North_Lunar_Node')), frozenset(('Mean_South_Lunar_Node', 'True_South_Lunar_Node')), frozenset(('Mean_North_Lunar_Node', 'True_South_Lunar_Node')), frozenset(('True_North_Lunar_Node', 'Mean_South_Lunar_Node')),))

# Full set of same-chart artifact pairs skipped by the single-chart paths.
SINGLE_CHART_ARTIFACT_PAIRS: frozenset = frozenset((frozenset(('Descendant', 'Ascendant')), frozenset(('Imum_Coeli', 'Medium_Coeli')), frozenset(('Anti_Vertex', 'Vertex')), frozenset(('Mean_South_Lunar_Node', 'Mean_North_Lunar_Node')), frozenset(('True_South_Lunar_Node', 'True_North_Lunar_Node')), frozenset(('Mean_Priapus', 'Mean_Lilith')), frozenset(('True_Priapus', 'True_Lilith')), frozenset(('Mean_North_Lunar_Node', 'True_North_Lunar_Node')), frozenset(('Mean_South_Lunar_Node', 'True_South_Lunar_Node')), frozenset(('Mean_North_Lunar_Node', 'True_South_Lunar_Node')), frozenset(('True_North_Lunar_Node', 'Mean_South_Lunar_Node')),))

# `find_common_active_points` is annotated for AstrologicalPoint literals only,
# but the v6 fixed-star channel mixes plain catalog star names (str) into the
# active-point lists handled here. View the helper through a str-widened
# signature; runtime behavior is unchanged (pure set intersection + sort).


class AspectsFactory:
    """
    Unified factory class for creating both single chart and dual chart aspects analysis.

    This factory provides methods to calculate all aspects within a single chart or
    between two charts. It consolidates the common functionality between different
    types of aspect calculations while providing specialized methods for each type.

    The factory provides both comprehensive and filtered aspect lists based on orb settings
    and relevance criteria.

    Key Features:
        - Calculates aspects within a single chart (natal, returns, composite, etc.)
        - Calculates aspects between two charts (synastry, transits, comparisons, etc.)
        - Filters aspects based on orb thresholds
        - Applies stricter orb limits for chart axes (ASC, MC, DSC, IC)
        - Supports multiple subject types (natal, composite, planetary returns)

    Example:
        >>> # For single chart aspects (natal, returns, etc.)
        >>> johnny = AstrologicalSubjectFactory.from_birth_data("Johnny", 1963, 6, 9, 0, 0, "Owensboro", "US")
        >>> single_chart_aspects = AspectsFactory.single_chart_aspects(johnny)
        >>>
        >>> # For dual chart aspects (synastry, comparisons, etc.)
        >>> john = AstrologicalSubjectFactory.from_birth_data("John", 1990, 1, 1, 12, 0, "London", "GB")
        >>> jane = AstrologicalSubjectFactory.from_birth_data("Jane", 1992, 6, 15, 14, 30, "Paris", "FR")
        >>> dual_chart_aspects = AspectsFactory.dual_chart_aspects(john, jane)
    """

    @staticmethod
    def single_chart_aspects(
        subject: Union[AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel],
        *,
        active_points: Optional[List[AstrologicalPoint]] = None,
        active_aspects: Optional[List[ActiveAspect]] = None,
        axis_orb_limit: Optional[float] = None,
        point_orb_adjustments: Optional[Mapping[str, PointOrbAdjustment]] = None,
        point_orb_adjustment_strategy: OrbAdjustmentStrategy = "max_explicit",
    ) -> SingleChartAspectsModel:
        """
        Create aspects analysis for a single astrological chart.

        This method calculates all astrological aspects (angular relationships)
        within a single chart. Can be used for any type of chart including:
        - Natal charts
        - Planetary return charts
        - Composite charts
        - Any other single chart type

        Args:
            subject: The astrological subject for aspect calculation

        Kwargs:
            active_points: List of points to include in calculations
            active_aspects: List of aspects with their orb settings
            axis_orb_limit: Optional orb threshold applied to chart axes; when None, no special axis filter
            point_orb_adjustments: Optional per-point orb adjustment table (e.g.
                ``{"Sun": 1.5, "Moon": 1.5}``); widens/tightens the base orb when
                a configured point is involved in the aspect. An entry can also
                vary by aspect: ``{"Sun": {"*": 1.5, "conjunction": 3.0}}``
                applies 3.0° to Sun conjunctions and 1.5° to every other Sun
                aspect (``"*"`` is the default for unlisted aspects; without it
                the point is unconfigured for those aspects).
            point_orb_adjustment_strategy: How to combine the two points'
                adjustments (default ``"max_explicit"``)

        Returns:
            SingleChartAspectsModel containing all calculated aspects data

        Raises:
            ValueError: If ``point_orb_adjustments`` contains a non-string key
                or a non-finite adjustment value.
            KerykeionException: If ``axis_orb_limit`` is provided but not a
                finite positive number.

        Note:
            Luminary orbs differ between entry points: this method applies NO
            per-point orb widening by default (``point_orb_adjustments=None``),
            while ``ChartDataFactory`` natal-family charts (natal, synastry,
            composite) default to ``DEFAULT_NATAL_POINT_ORB_ADJUSTMENTS``
            (Sun/Moon +1.5°). The same chart can therefore yield different
            aspect lists depending on the entry point. To reproduce
            ``ChartDataFactory`` output, pass
            ``point_orb_adjustments=DEFAULT_NATAL_POINT_ORB_ADJUSTMENTS``
            (from ``kerykeion.settings.config_constants``).

        Example:
            >>> johnny = AstrologicalSubjectFactory.from_birth_data("Johnny", 1963, 6, 9, 0, 0, "Owensboro", "US")
            >>> chart_aspects = AspectsFactory.single_chart_aspects(johnny)
            >>> print(f"Found {len(chart_aspects.aspects)} aspects")
        """
        return _native.aspect_factory_longitudinal(
            dual=False,
            first=subject,
            second=None,
            active_points=active_points,
            active_aspects=active_aspects,
            axis_orb_limit=axis_orb_limit,
            adjustments=point_orb_adjustments,
            strategy=point_orb_adjustment_strategy,
            first_fixed=False,
            second_fixed=False,
            default_active=DEFAULT_ACTIVE_ASPECTS,
            base_settings=DEFAULT_CHART_ASPECTS_SETTINGS,
            celestial_settings=DEFAULT_CELESTIAL_POINTS_SETTINGS,
            axes=AXES_LIST,
            artifacts=SINGLE_CHART_ARTIFACT_PAIRS,
        )

    @staticmethod
    def dual_chart_aspects(
        first_subject: Union[AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel],
        second_subject: Union[AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel],
        *,
        active_points: Optional[List[AstrologicalPoint]] = None,
        active_aspects: Optional[List[ActiveAspect]] = None,
        axis_orb_limit: Optional[float] = None,
        first_subject_is_fixed: bool = False,
        second_subject_is_fixed: bool = False,
        point_orb_adjustments: Optional[Mapping[str, PointOrbAdjustment]] = None,
        point_orb_adjustment_strategy: OrbAdjustmentStrategy = "max_explicit",
    ) -> DualChartAspectsModel:
        """
        Create aspects analysis between two astrological charts.

        This method calculates all astrological aspects (angular relationships)
        between planets and points in two different charts. Can be used for:
        - Synastry (relationship compatibility)
        - Transit comparisons
        - Composite vs natal comparisons
        - Any other dual chart analysis

        Args:
            first_subject: The first astrological subject
            second_subject: The second astrological subject to compare with the first

        Kwargs:
            active_points: Optional list of celestial points to include in calculations.
                          If None, uses common points between both subjects.
            active_aspects: Optional list of aspect types with their orb settings.
                           If None, uses default aspect configuration.
            axis_orb_limit: Optional orb threshold for chart axes (Ascendant,
                Medium_Coeli, Descendant, Imum_Coeli). When set, aspects involving
                an axis are kept only if their orb is below this limit. The angles
                are time-sensitive points, so the tighter orb is applied uniformly
                to both single-chart and dual-chart (synastry/transit) aspects.
                When ``None`` (default) no axis-specific filtering is performed.
            point_orb_adjustments: Optional per-point orb adjustment table; a
                point's entry is a number or an aspect-keyed mapping with a
                ``"*"`` default (see ``single_chart_aspects``)
            point_orb_adjustment_strategy: How to combine the two points'
                adjustments (default ``"max_explicit"``)

        Returns:
            DualChartAspectsModel: Complete model containing all calculated aspects data,
                                  including both comprehensive and filtered relevant aspects.

        Raises:
            ValueError: If ``point_orb_adjustments`` contains a non-string key
                or a non-finite adjustment value.
            KerykeionException: If the two subjects use different reference
                frames, or ``axis_orb_limit`` is provided but not a finite
                positive number.

        Note:
            Luminary orbs differ between entry points: this method applies NO
            per-point orb widening by default (``point_orb_adjustments=None``),
            while ``ChartDataFactory`` natal-family charts (natal, synastry,
            composite) default to ``DEFAULT_NATAL_POINT_ORB_ADJUSTMENTS``
            (Sun/Moon +1.5°). The same chart pair can therefore yield different
            aspect lists depending on the entry point. To reproduce
            ``ChartDataFactory`` output, pass
            ``point_orb_adjustments=DEFAULT_NATAL_POINT_ORB_ADJUSTMENTS``
            (from ``kerykeion.settings.config_constants``).

        Example:
            >>> john = AstrologicalSubjectFactory.from_birth_data("John", 1990, 1, 1, 12, 0, "London", "GB")
            >>> jane = AstrologicalSubjectFactory.from_birth_data("Jane", 1992, 6, 15, 14, 30, "Paris", "FR")
            >>> synastry = AspectsFactory.dual_chart_aspects(john, jane)
            >>> print(f"Found {len(synastry.aspects)} aspects")
        """
        return _native.aspect_factory_longitudinal(
            dual=True,
            first=first_subject,
            second=second_subject,
            active_points=active_points,
            active_aspects=active_aspects,
            axis_orb_limit=axis_orb_limit,
            adjustments=point_orb_adjustments,
            strategy=point_orb_adjustment_strategy,
            first_fixed=first_subject_is_fixed,
            second_fixed=second_subject_is_fixed,
            default_active=DEFAULT_ACTIVE_ASPECTS,
            base_settings=DEFAULT_CHART_ASPECTS_SETTINGS,
            celestial_settings=DEFAULT_CELESTIAL_POINTS_SETTINGS,
            axes=AXES_LIST,
            artifacts=SINGLE_CHART_ARTIFACT_PAIRS,
        )








    # Legacy methods for temporary backward compatibility
    @staticmethod
    def natal_aspects(
        subject: Union[AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel],
        *,
        active_points: Optional[List[AstrologicalPoint]] = None,
        active_aspects: Optional[List[ActiveAspect]] = None,
        axis_orb_limit: Optional[float] = None,
    ) -> SingleChartAspectsModel:
        """
        Legacy method - use single_chart_aspects() instead.

        .. deprecated::
            Use :meth:`single_chart_aspects` instead. This alias emits a
            DeprecationWarning and will be removed in kerykeion 7.0.0.
        """
        return _native.aspect_factory_alias(
            dual=False,
            first=subject,
            second=None,
            active_points=active_points,
            active_aspects=active_aspects,
            axis_orb_limit=axis_orb_limit,
            default_active=DEFAULT_ACTIVE_ASPECTS,
            base_settings=DEFAULT_CHART_ASPECTS_SETTINGS,
            celestial_settings=DEFAULT_CELESTIAL_POINTS_SETTINGS,
            axes=AXES_LIST,
            artifacts=SINGLE_CHART_ARTIFACT_PAIRS,
        )

    @staticmethod
    def synastry_aspects(
        first_subject: Union[AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel],
        second_subject: Union[AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel],
        *,
        active_points: Optional[List[AstrologicalPoint]] = None,
        active_aspects: Optional[List[ActiveAspect]] = None,
        axis_orb_limit: Optional[float] = None,
    ) -> DualChartAspectsModel:
        """
        Legacy method - use dual_chart_aspects() instead.

        .. deprecated::
            Use :meth:`dual_chart_aspects` instead. This alias emits a
            DeprecationWarning and will be removed in kerykeion 7.0.0.
        """
        return _native.aspect_factory_alias(
            dual=True,
            first=first_subject,
            second=second_subject,
            active_points=active_points,
            active_aspects=active_aspects,
            axis_orb_limit=axis_orb_limit,
            default_active=DEFAULT_ACTIVE_ASPECTS,
            base_settings=DEFAULT_CHART_ASPECTS_SETTINGS,
            celestial_settings=DEFAULT_CELESTIAL_POINTS_SETTINGS,
            axes=AXES_LIST,
            artifacts=SINGLE_CHART_ARTIFACT_PAIRS,
        )

    # =========================================================================
    # DECLINATION ASPECTS (Parallels / Contra-Parallels) — v6.0
    # =========================================================================

    @staticmethod
    def single_chart_declination_aspects(
        subject: Union[AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel],
        *,
        active_points: Optional[List[AstrologicalPoint]] = None,
        orb: float = 1.0,
    ) -> List[AspectModel]:
        """
        Calculate declination-based aspects within a single chart.

        Two points form a **parallel** when their declinations are within *orb*
        degrees of each other (both north or both south of the equator).
        A **contra-parallel** occurs when their declinations are equal in
        magnitude but opposite in sign (one north, one south).

        Args:
            subject: The astrological subject.
            orb: Maximum orb in degrees (default 1.0, standard for declination aspects).
                Must be finite and non-negative.
            active_points: Optional list of points to include. As in the
                longitudinal twin (``single_chart_aspects``), the restriction is
                intersected with ``subject.active_points``.

        Returns:
            List of AspectModel with aspect="parallel" or aspect="contra-parallel".
        """
        return _native.aspect_factory_declination(
            first=subject,
            second=None,
            active_points=active_points,
            orb=orb,
            celestial_settings=DEFAULT_CELESTIAL_POINTS_SETTINGS,
            artifacts=SINGLE_CHART_ARTIFACT_PAIRS,
        )

    @staticmethod
    def dual_chart_declination_aspects(
        first_subject: Union[AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel],
        second_subject: Union[AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel],
        *,
        active_points: Optional[List[AstrologicalPoint]] = None,
        orb: float = 1.0,
    ) -> List[AspectModel]:
        """
        Calculate declination-based aspects between two charts.

        Args:
            first_subject: First astrological subject.
            second_subject: Second astrological subject.
            orb: Maximum orb in degrees (default 1.0). Must be finite and non-negative.
            active_points: Optional list of points to include. As in the
                longitudinal twin (``dual_chart_aspects``), the restriction is
                intersected with each subject's ``active_points``.

        Returns:
            List of AspectModel with aspect="parallel" or aspect="contra-parallel".
        """
        return _native.aspect_factory_declination(
            first=first_subject,
            second=second_subject,
            active_points=active_points,
            orb=orb,
            celestial_settings=DEFAULT_CELESTIAL_POINTS_SETTINGS,
            artifacts=SINGLE_CHART_ARTIFACT_PAIRS,
        )
