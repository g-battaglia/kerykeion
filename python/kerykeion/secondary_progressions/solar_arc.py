# -*- coding: utf-8 -*-
# ruff: noqa: E501, F401, I001
# Source imports/formatting are native namespace declarations and remain observable.
"""
Solar arc directions factory.

The *solar arc* technique is a sibling of secondary progressions: it
takes the difference between the progressed Sun and the natal Sun
("solar arc") and applies that *single* arc — uniformly — to every
natal point. As a result every directed point advances at roughly
1° / year (the Sun's mean rate), and the inter-point geometry of the
natal chart is preserved while contacts to natal positions reveal
yearly themes.

This module returns a structured model rather than an
:class:`AstrologicalSubjectModel`, because the directed positions are
*not* a real ephemeris snapshot — they're a symbolic shift applied to
the natal chart. House cusps and angles in the natal subject stay
untouched; the directed points are the angular images of the natal
points after a uniform forward rotation by the solar arc.

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

from typing import List, Mapping, Optional, Sequence

from pydantic import BaseModel, Field  # noqa: F401  (BaseModel kept for back-compat imports)

from kerykeion.schemas.models import SubscriptableBaseModel

from kerykeion.aspects.utils import get_aspect_from_two_points
from kerykeion.aspects.orb_utils import (
    OrbAdjustmentStrategy,
    PointOrbAdjustment,
    has_aspect_keyed_adjustments,
    resolve_pair_orb_adjustment,
    resolve_pair_orb_adjustments_for_aspects,
    validate_point_orb_adjustments,
)
from kerykeion.schemas import KerykeionException
from kerykeion.schemas.literals import SIGN_CODES
from kerykeion.schemas.models import AstrologicalSubjectModel
from kerykeion.predictive.utils import gather_active_points, build_aspect_settings, PTOLEMAIC_ASPECTS
from kerykeion.utilities.core import normalize_degree
from kerykeion.utilities.core import (
    ANGLE_CUSP_INDEX,
    HOUSE_FIELD_NAMES,
    angle_is_its_cusp,
    get_planet_house,
)

from .factory import DAYS_PER_TROPICAL_YEAR, SecondaryProgressionFactory
import kerykeion.predictive.utils
import kerykeion.secondary_progressions.factory
from kerykeion import _native










class SolarArcDirectedPointModel(SubscriptableBaseModel):
    """A natal point after applying the solar-arc shift."""

    name: str = Field(description="Name of the natal point (Sun, Moon, Mercury, ...).")
    natal_abs_pos: float = Field(description="Natal longitude (0-360).")
    directed_abs_pos: float = Field(description="Directed longitude (0-360) after applying the solar arc.")
    natal_sign: str
    directed_sign: str
    directed_position: float = Field(description="Position within the directed sign (0-30).")
    sign_changed: bool = Field(description="True if the directed position is in a different sign than the natal one.")


class SolarArcDirectedAspectModel(SubscriptableBaseModel):
    """A directed-to-natal aspect — the actionable timing signal."""

    directed_point: str = Field(description="Name of the directed (moving) point.")
    natal_point: str = Field(description="Name of the natal (receiving) point.")
    directed_abs_pos: float
    natal_abs_pos: float
    aspect: str
    aspect_degrees: int
    orb: float


class SolarArcSubjectModel(SubscriptableBaseModel):
    """The full solar-arc result: arc, directed points, directed-to-natal hits."""

    natal_name: str
    target_iso_utc_datetime: str
    solar_arc: float = Field(description="Solar arc in degrees (forward, range [0, 360)).")
    directed_points: List[SolarArcDirectedPointModel] = Field(default_factory=list)
    directed_to_natal_aspects: List[SolarArcDirectedAspectModel] = Field(default_factory=list)


class SolarArcFactory:
    """Compute the solar arc and the directed-to-natal aspect picture
    for an :class:`AstrologicalSubjectModel` at a target moment.

    Example::

        from kerykeion import AstrologicalSubjectFactory, SolarArcFactory

        natal = AstrologicalSubjectFactory.from_birth_data(
            "John", 1990, 6, 15, 14, 30,
            lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False,
        )
        result = SolarArcFactory.compute(
            natal,
            target_iso_utc_datetime="2026-04-25T00:00:00Z",
        )
        print(f"Solar arc: {result.solar_arc:.4f}°")
        for hit in result.directed_to_natal_aspects:
            print(
                f"  {hit.directed_point} ({hit.directed_abs_pos:.2f}°) "
                f"{hit.aspect} natal {hit.natal_point} (orb {hit.orb:.2f}°)"
            )
    """

    @staticmethod
    def compute(
        natal_subject: AstrologicalSubjectModel,
        *,
        target_iso_utc_datetime: Optional[str] = None,
        target_year: Optional[int] = None,
        active_points: Optional[Sequence[str]] = None,
        compute_aspects: bool = True,
        aspect_orb: float = 3.0,
        aspects: Optional[Sequence[str]] = None,
        point_orb_adjustments: Optional[Mapping[str, PointOrbAdjustment]] = None,
        point_orb_adjustment_strategy: OrbAdjustmentStrategy = "max_explicit",
    ) -> SolarArcSubjectModel:
        """Compute the solar arc and directed-to-natal aspect picture.

        Args:
            natal_subject: Fully-built natal :class:`AstrologicalSubjectModel`.
            target_iso_utc_datetime: ISO-8601 UTC timestamp of the target.
                Mutually exclusive with ``target_year``.
            target_year: Convenience: target year (Jan 1 at 00:00 UTC).
                Mutually exclusive with ``target_iso_utc_datetime``.
            active_points: Names of the natal points to direct (the
                "moving" side). Aspect detection checks these directed
                points against the natal subject's own ``active_points``.
                Defaults to :data:`DEFAULT_PREDICTIVE_POINTS`.
            compute_aspects: If ``True`` (default), also compute the list
                of directed-to-natal aspect contacts.
            aspect_orb: Orb in degrees for aspect detection.
            aspects: Optional whitelist of aspect names to detect.
            point_orb_adjustments: Optional per-point orb adjustment table.
                ``None`` (default) means no adjustment — solar arc uses a
                flat, tight orb regardless of which point is involved.
            point_orb_adjustment_strategy: How to combine the two points'
                adjustments when a table is supplied (default ``"max_explicit"``).

        Returns:
            A :class:`SolarArcSubjectModel` describing the arc and every
            directed point + directed-to-natal aspect found.
        """
        # Validate the WHOLE table up front, like the AspectsFactory entry
        # points do: the per-pair resolver only ever validates the leaves it
        # resolves, so a typo'd aspect key or a non-finite leaf outside the
        # selected aspects would otherwise be silently ignored.
        return _native.solar_arc_compute(
            natal=natal_subject,
            iso=target_iso_utc_datetime,
            year=target_year,
            active=active_points,
            enabled=compute_aspects,
            orb=aspect_orb,
            aspects=aspects,
            adjustments=point_orb_adjustments,
            strategy=point_orb_adjustment_strategy,
            days=kerykeion.secondary_progressions.factory.DAYS_PER_TROPICAL_YEAR,
            default_points=kerykeion.predictive.utils.DEFAULT_PREDICTIVE_POINTS,
            ptolemaic=PTOLEMAIC_ASPECTS,
            aspect_table=kerykeion.predictive.utils.DEFAULT_CHART_ASPECTS_SETTINGS,
            result_type=SolarArcSubjectModel,
        )


    # Names of point fields whose abs_pos must be shifted by the solar arc
    # when building a directed AstrologicalSubjectModel. The four angles
    # (Asc/MC/Desc/IC) ARE directed — solar-arc-directed angles are a standard
    # technique and compute()'s aspect list (which uses DEFAULT_PREDICTIVE_POINTS,
    # including Ascendant/Medium_Coeli) reports directed-angle contacts, so the
    # directed subject must place the angles where those aspects point. Only the
    # house CUSPS stay on the natal frame (they define the biwheel's house grid).

    @staticmethod
    def compute_directed_subject(
        natal_subject: AstrologicalSubjectModel,
        *,
        target_iso_utc_datetime: Optional[str] = None,
        target_year: Optional[int] = None,
    ) -> AstrologicalSubjectModel:
        """Return a copy of ``natal_subject`` with every directable point
        shifted forward by the solar arc.

        The four angles (Asc/MC/Desc/IC) ARE directed, consistent with
        :meth:`compute`, whose aspect list reports directed-angle contacts.
        Only the house CUSPS stay on the natal frame (they define the biwheel's
        house grid): inner ring = natal, outer ring = directed, houses fixed.
        Directed speeds are in degrees per real-time day, shared by all points;
        natal planetary motion-state classifications are cleared.
        """
        return _native.solar_arc_directed(
            natal=natal_subject,
            iso=target_iso_utc_datetime,
            year=target_year,
            mapping_days=kerykeion.secondary_progressions.factory.DAYS_PER_TROPICAL_YEAR,
            speed_days=DAYS_PER_TROPICAL_YEAR,
        )
