# -*- coding: utf-8 -*-
"""
Pure domain helpers for the dominants calculator.
==================================================

These functions are deliberately free of any Pydantic model construction and of
any I/O beyond the (session-managed) ephemeris call needed for the prenatal
syzygy. They
turn a computed :class:`AstrologicalSubjectModel` into the small primitives the
strategies need — angle degrees, house cusps, the list of scoring planets, a
zodiacal breakdown of an arbitrary degree, rulership lookups and the prenatal
syzygy — so each scoring school can stay focused on *weighting*, not plumbing.

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

from kerykeion import _native


import logging
from dataclasses import dataclass
from typing import Dict, List, Optional

from kerykeion.dominants.data import (
    MODERN_RULERS,
    SIGN_NUM_TO_ELEMENT,
    SIGN_NUM_TO_QUALITY,
)
from kerykeion.ephemeris_backend.backend import ephemeris_session, ephe
from kerykeion.schemas.literals import SIGN_CODES, Element, Quality, Sign
from kerykeion.schemas.models import AstrologicalSubjectModel, KerykeionPointModel
from kerykeion.utilities.core import resolve_sect_is_diurnal, wrap_180


# =============================================================================
# SMALL VALUE OBJECTS
# =============================================================================

#: Internal attribute names of the ten traditional + modern planets on a subject,
#: in canonical order. ``point.name`` exposes the public Title-case name.

#: The four chart angles, public name -> subject attribute.

#: Subject attributes holding the twelve house cusps, in order 1..12.


@dataclass(frozen=True)
class ZodiacPosition:
    """The zodiacal breakdown of an absolute ecliptic longitude.

    Attributes:
        sign: Three-letter sign code (e.g. "Ari").
        sign_num: Sign index 0-11 (Aries = 0).
        position: Degree within the sign (0-30).
        element: Title-case element of the sign.
        quality: Title-case modality of the sign.
    """

    sign: Sign
    sign_num: int
    position: float
    element: Element
    quality: Quality


@dataclass(frozen=True)
class SyzygyInfo:
    """The prenatal syzygy (the New or Full Moon immediately before birth).

    Attributes:
        degree: Absolute ecliptic longitude of the syzygy, already expressed in
            the subject's zodiac (tropical or sidereal).
        kind: "New" for a preceding New Moon, "Full" for a preceding Full Moon.
        julian_day: Julian Day (UT) of the syzygy.
    """

    degree: float
    kind: str
    julian_day: float


# =============================================================================
# ZODIAC / GEOMETRY HELPERS
# =============================================================================


def zodiac_breakdown(degree: float) -> ZodiacPosition:
    """Break an absolute ecliptic longitude into sign, degree, element, modality.

    Args:
        degree: Absolute longitude in degrees (any real number; normalized to
            ``[0, 360)``).

    Returns:
        The :class:`ZodiacPosition` for the normalized degree.
    """
    return _native.dominants_zodiac_breakdown(degree=degree)


def angle_degrees(subject: AstrologicalSubjectModel) -> Dict[str, Optional[float]]:
    """Return the absolute longitudes of the four chart angles.

    Args:
        subject: The chart to read.

    Returns:
        Mapping of angle name (Ascendant/Medium_Coeli/Descendant/Imum_Coeli) to
        its ``abs_pos`` in degrees, or ``None`` when the angle is absent (e.g.
        a chart built without a known birth time).
    """
    return _native.dominants_angle_degrees(subject=subject)


def house_cusps(subject: AstrologicalSubjectModel) -> List[float]:
    """Return the twelve house-cusp longitudes in order 1..12.

    Args:
        subject: The chart to read.

    Returns:
        A list of twelve cusp longitudes suitable for
        :func:`kerykeion.utilities.core.get_planet_house`.
    """
    return _native.dominants_house_cusps(subject=subject)


def scoring_planets(subject: AstrologicalSubjectModel) -> List[KerykeionPointModel]:
    """Return the ten planets present on the subject (Sun … Pluto).

    Points that were not calculated for the chart (``None``) are skipped, so the
    caller can rely on every returned point being usable.

    Args:
        subject: The chart to read.

    Returns:
        The present planetary points, in canonical Sun-to-Pluto order.
    """
    return _native.dominants_scoring_planets(subject=subject)


def part_of_fortune_degree(subject: AstrologicalSubjectModel) -> Optional[float]:
    """Return the Part of Fortune longitude, computing it if not pre-calculated.

    Prefers the subject's own ``pars_fortunae`` when present (so the value is
    consistent with the rest of the chart, including sidereal frames); otherwise
    derives it from the sect-sensitive lot formula — ``Asc + Moon - Sun`` by day,
    ``Asc + Sun - Moon`` by night — so the Almuten's fifth hylegiacal place is
    available for any chart with a known birth time.

    Args:
        subject: The chart to read.

    Returns:
        The Part of Fortune longitude in the subject's zodiac, or ``None`` when
        the Ascendant/Sun/Moon are unavailable (e.g. unknown birth time).
    """
    return _native.dominants_part_of_fortune(subject=subject)


# =============================================================================
# RULERSHIP HELPERS
# =============================================================================


def sign_ruler(sign: Sign, rulers: Dict[Sign, List[str]] = MODERN_RULERS) -> List[str]:
    """Return the ruling planet(s) of a sign for the given rulership table.

    Args:
        sign: Three-letter sign code.
        rulers: Rulership table to use (defaults to the modern rulerships).

    Returns:
        The ruling planet name(s); an empty list if the sign is unknown.
    """
    return _native.dominants_sign_ruler(sign=sign, rulers=rulers)


def rulers_inverse(rulers: Dict[Sign, List[str]] = MODERN_RULERS) -> Dict[str, List[Sign]]:
    """Invert a rulership table into planet -> signs it rules.

    Args:
        rulers: Sign -> ruler(s) table (defaults to the modern rulerships).

    Returns:
        Planet name -> list of signs that planet rules.
    """
    return _native.dominants_rulers_inverse(rulers=rulers)


# =============================================================================
# ZODIAC-FRAME CONVERSION
# =============================================================================


def to_subject_zodiac(tropical_degree: float, subject: AstrologicalSubjectModel) -> float:
    """Convert a raw tropical longitude into the subject's zodiac frame.

    The ephemeris returns tropical longitudes; a sidereal chart measures signs
    from a precessed origin. Subtracting the chart's ayanamsa aligns a raw
    longitude with the sign boundaries the subject actually uses.

    Args:
        tropical_degree: A raw tropical longitude (e.g. from ``ephe.calc_ut``).
        subject: The chart whose zodiac frame to match.

    Returns:
        The longitude in the subject's zodiac, normalized to ``[0, 360)``.
    """
    return _native.dominants_to_subject_zodiac(degree=tropical_degree, subject=subject)


# =============================================================================
# PRENATAL SYZYGY
# =============================================================================
# The Sun-Moon elongation is a sawtooth (it wraps every synodic month), so a
# plain bracketless search over a wide window is unreliable. We instead (1) read
# the elongation at birth to know which syzygy is the most recent and roughly
# when it was, then (2) bracket a few days around that estimate — where the
# elongation IS monotonic — and bisect. This is self-contained and robust for
# any date the ephemeris covers.

#: Mean synodic month in days (Chapront ELP 2000-82B).

#: Mean daily growth of the Sun-Moon elongation (~12.19°/day).


def prenatal_syzygy(subject: AstrologicalSubjectModel) -> Optional[SyzygyInfo]:
    """Compute the prenatal syzygy — the New or Full Moon just before birth.

    The most recent of the preceding New Moon and the preceding Full Moon is the
    syzygy. We determine *which* it is directly from the elongation at birth (a
    waxing chart — elongation below 180° — was most recently preceded by a New
    Moon; otherwise by a Full Moon), estimate when that crossing happened, and
    refine it by bisection over a tight, monotonic bracket.

    The significant degree follows tradition: for a New Moon it is the
    conjunction degree (the Sun's longitude, equal to the Moon's); for a Full
    Moon it is the longitude of the luminary *above the horizon* at birth — the
    Sun for a day chart, the Moon for a night chart. The result is expressed in
    the subject's own zodiac so sign lookups are consistent for sidereal charts.

    All ephemeris access happens inside a single (tropical)
    :func:`ephemeris_session`, which serializes the backend's mutable global
    state and resets it on exit.

    Args:
        subject: The chart to read (must carry a ``julian_day``).

    Returns:
        A :class:`SyzygyInfo`, or ``None`` when the birth Julian Day is missing
        or the ephemeris cannot resolve the lunation.
    """
    return _native.dominants_prenatal_syzygy(subject=subject)
