# -*- coding: utf-8 -*-
"""
Per-point orb adjustment resolver.

Astrological practice varies the orb of an aspect depending on which points
form it — most commonly, a wider orb when the Sun or Moon is involved. This
module resolves a single additive orb adjustment for a *pair* of points from
a per-point adjustment table.

The resolver only looks at points that are *explicitly* present in the table.
Missing points are not treated as ``0.0`` until after the explicit values are
collected — this is what makes negative adjustments behave correctly. For
example, with ``{"Pluto": -2.0}`` and the pair ``(Pluto, Saturn)``, the
``max_explicit`` strategy resolves to ``-2.0`` (only Pluto is configured), so
the effective orb is tightened. A naive ``max(adj_a, adj_b)`` over defaulted
values would yield ``max(-2.0, 0.0) == 0.0`` and silently drop the tightening.

A table entry can also vary by aspect. Instead of a single number, a point may
carry a mapping of aspect name → adjustment, with ``"*"`` as the default for
aspects not listed::

    {
        "Sun": 1.5,                              # every aspect
        "Moon": {"*": 1.5, "conjunction": 3.0},  # 3.0 for conjunctions, 1.5 otherwise
        "Ascendant": {"conjunction": -3.0},      # configured ONLY for conjunctions
    }

The explicit-only philosophy carries over per aspect: without a ``"*"`` key, a
point is *unconfigured* for the aspects it does not list (not ``0.0``), so a
trine to the Ascendant above resolves exactly as if the Ascendant were absent
from the table.

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

import logging
import math
from numbers import Real
from typing import Iterable, Literal, Mapping, Optional, Union, get_args

from kerykeion.schemas.literals import AspectName
from kerykeion import _native


OrbAdjustmentStrategy = Literal["max_explicit", "min_explicit", "sum", "none"]
# How to combine the orb adjustments of the two points in a pair.
#
# - ``max_explicit``: widest configured adjustment wins (reproduces the classic
#   "if either point is a luminary, use the luminary orb" rule). Default.
# - ``min_explicit``: tightest configured adjustment wins.
# - ``sum``: adjustments of both configured points are added together.
# - ``none``: adjustments are disabled (always resolves to ``0.0``).

PointOrbAdjustment = Union[float, Mapping[str, float]]
# A point's entry in an orb adjustment table.
#
# Either a single number (an additive delta applied to every aspect's base orb)
# or a mapping of aspect name → delta with the optional ``"*"`` key acting as
# the default for aspects not listed. ``number`` and ``{"*": number}`` are
# equivalent.

ASPECT_ORB_WILDCARD = "*"
# The aspect-map key that supplies the default delta for unlisted aspects.

# Known aspect names, used to flag probable typos in aspect-keyed adjustment
# maps. A warning, not an error — mirroring how active_aspects treats unknown
# names — so a table can be shared across configurations that enable
# different aspect sets.




def validate_point_orb_adjustments(
    point_orb_adjustments: Optional[Mapping[str, PointOrbAdjustment]],
) -> None:
    """Validate every configured per-point orb adjustment once, up front.

    Accepts both entry forms: a plain number, or an aspect-keyed mapping
    (``{"conjunction": 3.0, "*": 1.5}``). Unknown aspect names in a mapping
    log a warning rather than raising — consistent with how unknown
    ``active_aspects`` names are treated — since the key may belong to an
    aspect set this configuration simply does not enable.
    """
    return _native.orb_validate_table(value=point_orb_adjustments)


def lookup_point_adjustment(
    adjustment: Optional[PointOrbAdjustment],
    aspect_name: Optional[str] = None,
) -> Optional[float]:
    """Resolve one point's table entry for a specific aspect.

    Args:
        adjustment: The point's entry — a number, an aspect-keyed mapping, or
            ``None`` when the point is not in the table.
        aspect_name: The aspect being evaluated. ``None`` means "no aspect
            context": aspect-keyed mappings then fall back to their ``"*"``
            entry only, so legacy callers see per-aspect overrides as if they
            were not there.

    Returns:
        The resolved delta, or ``None`` when the point is unconfigured for
        this aspect (a missing point, an aspect absent from a mapping without
        ``"*"``, or an empty mapping). ``None`` is deliberately distinct from
        ``0.0`` — see the module docstring.

    Note:
        No finiteness validation happens here; callers validate the resolved
        value (``resolve_pair_orb_adjustment``) or the whole table up front
        (``validate_point_orb_adjustments``).
    """
    return _native.orb_lookup_point(value=adjustment, aspect=aspect_name)


def has_aspect_keyed_adjustments(
    point_orb_adjustments: Optional[Mapping[str, PointOrbAdjustment]],
) -> bool:
    """Return whether any table entry varies by aspect (is a mapping).

    Callers use this once per calculation to decide between the scalar
    fast path (one resolve per pair) and the per-aspect path (one resolve
    per pair per aspect in play).
    """
    return _native.orb_has_aspect_entries(value=point_orb_adjustments)




def resolve_pair_orb_adjustments_for_aspects(
    first_name: str,
    second_name: str,
    point_orb_adjustments: Optional[Mapping[str, PointOrbAdjustment]],
    strategy: OrbAdjustmentStrategy,
    aspect_names: Iterable[str],
) -> dict:
    """Resolve a pair's adjustment for each named aspect.

    Returns a plain ``{aspect_name: delta}`` dict — the ``"*"`` wildcard and
    the combination strategy are fully collapsed here, so the result can be
    fed directly to ``get_aspect_from_two_points`` as a per-aspect
    ``extra_orb``.
    """
    return _native.orb_resolve_aspects(
        first=first_name,
        second=second_name,
        value=point_orb_adjustments,
        strategy_name=strategy,
        names=aspect_names,
    )


def resolve_pair_orb_adjustment(
    first_name: str,
    second_name: str,
    point_orb_adjustments: Optional[Mapping[str, PointOrbAdjustment]],
    strategy: OrbAdjustmentStrategy = "max_explicit",
    *,
    aspect_name: Optional[str] = None,
) -> float:
    """Resolve the additive orb adjustment for a pair of points.

    Args:
        first_name: Name of the first point (e.g. ``"Sun"``).
        second_name: Name of the second point.
        point_orb_adjustments: Mapping of point name → orb adjustment in
            degrees. Each entry is either a number or an aspect-keyed mapping
            (see :data:`PointOrbAdjustment`). ``None`` or empty disables
            adjustments.
        strategy: How to combine the two points' adjustments. See
            :data:`OrbAdjustmentStrategy`.
        aspect_name: The aspect the pair is being evaluated for. When ``None``
            (the default, and the behavior of every pre-existing caller),
            aspect-keyed entries resolve through their ``"*"`` key only.

    Returns:
        The orb adjustment in degrees to add to the aspect's base orb.
        ``0.0`` when no point in the pair is configured (for this aspect).

    Raises:
        ValueError: If ``strategy`` is not a recognised
            :data:`OrbAdjustmentStrategy` value.
    """
    # Validated *before* any early return so the error surfaces even when the
    # table is empty or the pair is unconfigured.
    return _native.orb_resolve_pair(
        first=first_name,
        second=second_name,
        value=point_orb_adjustments,
        strategy_name=strategy,
        aspect=aspect_name,
    )


# Binding identity metadata: only these published delegates admit native fast paths.
