# -*- coding: utf-8 -*-
"""
Low-level helpers for :class:`PlanetaryHoursFactory`.

Defines the traditional rulership tables and the pure (ephemeris-free) routine
that divides a planetary day into its twelve unequal day hours and twelve unequal
night hours, assigning each its Chaldean ruler. Keeping this logic free of any
ephemeris call makes it directly unit-testable from fixed sunrise/sunset inputs.
"""

from __future__ import annotations

from kerykeion import _native

from datetime import date, datetime

from kerykeion.schemas.literals import ClassicalPlanet
from kerykeion.schemas.models import PlanetaryHourModel

# Descending Chaldean order of orbital speed. The ruler of each successive
# planetary hour steps through this list cyclically.
CHALDEAN_ORDER: tuple[ClassicalPlanet, ...] = (
    "Saturn",
    "Jupiter",
    "Mars",
    "Sun",
    "Venus",
    "Mercury",
    "Moon",
)

# Ruler of the first hour of each weekday, indexed by Python's
# ``date.weekday()`` (Monday = 0 … Sunday = 6). This is the classical
# day-rulership that also gives each day its name (dies Lunae, dies Martis, …).
WEEKDAY_RULER: tuple[ClassicalPlanet, ...] = (
    "Moon",     # Monday
    "Mars",     # Tuesday
    "Mercury",  # Wednesday
    "Jupiter",  # Thursday
    "Venus",    # Friday
    "Saturn",   # Saturday
    "Sun",      # Sunday
)

HOURS_PER_HALF = 12


def weekday_ruler(day: date) -> ClassicalPlanet:
    """Return the planet that rules the planetary day starting on ``day``."""
    return _native.planetary_hours_weekday(day=day, rulers=WEEKDAY_RULER)


def build_hours(
    sunrise: datetime,
    sunset: datetime,
    next_sunrise: datetime,
    day_ruler: ClassicalPlanet,
) -> list[PlanetaryHourModel]:
    """
    Build the 24 planetary hours of a planetary day.

    The twelve day hours evenly divide ``sunrise``→``sunset``; the twelve night
    hours evenly divide ``sunset``→``next_sunrise`` (so day and night hours differ
    in length unless on an equinox at the equator). The first day hour is ruled by
    ``day_ruler``; each later hour advances one step along :data:`CHALDEAN_ORDER`.

    Args:
        sunrise: Start of the day hours (timezone-aware).
        sunset: Boundary between day and night hours (timezone-aware).
        next_sunrise: End of the night hours (timezone-aware).
        day_ruler: Ruler of the first hour of the day.

    Returns:
        The 24 hours in chronological order as ``PlanetaryHourModel`` instances.

    Raises:
        ValueError: If the instants are not strictly increasing
            (``sunrise < sunset < next_sunrise``).
    """
    return _native.planetary_hours_build(
        sunrise=sunrise,
        sunset=sunset,
        next_sunrise=next_sunrise,
        day_ruler=day_ruler,
        chaldean=CHALDEAN_ORDER,
        count=HOURS_PER_HALF,
    )
