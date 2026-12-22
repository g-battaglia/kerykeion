"""The ``kr:`` metadata vocabulary the chart SVGs carry — emitters and parsers.

Every rendered celestial point is a ``<g kr:node="ChartPoint" ...>`` rotated to
its display angle, and every tether line a ``<g kr:node="Indicator" ...>``
rotated to the point's true angle. Downstream code — the displacement report,
the decluttering tests, focus tooling, the web frontend — reads positions back
out of the SVG through those attributes, and for a while each consumer carried
its own copy of the parsing grammar: three regexes that had to change in
lockstep whenever the serializer touched attribute order or angle formatting.
This module is the one copy they now share.

It is also where the state attributes are *written*. Three serializers draw
celestial points (classic primary, classic secondary, modern), and an attribute
that only two of them emit is worse than one none of them emit: a consumer
cannot tell a body that has no such state from a chart style that forgot to say
so. ``point_state_attributes`` is the single sentence all three speak.

Attribute names are lowercase letters only, with no separators. Consumers match
them with a general pattern rather than an allow-list — the web frontend
rewrites ``kr:name`` to ``data-kr-name`` through ``/\\bkr:([a-zA-Z]+)=/`` before
sanitizing — so a name carrying an underscore or a digit would be dropped in
silence rather than rejected loudly.

The parsing grammar is deliberately tolerant of attribute order and of single or
double quotes; it is pinned to the one thing all serializer paths guarantee, the
``rotate(-ANGLE 50.0 50.0)`` transform in the wheel-local frame.

@module kerykeion.charts.svg_metadata
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Optional

from kerykeion import _native
from kerykeion.charts.utils import escape_svg_text


def point_state_attributes(point: object) -> str:
    """The ``kr:`` attributes describing *point*'s physical state.

    Returns a leading-space-prefixed run of attributes ready to splice into a
    ChartPoint tag, or the empty string when the point states none of them.

    An attribute is emitted only when the model actually carries the value:
    silence means "this chart does not compute it" (motion state and
    out-of-bounds are geocentric-only, magnitude belongs to fixed stars),
    which is a different claim from a value of zero or false. ``kr:oob``
    goes further and appears only when the body IS out of bounds, matching
    ``kr:retrograde``: the exception is worth marking, the rule is not.
    """
    return _native.svg_point_state(point=point)


@dataclass(frozen=True)
class ChartPointTag:
    """One rendered celestial point, as the SVG describes it."""

    slug: str
    horoscope: str  #: owning ring: "0" (single chart / dual inner) or "1" (dual outer)
    display_angle: float  #: wheel angle the point is drawn at, after decluttering
    sign: Optional[str]
    sign_position: Optional[float]
    retrograde: bool
    motion_state: Optional[str] = None
    speed: Optional[float] = None
    declination: Optional[float] = None
    out_of_bounds: bool = False
    #: Every angle the point stands on, closest first, as ``(angle, degrees)``.
    #: Empty when it stands on none — near the poles it can stand on two.
    angularities: tuple[tuple[str, float], ...] = ()
    stellium: Optional[str] = None  #: house whose stellium the point belongs to
    magnitude: Optional[float] = None  #: fixed stars: catalogue brightness
    near_point: Optional[str] = None  #: discovery stars: the point that surfaced it
    orb: Optional[float] = None  #: discovery stars: arc to that point


@dataclass(frozen=True)
class IndicatorTag:
    """One tether line, anchored at its point's true wheel angle."""

    slug: str
    horoscope: str
    true_angle: float


def parse_chart_points(svg: str) -> list[ChartPointTag]:
    """Every ChartPoint group in *svg*, in document order."""
    return _native.svg_metadata_points(svg=svg)


def parse_indicators(svg: str) -> list[IndicatorTag]:
    """Every Indicator group in *svg*, in document order."""
    return _native.svg_metadata_indicators(svg=svg)
