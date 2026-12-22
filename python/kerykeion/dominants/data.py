# -*- coding: utf-8 -*-
"""
Reference tables and tunable constants for the dominants calculator.
====================================================================

This module exposes the built-in dominant schools' weights, thresholds and
lookup tables. Use them to audit a score or as the basis for a custom strategy.
Changes to these Python dictionaries and lists leave built-in scoring unchanged.

Sources / lineage:
    - Modern weighted method: the criteria publicly described by Astrotheme
      (angularity, aspect activity, dignity, rulership). The exact point values
      Astrotheme uses are proprietary, so the constants below are a transparent,
      well-documented approximation.
    - Almuten Figuris: Ptolemaic essential dignities (domicile 5, exaltation 4,
      triplicity 3, term 2, face 1) tallied over the five hylegiacal places, as
      documented on kerykeion.net. Accidental-dignity values follow common
      traditional schemes and are an *optional* layer.

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

from typing import Dict, List, Tuple

from kerykeion import _native
from kerykeion.schemas.literals import Element, Quality, Sign
from kerykeion.schemas.models import ActiveAspect

# =============================================================================
# ZODIAC: SIGN INDEX -> ELEMENT / QUALITY (Title-case)
# =============================================================================
# Indexed by ``sign_num`` (0 = Aries … 11 = Pisces). Title-case so the values
# match the ``Element`` / ``Quality`` literals AND the keys of the dignity
# tables (e.g. ``TRIPLICITY_RULERS["Fire"]``). A separate lowercase mapping
# already exists under ``charts/`` for the chart drawer; we keep a Title-case
# copy here to stay decoupled from the rendering package.

#: Element of each zodiac sign, indexed by ``sign_num`` (0-11).
SIGN_NUM_TO_ELEMENT: Tuple[Element, ...] = (
    "Fire",  # Aries
    "Earth",  # Taurus
    "Air",  # Gemini
    "Water",  # Cancer
    "Fire",  # Leo
    "Earth",  # Virgo
    "Air",  # Libra
    "Water",  # Scorpio
    "Fire",  # Sagittarius
    "Earth",  # Capricorn
    "Air",  # Aquarius
    "Water",  # Pisces
)

#: Quality (modality) of each zodiac sign, indexed by ``sign_num`` (0-11).
SIGN_NUM_TO_QUALITY: Tuple[Quality, ...] = (
    "Cardinal",  # Aries
    "Fixed",  # Taurus
    "Mutable",  # Gemini
    "Cardinal",  # Cancer
    "Fixed",  # Leo
    "Mutable",  # Virgo
    "Cardinal",  # Libra
    "Fixed",  # Scorpio
    "Mutable",  # Sagittarius
    "Cardinal",  # Capricorn
    "Fixed",  # Aquarius
    "Mutable",  # Pisces
)

#: Polarity (Yang/Yin) of each element. Fire & Air are Yang (active,
#: extrovert); Earth & Water are Yin (receptive, introvert).
POLARITY_BY_ELEMENT: Dict[Element, str] = _native.DOMINANT_DEFAULT_TABLES["POLARITY_BY_ELEMENT"]

#: Map the lowercase element keys returned by ``calculate_element_points`` to
#: the Title-case ``Element`` literal used by the public models.
ELEMENT_LOWER_TO_TITLE: Dict[str, Element] = _native.DOMINANT_DEFAULT_TABLES["ELEMENT_LOWER_TO_TITLE"]

#: Map the lowercase modality keys returned by ``calculate_quality_points`` to
#: the Title-case ``Quality`` literal used by the public models.
QUALITY_LOWER_TO_TITLE: Dict[str, Quality] = _native.DOMINANT_DEFAULT_TABLES["QUALITY_LOWER_TO_TITLE"]


# =============================================================================
# RULERSHIP — MODERN (used by the modern weighted method)
# =============================================================================
# The traditional rulerships live in ``kerykeion.dignities.data`` and
# are consumed verbatim by the dignity engine and the Almuten Figuris. The
# modern weighted method instead assigns the outer planets as rulers of the
# three signs they are commonly given in modern practice, so we keep a separate
# MODERN map here (and never pollute the traditional one).

#: Sign -> modern ruling planet(s). Differs from the traditional table only for
#: Scorpio (Pluto), Aquarius (Uranus) and Pisces (Neptune).
MODERN_RULERS: Dict[Sign, List[str]] = _native.DOMINANT_DEFAULT_TABLES["MODERN_RULERS"]


# =============================================================================
# CLASSICAL PLANETS & PLANETARY DAY RULERS
# =============================================================================

#: The seven classical planets, in traditional (Chaldean, slowest-first) weight
#: order. Used as the candidate set for the Almuten Figuris and as the final,
#: deterministic tie-break order (earlier = wins a tie).
ALMUTEN_TIEBREAK_ORDER: Tuple[str, ...] = _native.DOMINANT_DEFAULT_TABLES["ALMUTEN_TIEBREAK_ORDER"]

#: The seven classical planets in luminary-first order (the candidate set used
#: when tallying dignities). Membership matches ``dignity_data.DIGNITY_PLANETS``.
CLASSICAL_PLANETS: Tuple[str, ...] = _native.DOMINANT_DEFAULT_TABLES["CLASSICAL_PLANETS"]

#: Planetary ruler of each weekday, numbered 0 = Sunday … 6 = Saturday to match
#: the ``(int(jd + 0.5) + 1) % 7`` convention. Used for the optional Almuten
#: day-ruler accidental bonus.
WEEKDAY_RULERS: Tuple[str, ...] = _native.DOMINANT_DEFAULT_TABLES["WEEKDAY_RULERS"]


# =============================================================================
# MODERN WEIGHTED METHOD — ANGULARITY
# =============================================================================

#: Maximum orb (degrees) within which a planet is considered "angular". Beyond
#: this distance from an angle the angularity contribution is zero. Astrotheme
#: documents 15° as the distance at which the influence starts to manifest.
ANGULARITY_ORB: float = _native.DOMINANT_DEFAULT_TABLES["ANGULARITY_ORB"]

#: Points awarded to a planet exactly conjunct the *Ascendant* (the strongest
#: angle). Other angles scale this down via ``ANGLE_WEIGHTS`` and the orb falls
#: off linearly to zero at ``ANGULARITY_ORB``.
ANGULARITY_MAX_POINTS: float = _native.DOMINANT_DEFAULT_TABLES["ANGULARITY_MAX_POINTS"]

#: Relative strength of each of the four angles, in decreasing order
#: Asc > MC > Desc > IC (per Astrotheme's documented hierarchy).
ANGLE_WEIGHTS: Dict[str, float] = _native.DOMINANT_DEFAULT_TABLES["ANGLE_WEIGHTS"]


# =============================================================================
# MODERN WEIGHTED METHOD — ASPECT ACTIVITY
# =============================================================================

#: Base scale applied to every aspect contribution before the type/orb/pair
#: multipliers. Larger values make the chart's aspect network weigh more in the
#: planetary totals relative to angularity and rulership.
ASPECT_BASE_POINTS: float = _native.DOMINANT_DEFAULT_TABLES["ASPECT_BASE_POINTS"]

#: Extra multiplier when one of the two bodies of an aspect is a chart angle
#: (Asc/MC/Desc/IC). Aspects to the angles are emphasised, as in Astrotheme.
ASPECT_TO_ANGLE_MULTIPLIER: float = _native.DOMINANT_DEFAULT_TABLES["ASPECT_TO_ANGLE_MULTIPLIER"]

#: Strength of each aspect *type*, keyed by its exact degree (matches
#: ``AspectModel.aspect_degrees``). Conjunction is strongest, then the soft/hard
#: majors, then the minors. Tune to taste.
ASPECT_STRENGTH: Dict[int, float] = _native.DOMINANT_DEFAULT_TABLES["ASPECT_STRENGTH"]

#: Active aspects (name + orb) fed to ``AspectsFactory.single_chart_aspects``
#: for the modern method. Orbs are deliberately generous because we are
#: measuring overall *activity*, not drawing a chart. Each orb is also the
#: denominator of the orb-exactitude term (tighter aspect ⇒ larger weight).
DOMINANT_ASPECTS: List[ActiveAspect] = _native.DOMINANT_DEFAULT_TABLES["DOMINANT_ASPECTS"]

#: Per-aspect orb lookup derived from ``DOMINANT_ASPECTS`` (name -> orb), used as
#: the orb-exactitude denominator.
ASPECT_ORB_BY_NAME: Dict[str, float] = _native.DOMINANT_DEFAULT_TABLES["ASPECT_ORB_BY_NAME"]

#: Static "speed tier" of each body: fast bodies (Moon, inner planets) carry more
#: weight than slow ones, so a generational Neptune-Pluto aspect counts far less
#: than a personal Moon-Mars aspect. This is a *doctrinal* weight on the body's
#: nature, NOT the chart's instantaneous speed (speed/retrogradation are
#: deliberately excluded from the modern scoring).
PLANET_SPEED_TIER: Dict[str, float] = _native.DOMINANT_DEFAULT_TABLES["PLANET_SPEED_TIER"]

#: Fallback speed tier for any body not listed above (asteroids, TNOs, etc.).
PLANET_SPEED_TIER_DEFAULT: float = _native.DOMINANT_DEFAULT_TABLES["PLANET_SPEED_TIER_DEFAULT"]


# =============================================================================
# MODERN WEIGHTED METHOD — ESSENTIAL DIGNITY (deliberately MILD)
# =============================================================================
# Astrotheme applies only a small bonus/penalty for dignity so it never
# distorts the result. We therefore map the dignity *label* to a small value
# instead of using the raw Ptolemaic score (which ranges -5..+5).
#
# Application (see ``ModernDominantStrategy._dignity_scores``): the planet's
# HIGHEST dignity supplies the bonus, while the Detriment/Fall penalties are
# applied ADDITIVELY on top of it whenever the debility holds. Dignities and
# debilities are independent, so a minor dignity never masks a debility:
# Mars at 28° Libra (own Egyptian term, in detriment) scores 0.25 - 1.00 =
# -0.75, and Mercury at 17° Pisces (own term, in detriment AND fall) scores
# 0.25 - 1.00 - 0.75 = -1.50.

#: Mild bonus/penalty by essential-dignity label.
DIGNITY_BONUS: Dict[str, float] = _native.DOMINANT_DEFAULT_TABLES["DIGNITY_BONUS"]


# =============================================================================
# MODERN WEIGHTED METHOD — RULERSHIP BONUS
# =============================================================================
# The ruler of the Ascendant is the single most important planet of a chart;
# the rulers of the MC, the Sun sign and the Moon sign follow in decreasing
# importance.

RULER_BONUS_ASC: float = _native.DOMINANT_DEFAULT_TABLES["RULER_BONUS_ASC"]
RULER_BONUS_MC: float = _native.DOMINANT_DEFAULT_TABLES["RULER_BONUS_MC"]
RULER_BONUS_SUN_SIGN: float = _native.DOMINANT_DEFAULT_TABLES["RULER_BONUS_SUN_SIGN"]
RULER_BONUS_MOON_SIGN: float = _native.DOMINANT_DEFAULT_TABLES["RULER_BONUS_MOON_SIGN"]


# =============================================================================
# MODERN WEIGHTED METHOD — DERIVATION THRESHOLDS
# =============================================================================

#: How many top-scoring planets are flagged as "dominant".
DOMINANT_PLANET_COUNT: int = _native.DOMINANT_DEFAULT_TABLES["DOMINANT_PLANET_COUNT"]

#: How many top entries are flagged dominant in the sign and house categories.
DOMINANT_SIGN_COUNT: int = _native.DOMINANT_DEFAULT_TABLES["DOMINANT_SIGN_COUNT"]
DOMINANT_HOUSE_COUNT: int = _native.DOMINANT_DEFAULT_TABLES["DOMINANT_HOUSE_COUNT"]

#: Flat weight added to the Ascendant's own sign when deriving dominant signs,
#: so the rising sign is always prominent.
ASC_SIGN_BONUS: float = _native.DOMINANT_DEFAULT_TABLES["ASC_SIGN_BONUS"]


# =============================================================================
# ALMUTEN FIGURIS — ESSENTIAL & ACCIDENTAL DIGNITIES
# =============================================================================

#: Points for each essential dignity, summed across the five hylegiacal places.
ESSENTIAL_DIGNITY_POINTS: Dict[str, int] = _native.DOMINANT_DEFAULT_TABLES["ESSENTIAL_DIGNITY_POINTS"]

#: The five hylegiacal places evaluated, in canonical order. ``Pars_Fortunae``
#: and ``Syzygy`` may be unavailable (unknown birth time, ephemeris gap) and are
#: then skipped — the tally simply runs over the remaining places.
ALMUTEN_PLACES: Tuple[str, ...] = ("Sun", "Moon", "Ascendant", "Pars_Fortunae", "Syzygy")

#: OPTIONAL accidental-dignity points by house of residence (a common
#: traditional scheme). Only applied when ``include_accidental_dignities=True``.
ALMUTEN_HOUSE_PLACEMENT_POINTS: Dict[int, int] = _native.DOMINANT_DEFAULT_TABLES["ALMUTEN_HOUSE_PLACEMENT_POINTS"]

#: OPTIONAL bonus for the planet ruling the weekday of birth.
ALMUTEN_DAY_RULER_BONUS: float = _native.DOMINANT_DEFAULT_TABLES["ALMUTEN_DAY_RULER_BONUS"]
