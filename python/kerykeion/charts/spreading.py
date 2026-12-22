# -*- coding: utf-8 -*-
"""Spreading labels around a wheel without letting them touch.

Anything drawn at an angle on a chart runs into the same problem: two things
close together in the sky are close together on the page, and at some point
their ink meets. Planets have had an answer for a while — the content-aware
model in :mod:`kerykeion.charts.draw_modern`, whose separations are measured in
a browser. House numbers had none at all, and it showed: at 66°S Placidus puts
"10" and "11" 13px apart at a 14px font, and Campanus manages the same at
Liverpool.

The two cases want the same mathematics and different inputs, so the maths
lives here. :func:`isotonic_non_decreasing` is the pool-adjacent-violators
algorithm both use; :func:`spread_around_wheel` is the whole answer for labels
of one uniform size, which is what a house number is.

Why isotonic regression rather than pushing each collision aside: it is the
placement that minimises total movement subject to the separation, so a tight
cluster is *centred* on where it really is instead of sliding off in whichever
direction the sweep happened to run, and the order is preserved by
construction — which for numbers running 1 to 12 is not a nicety.

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

# The one rule, not a local restatement of it. This module used to carry a
# byte-identical twin, kept local because charts.utils imported spreading and
# not the reverse — an argument that stopped being true when normalize_degree
# moved to utilities.core, which imports nothing from charts at all.
from kerykeion.utilities.core import normalize_degree
from typing import Sequence
from kerykeion import _native

__all__ = ["isotonic_non_decreasing", "spread_around_wheel"]


def isotonic_non_decreasing(values: Sequence[float]) -> list[float]:
    """The closest non-decreasing sequence to *values* in least squares.

    Pool adjacent violators: walk left to right keeping blocks of equal value,
    and whenever a new value would go below the block before it, merge the two
    and give both their mean. What comes out is the unique minimiser of the
    squared distance among all non-decreasing sequences.
    """
    return _native.chart_isotonic(values=values)


def spread_around_wheel(
    angles: Sequence[float],
    min_separation: float,
    half_extents: Sequence[float] | None = None,
) -> list[float]:
    """Angles moved as little as possible so consecutive ones sit apart.

    *angles* are degrees on the wheel in drawing order; the return is the same
    length and the same order, each entry normalised to ``[0, 360)``. An input
    already comfortable is returned unchanged, so a chart with evenly spaced
    houses keeps exactly the placement it had.

    *min_separation* is the room every pair needs, in degrees. Pass
    *half_extents* instead — one figure per label, how far its ink reaches to
    either side along the wheel, in degrees — when the labels are not all the
    same size or do not all face the same way. Then each pair is asked for the
    sum of its own two halves, and *min_separation* becomes a floor under that.

    Why that matters for a wheel: a label is drawn upright while the arc it sits
    on turns. Two labels at the top of the wheel stand side by side and have to
    clear each other's *width*; the same two on the flank stack one above the
    other and only have to clear their *height*. Sizing every pair by the width
    is safe and, on the flanks, a third too generous — enough to walk a crowd of
    house numbers out of the houses they belong to.

    The circle is cut at the widest existing gap before the row is straightened
    out. Cutting anywhere else can split a crowd across the seam, and the
    straight-line algorithm cannot see that its first and last entries are
    neighbours; the widest gap is the one place guaranteed not to be inside a
    crowd. When even the total will not fit — twelve labels wanting more than
    360° between them — the requirement is scaled down to what the circle has,
    which spreads the crowding evenly instead of piling it all at the seam. The
    budget is the circle itself: a crowd with empty wheel beside it is spread,
    not left as it was.
    """
    return _native.chart_spread(
        angles=angles,
        min_separation=min_separation,
        half_extents=half_extents,
    )
