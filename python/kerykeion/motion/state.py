# -*- coding: utf-8 -*-
"""Per-point motion-state classification.

Classifies a body's instantaneous ecliptic speed against its mean daily
motion: stationary (inside a band around zero speed), retrograde (negative),
slow (below 80%), fast (above 120%), or average. The thresholds are the common
convention used by chart tables that flag "fast"/"slow"/"station" planets.

A station is reported as one of two distinct events whenever the caller can
supply a second speed sample: ``stationary_retrograde`` (the body slows,
stops and turns backwards) and ``stationary_direct`` (it slows, stops and
resumes forward motion). The two are read very differently, and the sign of
the speed alone cannot tell them apart — both stations are approached from
one side and left on the other. What separates them is the *trend*: speed
falling through the band means the retrograde phase is opening, speed rising
through it means the retrograde phase is closing. Without a second sample the
generic ``stationary`` is returned rather than a guess.

Mean motions are geocentric values, so the classification is only attached
for Earth-centred perspectives — a heliocentric speed measured against a
geocentric mean would be meaningless (and nothing is ever retrograde there).

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from typing import Callable, Optional

from kerykeion import _native
from kerykeion.schemas.literals import MotionState

__all__ = [
    "MEAN_DAILY_MOTION_DEGREES",
    "STATION_TREND_DELTA_DAYS",
    "classify_motion_state",
]

MEAN_DAILY_MOTION_DEGREES: dict[str, float] = _native.MEAN_DAILY_MOTION_DEGREES
STATIONARY_FRACTION = _native.STATIONARY_FRACTION
SLOW_FRACTION = _native.SLOW_FRACTION
FAST_FRACTION = _native.FAST_FRACTION
STATION_TREND_DELTA_DAYS = _native.STATION_TREND_DELTA_DAYS


def classify_motion_state(
    point_name: str,
    speed: Optional[float],
    *,
    speed_sampler: Optional[Callable[[float], Optional[float]]] = None,
) -> Optional[MotionState]:
    """Motion state of ``point_name`` moving at ``speed`` degrees/day.

    Returns ``None`` for bodies without a tabulated mean motion (nodes,
    asteroids, fixed stars, house cusps) or when the speed is unknown —
    absence of a claim, never a guess.

    ``speed_sampler`` is called with a day offset and returns the body's
    speed there. It is consulted only for a body already inside the
    stationary band, so the extra ephemeris call costs nothing on the
    overwhelming majority of charts. When it is absent, returns ``None``, or
    reports an unchanged speed, the station is reported as the generic
    ``stationary``.

    Example:
        >>> classify_motion_state("Mercury", -0.5)
        'retrograde'
        >>> classify_motion_state("Mercury", 0.05)
        'stationary'
        >>> classify_motion_state("Mercury", 0.05, speed_sampler=lambda days: -0.1)
        'stationary_retrograde'
        >>> classify_motion_state("Mercury", -0.05, speed_sampler=lambda days: 0.1)
        'stationary_direct'
        >>> classify_motion_state("Moon", 14.5)
        'average'
    """
    return _native.motion_policy(name=point_name, speed=speed, sampler=speed_sampler)
