# -*- coding: utf-8 -*-
"""
This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

from kerykeion import _native

from typing import List, Optional

from kerykeion.dignities.rulers import get_domicile_ruler
from kerykeion.receptions import MutualReceptionsFactory
from kerykeion.receptions.factory import CLASSICAL_PLANET_FIELDS
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.schemas.models import (
    AstrologicalSubjectModel,
    HoraryConsiderationModel,
    HoraryIndicatorsModel,
    HorarySignificatorModel,
    KerykeionPointModel,
)
from kerykeion.utilities.core import has_terrestrial_frame, TERRESTRIAL_PERSPECTIVES

# House cusp fields in house order, and the engine house-name → number map.
HOUSE_CUSP_FIELDS: tuple[str, ...] = (
    "first_house",
    "second_house",
    "third_house",
    "fourth_house",
    "fifth_house",
    "sixth_house",
    "seventh_house",
    "eighth_house",
    "ninth_house",
    "tenth_house",
    "eleventh_house",
    "twelfth_house",
)
HOUSE_NAME_TO_NUMBER: dict[str, int] = {
    "First_House": 1,
    "Second_House": 2,
    "Third_House": 3,
    "Fourth_House": 4,
    "Fifth_House": 5,
    "Sixth_House": 6,
    "Seventh_House": 7,
    "Eighth_House": 8,
    "Ninth_House": 9,
    "Tenth_House": 10,
    "Eleventh_House": 11,
    "Twelfth_House": 12,
}

# The classical degree thresholds on the Ascendant: too early to judge below
# 3°, already decided (or too late) at 27° and beyond.
EARLY_ASC_DEGREE = 3.0
LATE_ASC_DEGREE = 27.0


class HoraryIndicatorsFactory:
    """Assemble horary significators, considerations, and receptions.

    Example:
        >>> from kerykeion import AstrologicalSubjectFactory, HoraryIndicatorsFactory
        >>> subject = AstrologicalSubjectFactory.from_birth_data(
        ...     "Question", 2026, 6, 4, 15, 30, lat=41.9, lng=12.5, tz_str="Europe/Rome")
        >>> indicators = HoraryIndicatorsFactory.from_subject(subject)
        >>> indicators.querent.house, indicators.quesited.house
        (1, 7)
    """

    @classmethod
    def from_subject(
        cls,
        subject: AstrologicalSubjectModel,
        *,
        is_moon_void: Optional[bool] = None,
    ) -> HoraryIndicatorsModel:
        """Build the indicators for a question chart.

        Args:
            subject: The chart cast for the moment of the question.
            is_moon_void: Whether the Moon is void of course, when the caller
                knows it (it comes from the void-of-course search, a separate
                calculation). ``None`` simply omits the two Moon
                considerations rather than guessing.

        Returns:
            A :class:`HoraryIndicatorsModel`.

        Raises:
            KerykeionException: When the chart's perspective is not
                terrestrial (heliocentric, barycentric, selenocentric or
                planetocentric): significators, house considerations and
                receptions read house cusps, angles and sign rulership as
                seen from Earth, and a chart measured from another origin
                would produce plausible but frame-inconsistent indicators
                (a heliocentric chart even lacks the Sun). Refused, never
                mixed.
        """
        return _native.horary_from_subject(
            subject=subject,
            moon_void=is_moon_void,
            early=EARLY_ASC_DEGREE,
            late=LATE_ASC_DEGREE,
            fields=HOUSE_CUSP_FIELDS,
            house_numbers=HOUSE_NAME_TO_NUMBER,
            classical_fields=CLASSICAL_PLANET_FIELDS,
            terrestrial=TERRESTRIAL_PERSPECTIVES,
        )
