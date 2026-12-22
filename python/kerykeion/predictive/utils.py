# -*- coding: utf-8 -*-
"""
Shared helpers for predictive factories (midpoints, solar arcs, etc.).

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

# Preserve Source import order and live imported aliases used by native policies.
# ruff: noqa: I001, E501

from datetime import date  # noqa: F401
from kerykeion import _native
from typing import Iterable, List, Optional, Sequence  # noqa: F401

from kerykeion.schemas import KerykeionException  # noqa: F401
from kerykeion.schemas.models import AstrologicalSubjectModel, KerykeionPointModel  # noqa: F401
from kerykeion.settings.chart_defaults import DEFAULT_CHART_ASPECTS_SETTINGS, DEFAULT_PREDICTIVE_POINTS  # noqa: F401

PTOLEMAIC_ASPECTS: tuple[str, ...] = (
    "conjunction", "opposition", "trine", "sextile", "square",
)


def is_iso_date_only(value: str) -> bool:
    """Return whether *value* is an ISO date with no time component.

    ``datetime.fromisoformat`` accepts any single character as the date/time
    separator, not only ``T`` or a space. Parsing as ``date`` is therefore the
    reliable way to decide whether an end bound should be widened through the
    end of its UTC day.
    """
    return _native.predictive_is_iso_date_only(value=value)


def validate_julian_bounds(start_jd: float, end_jd: float) -> None:
    """Reject non-finite Julian Day bounds before a predictive scan.

    ``NaN`` makes ordering comparisons false and can otherwise turn an invalid
    request into a plausible empty collection. Infinite bounds can escape later
    as backend or datetime-conversion errors. Keeping the check shared gives all
    range factories the same public contract.

    Only finiteness is checked — ordering is not: an inverted range
    (``start_jd > end_jd``) is a valid request that scans nothing.
    """
    return _native.predictive_validate_bounds(start=start_jd, end=end_jd)


def validate_julian_day(julian_day: float, *, name: str = "julian_day") -> None:
    """Reject a non-finite Julian Day before calculation or empty fast paths."""
    return _native.predictive_validate_day(value=julian_day, name=name)


def jd_to_ymd_hms(jd: float, cal: Optional[int] = None) -> tuple[int, int, int, int, int, int]:
    """Split a Julian Day into integer ``(year, month, day, hour, minute, second)``.

    Uses ``ephe.revjul`` rather than Python ``datetime`` (limited to years
    1..9999) so the BCE range Kerykeion supports decomposes correctly. Rounds
    to the nearest second; an instant that rounds up to 24:00:00 rolls over to
    00:00:00 of the next calendar day (carrying month/year boundaries via
    ``revjul`` in the requested calendar) rather than clamping to 23:59:59.

    Args:
        jd: Julian Day (UT).
        cal: ``ephe.GREG_CAL``/``ephe.JUL_CAL``; defaults to Gregorian.
    """
    return _native.predictive_components(jd=jd, cal=cal)


def jd_to_iso_utc(jd: float) -> str:
    """Convert a Julian Day (UT) to an ISO 8601 UTC string with seconds,
    with an extended-year sign for negative (BCE) years.

    Note on the BCE calendar: this uses the proleptic Gregorian calendar (the
    default of ``jd_to_ymd_hms``), which is what ISO 8601 mandates — so an ISO
    event timestamp is standards-conformant. ``AstrologicalSubjectFactory``'s
    BCE birth path instead decomposes year<1 dates in the Julian calendar (the
    historical convention astro.com uses), so a BCE *event* timestamp and a BCE
    *natal chart* date for the same instant differ by the Julian/Gregorian gap
    (~2 days near year 0, growing further back). This is a deliberate
    convention split — ISO strings stay ISO, chart dates stay astrological.
    """
    return _native.predictive_iso_utc(jd=jd)


def gather_active_points(
    subject: AstrologicalSubjectModel,
    active_points: Optional[Sequence[str]],
) -> List[tuple[str, float]]:
    """Collect ``(name, abs_pos)`` tuples for the requested active points.

    Skips any point that is missing from the subject (e.g. when the
    subject was built with a reduced ``active_points`` list).
    """
    return _native.predictive_gather(
        subject=subject,
        active=active_points,
        defaults=DEFAULT_PREDICTIVE_POINTS,
    )


def build_aspect_settings(orb: float, aspect_filter: Optional[Sequence[str]]) -> list[dict]:
    """Materialise an aspects-settings list with a uniform orb override."""
    return _native.predictive_aspect_settings(
        orb=orb,
        filter=aspect_filter,
        table=DEFAULT_CHART_ASPECTS_SETTINGS,
    )
