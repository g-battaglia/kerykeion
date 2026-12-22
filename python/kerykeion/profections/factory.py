# -*- coding: utf-8 -*-
"""Annual profections: one activated house per year of life.

Entry point: ``ProfectionsFactory.from_subject``. See
https://www.kerykeion.net/python-library/docs/v6/profections_factory for parameters,
models and the Feb-29 anniversary convention.

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

# Preserve the public imported utility declarations.
# ruff: noqa: I001, E501

from typing import List, Optional, Tuple  # noqa: F401
from kerykeion import _native

from kerykeion.dignities.rulers import get_domicile_ruler  # noqa: F401
from kerykeion.schemas.exceptions import KerykeionException  # noqa: F401
from kerykeion.schemas.models import (
    AstrologicalSubjectModel,
    KerykeionPointModel,  # noqa: F401
    ProfectionsModel,
    ProfectionYearModel,  # noqa: F401
)
from kerykeion.utilities.core import (
    civil_leap_year,  # noqa: F401
    format_astronomical_iso_date,  # noqa: F401
    parse_astronomical_iso_moment,  # noqa: F401
    resolve_subject_local_moment,  # noqa: F401
    resolve_subject_local_now,  # noqa: F401
)

# House cusp fields on the subject, in house order (1st..12th).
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



class ProfectionsFactory:
    """Compute annual profections from a subject's houses.

    The profected house for a completed age is ``(age % 12) + 1``; the sign is
    the one on that house's cusp in the subject's own house system (whole-sign
    charts profect through whole signs by construction), and the Lord of the
    Year is the sign's traditional ruler.

    Example:
        >>> from kerykeion import AstrologicalSubjectFactory, ProfectionsFactory
        >>> subject = AstrologicalSubjectFactory.from_birth_data(
        ...     "Jane", 1990, 6, 15, 12, 0, lat=41.9, lng=12.5, tz_str="Europe/Rome")
        >>> profections = ProfectionsFactory.from_subject(subject, target_date="2026-06-04")
        >>> profections.current.age
        35
    """

    @classmethod
    def from_subject(
        cls,
        subject: AstrologicalSubjectModel,
        *,
        target_date: Optional[str] = None,
        years_before: int = 3,
        years_after: int = 4,
    ) -> ProfectionsModel:
        """Build the profection years around a target date.

        Args:
            subject: The natal chart. Requires the twelve house cusps. BCE
                birth years (astronomical numbering) are supported.
            target_date: ISO date (``YYYY-MM-DD``) the "current" year is
                resolved against; astronomical year numbering is accepted
                (e.g. ``'-0550-10-07'``). When omitted, today in the
                subject's own timezone is used.
            years_before: Past years to include in the table.
            years_after: Future years to include in the table.

        Returns:
            A :class:`ProfectionsModel` with the current year and the window.

        Raises:
            KerykeionException: When the cusps are missing, the target date is
                unparseable, or it precedes the birth date.
        """
        return _native.profections_from_subject(
            subject=subject,
            target_date=target_date,
            years_before=years_before,
            years_after=years_after,
        )
