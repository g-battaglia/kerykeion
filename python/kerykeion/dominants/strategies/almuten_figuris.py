# -*- coding: utf-8 -*-
"""
Almuten Figuris — the traditional "Lord of the Geniture".
=========================================================

A medieval/Renaissance technique for the single planet that most rules a chart.
For each of the five *hylegiacal places* — the degrees of the Sun, the Moon, the
Ascendant, the Part of Fortune and the prenatal Syzygy — every classical planet
earns points for the essential dignities it holds over that degree:

    Domicile 5 · Exaltation 4 · Triplicity 3 (by sect) · Term 2 · Face 1

The planet with the highest total across all places is the Almuten Figuris. An
optional accidental-dignity layer (house placement, weekday ruler) can be added
on request; the essential tally is the firm core and the default.

Reference: kerykeion.net "The Almuten Figuris". The dignity tables themselves are
reused verbatim from :mod:`kerykeion.dignities.data`, so this school is
consistent with the rest of the library's traditional astrology.

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

from kerykeion import _native


from datetime import datetime
from typing import Dict, List, Optional, Tuple

from kerykeion.dignities.data import DOMICILE_RULERS, EXALTATION_TABLE, TRIPLICITY_RULERS

# The term/face lookups are non-trivial (Egyptian bounds, Chaldean decans); we
# reuse the dignity engine's helpers rather than duplicate those tables.
from kerykeion.dominants.base import BaseDominantStrategy, BreakdownItem, Category, DominantsConfig
from kerykeion.dominants.data import (
    ALMUTEN_DAY_RULER_BONUS,
    ALMUTEN_HOUSE_PLACEMENT_POINTS,
    ALMUTEN_TIEBREAK_ORDER,
    CLASSICAL_PLANETS,
    ESSENTIAL_DIGNITY_POINTS,
    WEEKDAY_RULERS,
)
from kerykeion.dominants.utils import ZodiacPosition, part_of_fortune_degree, prenatal_syzygy, zodiac_breakdown
from kerykeion.schemas.models import AstrologicalSubjectModel, DominantsModel
from kerykeion.utilities.core import get_house_number, resolve_sect_is_diurnal


class AlmutenFigurisStrategy(BaseDominantStrategy):
    """Compute the Almuten Figuris (traditional Lord of the Geniture).

    Populates the ``planets`` category (all seven classical planets, ranked by
    dignity total) and, for convenience, fills the winner's sign / element /
    modality / house into the matching single-entry categories. Modern points
    and the polarity/hemisphere/quadrant categories are not part of this
    technique and stay empty.

    Note:
        The technique is traditionally **tropical**. For a sidereal subject the
        dignities are tallied on the sidereal signs the points fall in: this is
        internally consistent and deterministic, but departs from classical
        (tropical) practice, so a sidereal Almuten should be read with that in
        mind.

    Example:
        >>> from kerykeion import AstrologicalSubjectFactory, DominantsFactory
        >>> subject = AstrologicalSubjectFactory.from_birth_data(
        ...     "John Lennon", 1940, 10, 9, 18, 30,
        ...     lat=53.4084, lng=-2.9916, tz_str="Europe/London", online=False)
        >>> result = DominantsFactory.from_subject(subject, strategy="almuten_figuris")
        >>> result.dominant_planet  # the Almuten Figuris  # doctest: +SKIP
        'Saturn'
    """

    name = "almuten_figuris"
    method = "almuten_figuris"

    def compute(self, subject: AstrologicalSubjectModel, config: DominantsConfig) -> DominantsModel:
        """Tally essential (and optionally accidental) dignities and rank planets.

        Args:
            subject: The chart to analyse.
            config: Options; honours ``include_accidental_dignities`` and
                ``include_score_breakdown``.

        Returns:
            A :class:`DominantsModel` whose ``dominant_planet`` is the Almuten.
        """
        return _native.dominants_strategy_compute(
            name=self.name,
            label=self.method,
            subject=subject,
            options=config,
            kind="almuten_figuris",
        )

    # -- helpers ------------------------------------------------------------
