# -*- coding: utf-8 -*-
"""
Low-level scan engine for :class:`MundaneAspectFactory`.

A *mundane* (transiting-to-transiting) aspect perfects at the instant the
signed ecliptic separation between two moving bodies equals the aspect angle.
Unlike the void-of-course engine — where the Moon always outruns every target
and Newton iteration converges safely — a mutual pair of slow planets can have
a relative speed arbitrarily close to zero (e.g. Jupiter–Saturn near mutual
stations), where Newton diverges. This engine therefore samples the signed
separation on a uniform grid and refines every bracketed sign change by
bisection, which is unconditionally convergent.

Grid safety: the fastest relative motion is Moon vs retrograde Mercury,
≈ 16.8°/day → ≈ 4.2° per 6-hour step. The smallest gap between adjacent
signed aspect targets (with the full minor-aspect vocabulary enabled) is 6°
(144° → 150°), so a single step can never jump across two targets. The only
crossing a bracket can hide is a there-and-back excursion around one target,
which requires a relative-motion reversal inside the step — detected via the
endpoint relative speeds and resolved by splitting the interval at its
midpoint (the same probe idea as ``SignIngressFactory._emit_segment``).

Native functions used:
    - ephe.calc_ut(jd, planet_id, iflag)  (iflag includes FLG_SPEED)
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Dict, List, Sequence, Tuple

from kerykeion import _native
from kerykeion.aspects.utils import difdeg2n
from kerykeion.ephemeris_backend.backend import ephe
from kerykeion.schemas.exceptions import KerykeionException


@dataclass(frozen=True)
class MundaneAspectEvent:
    """An exact aspect between two transiting bodies, at a Julian Day (UT)."""

    point_a: str
    point_b: str
    aspect: str
    degrees: float
    julian_day: float


def scan_mundane_aspects(
    start_jd: float,
    end_jd: float,
    bodies: Sequence[Tuple[str, int]],
    aspects: Sequence[Tuple[str, float]],
    iflag: int,
) -> List[MundaneAspectEvent]:
    """Every exact aspect between distinct body pairs within ``[start_jd, end_jd]``.

    Args:
        start_jd: Julian Day (UT) range start.
        end_jd: Julian Day (UT) range end.
        bodies: ``(name, ephemeris_id)`` pairs, already in canonical order —
            each emitted event keeps ``point_a`` = the earlier entry.
        aspects: ``(name, degrees)`` pairs to search for.
        iflag: Ephemeris flags from the enclosing session (includes FLG_SPEED).

    Returns:
        Chronologically ordered, deduplicated events.
    """
    return _native.mundane_scan(
        start=start_jd,
        end=end_jd,
        bodies=bodies,
        aspects=aspects,
        flags=iflag,
        event_class=MundaneAspectEvent,
    )
