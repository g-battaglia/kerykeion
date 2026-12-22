# -*- coding: utf-8 -*-
"""
Midpoint analysis factory.

A *midpoint* between two zodiacal points is the longitude that lies exactly
half-way between them on the shorter arc — for example, the midpoint of
Sun at 10° Aries (10°) and Moon at 20° Gemini (80°) is 45° = 15° Taurus.
Cosmobiology and Uranian/Hamburg-school astrology treat midpoints as
sensitive *axes*: when a third point crosses one, the energies of the
defining pair are activated.

This module computes:

- The midpoint of every unordered pair of active points.
- The 90°-modulus position of each midpoint (for cosmobiology dial work).
- Optional *aspects to midpoint* — i.e. which other active points form
  a configured aspect with the midpoint within the configured orb.

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

# Preserve Source import order and live imported aliases used by native policies.
# ruff: noqa: I001, E501

from kerykeion import _native
from kerykeion.predictive import utils as predictive_utils
from typing import List, Optional, Sequence, cast  # noqa: F401

from pydantic import Field  # noqa: F401
from kerykeion.utilities.core import normalize_degree  # noqa: F401
from kerykeion.schemas.models import SubscriptableBaseModel  # noqa: F401

from kerykeion.aspects.utils import get_aspect_from_two_points  # noqa: F401
from kerykeion.schemas.literals import SIGN_CODES, SignNumbers  # noqa: F401
from kerykeion.schemas.models import AstrologicalSubjectModel, KerykeionPointModel  # noqa: F401
from kerykeion.predictive.utils import gather_active_points, build_aspect_settings  # noqa: F401
from kerykeion.utilities.core import circular_mean, get_planet_house, HOUSE_FIELD_NAMES  # noqa: F401


class MidpointAspectModel(SubscriptableBaseModel):
    """An aspect formed between a midpoint and a third active point."""

    point_name: str = Field(description="Name of the third point that aspects the midpoint.")
    point_abs_pos: float = Field(description="Absolute zodiacal longitude of the third point (0-360).")
    aspect: str = Field(description="Aspect name (conjunction, trine, square, ...).")
    aspect_degrees: int = Field(description="Exact aspect angle in degrees.")
    orb: float = Field(description="Orb (deviation from exact aspect) in degrees.")


class MidpointModel(SubscriptableBaseModel):
    """The midpoint of two zodiacal points plus optional aspect activations."""

    point_a: str = Field(description="Name of the first point.")
    point_b: str = Field(description="Name of the second point.")
    point_a_abs_pos: float = Field(description="Absolute longitude of point A (0-360).")
    point_b_abs_pos: float = Field(description="Absolute longitude of point B (0-360).")
    midpoint_abs_pos: float = Field(description="Midpoint longitude on the shorter arc (0-360).")
    midpoint_sign: str = Field(description="Three-letter zodiac sign code (Ari, Tau, ...).")
    midpoint_position: float = Field(description="Position within the sign in degrees (0-30).")
    midpoint_modulus_90: float = Field(
        description="90° dial position (longitude % 90), used by cosmobiology and Uranian astrology.",
    )
    aspects_to_midpoint: List[MidpointAspectModel] = Field(
        default_factory=list,
        description="Active points that form a configured aspect with this midpoint.",
    )


class MidpointFactory:
    """Compute the full midpoint table of an :class:`AstrologicalSubjectModel`.

    Example::

        from kerykeion import AstrologicalSubjectFactory, MidpointFactory

        subject = AstrologicalSubjectFactory.from_birth_data(
            "John", 1990, 6, 15, 14, 30,
            lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False,
        )
        midpoints = MidpointFactory.compute(subject)
        for m in midpoints:
            print(f"{m.point_a}/{m.point_b}: {m.midpoint_position:.2f}° {m.midpoint_sign}"
                  f" (90° dial: {m.midpoint_modulus_90:.2f}°)")
            for a in m.aspects_to_midpoint:
                print(f"   activated by {a.point_name} ({a.aspect}, orb {a.orb:.2f}°)")
    """



    @staticmethod
    def compute(
        subject: AstrologicalSubjectModel,
        *,
        active_points: Optional[Sequence[str]] = None,
        compute_aspects: bool = True,
        aspect_orb: float = 1.0,
        aspects: Optional[Sequence[str]] = None,
    ) -> List[MidpointModel]:
        """Compute every pairwise midpoint and (optionally) its aspect activations.

        Args:
            subject: The natal / event chart to analyse.
            active_points: Names of the points to use as midpoint constituents.
                Defaults to :data:`DEFAULT_PREDICTIVE_POINTS`.
            compute_aspects: If ``True`` (default) also compute the list of
                third points that aspect each midpoint within ``aspect_orb``.
            aspect_orb: Orb in degrees for aspect-to-midpoint detection.
            aspects: Optional whitelist of aspect names to consider. If
                ``None``, every aspect in
                ``DEFAULT_CHART_ASPECTS_SETTINGS`` is allowed.

        Returns:
            A list of :class:`MidpointModel` covering every unordered pair of
            requested points. The order is deterministic: the input order of
            ``active_points`` (or the default tuple) drives the iteration.
        """
        return _native.midpoint_compute(
            subject=subject,
            active=active_points,
            enabled=compute_aspects,
            orb=aspect_orb,
            filter=aspects,
            defaults=predictive_utils.DEFAULT_PREDICTIVE_POINTS,
            table=predictive_utils.DEFAULT_CHART_ASPECTS_SETTINGS,
            signs=SIGN_CODES,
            class_=MidpointModel,
            aspect_class=MidpointAspectModel,
        )

    @staticmethod
    def compute_active_midpoint_points(
        subject: AstrologicalSubjectModel,
        pair_names: Sequence[str],
    ) -> List[KerykeionPointModel]:
        """Materialize midpoints requested by name as :class:`KerykeionPointModel`
        entries so the chart drawer can render them like ordinary active points.

        Args:
            subject: The natal subject the midpoints are computed against.
            pair_names: Pair identifiers in the ``"A_B"`` form, where ``A`` and
                ``B`` are canonical active-point names (e.g. ``"Sun_Moon"``,
                ``"Mercury_Venus"``, ``"Sun_True_North_Lunar_Node"``).

        Returns:
            One :class:`KerykeionPointModel` per resolved pair, with
            ``name='A_B_Midpoint'``, ``point_type='Midpoint'`` and sign/element/
            quality/house derived from the midpoint longitude on the shorter
            arc. Unknown pairs are silently skipped.
        """
        return _native.midpoint_active(
            subject=subject,
            pairs=pair_names,
            house_fields=HOUSE_FIELD_NAMES,
            class_=KerykeionPointModel,
        )
