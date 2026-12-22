# -*- coding: utf-8 -*-
"""
Modern weighted dominants (Astrotheme-style).
==============================================

The popular modern method: each planet accumulates a strength score from four
parameters, and the chart's dominant signs, houses, elements, modes, polarity,
hemispheres and quadrants are then derived from those planetary scores.

A planet's score = angularity + aspect activity + essential dignity + rulership:

1. **Angularity** — proximity to the four angles (Asc > MC > Desc > IC), within a
   15° orb, the contribution fading linearly to zero at the edge of the orb.
2. **Aspect activity** — every aspect the planet makes, weighted by aspect type,
   by orb exactitude (tighter = stronger), and by a static "speed tier" so a
   slow Neptune-Pluto aspect counts far less than a fast Moon-Mars one; aspects
   to an angle are emphasised.
3. **Essential dignity** — a deliberately mild bonus for the planet's highest
   dignity, with detriment/fall penalties applied additively so a minor
   dignity (term, face, triplicity) never masks a debility (kept small so it
   never distorts the result).
4. **Rulership** — a bonus for ruling the Ascendant (largest), the MC, the Sun
   sign and the Moon sign.

Speed and retrogradation are deliberately **excluded** from the scoring, as in
Astrotheme's documented method. The exact point values Astrotheme uses are
proprietary; the constants in :mod:`kerykeion.dominants.data` are a transparent,
documented approximation of the documented behaviour.

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

from kerykeion import _native


from typing import Dict, List, Optional, cast

from kerykeion.dignities.data import DETRIMENT_RULERS, FALL_TABLE
from kerykeion.dignities.factory import calculate_essential_dignity
from kerykeion.dominants.base import BaseDominantStrategy, BreakdownItem, Category, DominantsConfig
from kerykeion.dominants.data import (
    ANGLE_WEIGHTS,
    ANGULARITY_MAX_POINTS,
    ANGULARITY_ORB,
    ASC_SIGN_BONUS,
    ASPECT_BASE_POINTS,
    ASPECT_ORB_BY_NAME,
    ASPECT_STRENGTH,
    ASPECT_TO_ANGLE_MULTIPLIER,
    DIGNITY_BONUS,
    DOMINANT_HOUSE_COUNT,
    DOMINANT_SIGN_COUNT,
    DOMINANT_ASPECTS,
    MODERN_RULERS,
    PLANET_SPEED_TIER,
    PLANET_SPEED_TIER_DEFAULT,
    POLARITY_BY_ELEMENT,
    RULER_BONUS_ASC,
    RULER_BONUS_MC,
    RULER_BONUS_MOON_SIGN,
    RULER_BONUS_SUN_SIGN,
)
from kerykeion.dominants.utils import angle_degrees, rulers_inverse, scoring_planets
from kerykeion.schemas.literals import AstrologicalPoint
from kerykeion.schemas.models import AstrologicalSubjectModel, DominantsModel, KerykeionPointModel
from kerykeion.utilities.core import get_house_number, resolve_sect_is_diurnal

#: The four chart angles, in the order the engine references them.

#: Subject attributes for the twelve house cusps, in order 1..12.

#: House numbers in the eastern half of the chart (Ascendant side).

#: Quadrant name by 1-based quadrant index.


class ModernDominantStrategy(BaseDominantStrategy):
    """Modern weighted dominants for every category Astrotheme reports.

    Example:
        >>> from kerykeion import AstrologicalSubjectFactory, DominantsFactory
        >>> subject = AstrologicalSubjectFactory.from_birth_data(
        ...     "John Lennon", 1940, 10, 9, 18, 30,
        ...     lat=53.4084, lng=-2.9916, tz_str="Europe/London", online=False)
        >>> result = DominantsFactory.from_subject(subject, strategy="modern")
        >>> result.dominant_planet, result.dominant_sign  # doctest: +SKIP
        ('Mars', 'Tau')
    """

    name = "modern"
    method = "modern"

    def compute(self, subject: AstrologicalSubjectModel, config: DominantsConfig) -> DominantsModel:
        """Score the planets, then derive every dominant category from them.

        Args:
            subject: The chart to analyse.
            config: Options; honours ``dominant_planet_count`` and
                ``include_score_breakdown``.

        Returns:
            A fully populated :class:`DominantsModel`.
        """
        return _native.dominants_strategy_compute(
            name=self.name,
            label=self.method,
            subject=subject,
            options=config,
            kind="modern",
        )

    # -- parameter 1: angularity -------------------------------------------


    # -- parameter 2: aspect activity --------------------------------------


    # -- parameter 3: essential dignity (mild) -----------------------------


    # -- parameter 4: rulership --------------------------------------------


    # -- derivations --------------------------------------------------------
