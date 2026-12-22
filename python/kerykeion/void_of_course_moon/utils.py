# -*- coding: utf-8 -*-
"""
Low-level engine for :class:`VoidOfCourseMoonFactory`.

The Moon is *void of course* from the instant it perfects its last exact
Ptolemaic aspect to a traditional planet, while still in its current sign, until
it ingresses into the next sign. Determining this requires (a) the Moon's sign
ingress time and (b) the time of every exact aspect the Moon makes within the
sign.

Rather than scanning time step by step, this module exploits a structural fact:
the Moon is by far the fastest classical body, so its ecliptic longitude relative
to any other planet increases monotonically across a single sign (~2-2.5 days).
That lets us seed each event analytically (assuming locally linear motion) and
then refine it to arc-second precision with a couple of Newton iterations against
real ``ephe.calc_ut`` longitudes. The cost is a few dozen single-body position
lookups — no full astrological subject is ever built.
"""

from __future__ import annotations

from dataclasses import dataclass
from datetime import datetime
from typing import Optional

from kerykeion import _native
from kerykeion.aspects.utils import difdeg2n
from kerykeion.ephemeris_backend.backend import ephe
from kerykeion.schemas.literals import VocAspectName, VocTargetPlanet
from kerykeion.settings.config_constants import POINT_NUMBER_MAP
from kerykeion.sun_times.utils import julian_day_to_utc
from kerykeion.utilities.core import datetime_to_julian

# Traditional aspecting bodies (the Moon itself is excluded).
VOC_BODIES: tuple[VocTargetPlanet, ...] = ("Sun", "Mercury", "Venus", "Mars", "Jupiter", "Saturn")

# The five Ptolemaic (major) aspects considered for perfection: (name, degrees).
PTOLEMAIC_ASPECTS: tuple[tuple[VocAspectName, float], ...] = (
    ("conjunction", 0.0),
    ("sextile", 60.0),
    ("square", 90.0),
    ("trine", 120.0),
    ("opposition", 180.0),
)

@dataclass(frozen=True)
class AspectEvent:
    """An exact aspect the Moon perfects to another body, with its UTC moment."""

    planet: VocTargetPlanet
    aspect: VocAspectName
    degrees: float
    exact_time: datetime


@dataclass(frozen=True)
class VoidOfCourseResult:
    """Outcome of a void-of-course computation (sign indices are 0=Aries…11=Pisces)."""

    is_void_of_course: bool
    moon_sign_index: int
    next_sign_index: int
    ingress: datetime
    void_start: datetime
    void_end: datetime
    last_aspect: Optional[AspectEvent]
    next_aspect: Optional[AspectEvent]


@dataclass(frozen=True)
class VoidWindow:
    """One complete void-of-course window (sign indices are 0=Aries…11=Pisces)."""

    moon_sign_index: int
    next_sign_index: int
    void_start: datetime
    void_end: datetime  # = the ingress instant
    last_aspect: Optional[AspectEvent]  # None for a whole-sign void


def compute_void_windows(start_jd: float, end_jd: float, iflag: int) -> list[VoidWindow]:
    """Every void-of-course window intersecting ``[start_jd, end_jd]``.

    Walks the Moon sign by sign (~13.7 spans per month): for each span, the
    last exact Ptolemaic aspect perfected inside the sign opens the void, the
    sign ingress closes it. A sign with no aspect at all yields a whole-sign
    void (rare, but real). Windows are returned **unclipped** — a window may
    start before ``start_jd`` or end after ``end_jd``; the caller decides how
    to render the overhang.

    Args:
        start_jd: Julian Day (UT) range start.
        end_jd: Julian Day (UT) range end.
        iflag: Ephemeris flags from the enclosing session (includes FLG_SPEED).
    """
    return _native.voc_compute_windows(
        start=start_jd,
        end=end_jd,
        flags=iflag,
        bodies=VOC_BODIES,
        aspects=PTOLEMAIC_ASPECTS,
        event_class=AspectEvent,
        window_class=VoidWindow,
    )


def compute_void_of_course(moment_utc: datetime, iflag: int) -> VoidOfCourseResult:
    """
    Compute the Moon's void-of-course state at a UTC instant.

    Args:
        moment_utc: The moment to evaluate, as a timezone-aware UTC ``datetime``.
        iflag: Ephemeris calculation flags (``ephe.FLG_SWIEPH | ephe.FLG_SPEED``,
            plus ``ephe.FLG_SIDEREAL`` for sidereal zodiacs; the sidereal mode must
            already be configured via ``ephe.set_sid_mode``).

    Returns:
        VoidOfCourseResult: ingress, void window, and the framing aspects.
    """
    return _native.voc_compute_moment(
        value=moment_utc,
        flags=iflag,
        bodies=VOC_BODIES,
        aspects=PTOLEMAIC_ASPECTS,
        event_class=AspectEvent,
        result_class=VoidOfCourseResult,
    )
