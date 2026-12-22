# -*- coding: utf-8 -*-
"""
This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

from kerykeion import _native

from typing import List

from kerykeion.dignities.rulers import get_domicile_ruler, get_exaltation_ruler
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.schemas.models import (
    AstrologicalSubjectModel,
    KerykeionPointModel,
    MutualReceptionModel,
    MutualReceptionsModel,
)
from kerykeion.utilities.core import has_terrestrial_frame, TERRESTRIAL_PERSPECTIVES

# Subject fields of the seven classical planets — the only participants in
# classical reception (no nodes, no outer planets).
CLASSICAL_PLANET_FIELDS: tuple[str, ...] = (
    "sun",
    "moon",
    "mercury",
    "venus",
    "mars",
    "jupiter",
    "saturn",
)


class MutualReceptionsFactory:
    """Find every mutual reception among a chart's classical planets.

    Example:
        >>> from kerykeion import AstrologicalSubjectFactory, MutualReceptionsFactory
        >>> subject = AstrologicalSubjectFactory.from_birth_data(
        ...     "Jane", 1990, 6, 15, 12, 0, lat=41.9, lng=12.5, tz_str="Europe/Rome")
        >>> receptions = MutualReceptionsFactory.from_subject(subject)
        >>> isinstance(receptions.receptions, list)
        True
    """

    @classmethod
    def from_subject(cls, subject: AstrologicalSubjectModel) -> MutualReceptionsModel:
        """Collect domicile and exaltation mutual receptions.

        Args:
            subject: Any chart carrying the classical planets. Planets absent
                from the subject are simply skipped.

        Returns:
            A :class:`MutualReceptionsModel`, one entry per deduplicated pair
            and reception type.

        Raises:
            KerykeionException: When the chart's perspective is not
                terrestrial: reception is a dignity technique defined on
                sign placements as seen from Earth, and a heliocentric or
                planetocentric chart's signs live in another frame (the
                heliocentric one even lacks the Sun).
        """
        return _native.receptions_from_subject(
            subject=subject,
            fields=CLASSICAL_PLANET_FIELDS,
            terrestrial=TERRESTRIAL_PERSPECTIVES,
        )
