# -*- coding: utf-8 -*-
"""
Elemental & modal balance — the simplest dominant school.
=========================================================

This school answers the everyday question "is this an Air chart? a Fixed
chart?" by tallying the chart's points per element (Fire/Earth/Air/Water) and
per modality (Cardinal/Fixed/Mutable), then taking the heaviest of each. It is
intentionally thin: it delegates the actual counting to the library's existing
``calculate_element_points`` / ``calculate_quality_points`` so the numbers match
the element/quality distributions shown elsewhere (charts, reports), including
the ``"weighted"`` vs ``"pure_count"`` methods and per-point weight overrides.

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

from kerykeion import _native


from typing import TYPE_CHECKING, Dict, List, cast

from kerykeion.dominants.base import BaseDominantStrategy, BreakdownItem, Category, DominantsConfig
from kerykeion.dominants.data import (
    ELEMENT_LOWER_TO_TITLE,
    POLARITY_BY_ELEMENT,
    QUALITY_LOWER_TO_TITLE,
)
from kerykeion.schemas.models import AstrologicalSubjectModel, DominantsModel



class ElementalBalanceStrategy(BaseDominantStrategy):
    """Dominant element and modality by weighted (or pure) count.

    Populates the ``elements``, ``qualities`` and ``polarities`` categories; the
    planet/sign/house/hemisphere/quadrant categories are left empty (this school
    does not score them). The dominant of each populated category is its single
    heaviest entry.

    Example:
        >>> from kerykeion import AstrologicalSubjectFactory, DominantsFactory
        >>> subject = AstrologicalSubjectFactory.from_birth_data(
        ...     "John Lennon", 1940, 10, 9, 18, 30,
        ...     lat=53.4084, lng=-2.9916, tz_str="Europe/London", online=False)
        >>> result = DominantsFactory.from_subject(subject, strategy="elemental")
        >>> result.dominant_element, result.dominant_quality  # doctest: +SKIP
        ('Air', 'Cardinal')
    """

    name = "elemental"
    method = "elemental"

    def compute(self, subject: AstrologicalSubjectModel, config: DominantsConfig) -> DominantsModel:
        """Tally elements and modalities and pick the heaviest of each.

        Args:
            subject: The chart to analyse.
            config: Options; honours ``distribution_method``, ``custom_weights``
                and ``active_points``.

        Returns:
            A :class:`DominantsModel` with the element, quality and polarity
            categories populated.
        """
        # Local import: the element/quality helpers live in the (heavier) charts
        # package; importing lazily keeps the dominants package import-light and
        # free of any import-time coupling to the rendering code.
        return _native.dominants_strategy_compute(
            name=self.name,
            label=self.method,
            subject=subject,
            options=config,
            kind="elemental",
        )
