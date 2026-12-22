# -*- coding: utf-8 -*-
"""Zodiacal releasing: L1-L4 aphesis periods from Fortune or Spirit.

Entry point: ``ZodiacalReleasingFactory.from_subject``. See
https://www.kerykeion.net/python-library/docs/v6/zodiacal_releasing_factory for lots,
loosing-of-the-bond and peak markers.

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

# Imported aliases retain their pinned Source read order for native callbacks.
# ruff: noqa: I001, E501

from datetime import datetime, timedelta  # noqa: F401
from typing import Iterator, List, Literal, Optional

from kerykeion.utilities.core import normalize_degree  # noqa: F401
from kerykeion.dignities.rulers import get_domicile_ruler  # noqa: F401
from kerykeion.dominants.utils import part_of_fortune_degree  # noqa: F401
from kerykeion.schemas.exceptions import KerykeionException  # noqa: F401
from kerykeion.utilities.core import resolve_sect_is_diurnal, resolve_subject_birth_datetime  # noqa: F401,E501
from kerykeion.schemas.literals import SIGN_CODES, Sign  # noqa: F401
from kerykeion.schemas.models import (
    AstrologicalSubjectModel,
    ZodiacalReleasingModel,
    ZRPeriodModel,
)

from kerykeion import _native

# General years per sign (Vettius Valens). These drive every level: L1 counts
# them as years, L2 as months (years / 12), L3 a further twelfth, and so on.
GENERAL_YEARS: dict[Sign, int] = {
    "Ari": 15,
    "Tau": 8,
    "Gem": 20,
    "Can": 25,
    "Leo": 19,
    "Vir": 20,
    "Lib": 8,
    "Sco": 15,
    "Sag": 12,
    "Cap": 27,
    "Aqu": 30,
    "Pis": 12,
}

# Traditional (domicile) ruler of each sign, for display alongside each period.
# Resolved from the shared dignity tables (single source of truth); kept as a
# mapping for backward compatibility with existing imports of this name.




TRADITIONAL_RULERS: dict[Sign, str] = {'Ari': 'Mars', 'Tau': 'Venus', 'Gem': 'Mercury', 'Can': 'Moon', 'Leo': 'Sun', 'Vir': 'Mercury', 'Lib': 'Venus', 'Sco': 'Mars', 'Sag': 'Jupiter', 'Cap': 'Saturn', 'Aqu': 'Saturn', 'Pis': 'Jupiter'}

# Length of a year in days. The tropical year matches the Hellenistic convention
# used by modern zodiacal-releasing implementations.
TROPICAL_YEAR_DAYS = 365.2422

# Default cap on how far the L1 timeline is built, in years of life.
DEFAULT_LIFE_CAP_YEARS = 100

LotName = Literal["fortune", "spirit"]








class ZodiacalReleasingFactory:
    """Compute zodiacal releasing (aphesis) from a lot.

    Periods unfold from the lot's sign in zodiacal order, each sign ruling for
    its general years, subdividing into months, days, and finer levels, with the
    "loosing of the bond" jump applied as the sequence circles back.

    Example:
        >>> from kerykeion import AstrologicalSubjectFactory, ZodiacalReleasingFactory
        >>> subject = AstrologicalSubjectFactory.from_birth_data(
        ...     "Jane", 1990, 6, 15, 12, 0, lat=41.9, lng=12.5, tz_str="Europe/Rome")
        >>> zr = ZodiacalReleasingFactory.from_subject(subject, lot="fortune", target_date="2026-06-04")
        >>> zr.lot_sign, len(zr.periods) > 0
        (..., True)
    """

    @classmethod
    def from_subject(
        cls,
        subject: AstrologicalSubjectModel,
        *,
        lot: LotName = "fortune",
        levels: int = 2,
        target_date: Optional[str] = None,
        life_cap_years: int = DEFAULT_LIFE_CAP_YEARS,
    ) -> ZodiacalReleasingModel:
        """Build the zodiacal-releasing periods for a subject.

        Args:
            subject: The natal chart. Requires a known birth time (Ascendant).
            lot: ``"fortune"`` or ``"spirit"``.
            levels: How many subdivision levels to compute (1-4). L1 and L2 are
                built in full; deeper levels only along the target-date path.
            target_date: ISO date (``YYYY-MM-DD``) used to mark the current
                period chain. When omitted, no current path is reported and only
                full levels (≤ 2) are built.
            life_cap_years: How far the L1 timeline extends, in years of life.

        Returns:
            A :class:`ZodiacalReleasingModel`.

        Raises:
            KerykeionException: For an unknown ``lot``, an unresolvable lot
                (missing birth time), or an unparseable ``target_date``.
        """
        return _native.zodiacal_releasing_from_subject(
            subject=subject,
            lot=lot,
            levels=levels,
            target_date=target_date,
            life_cap_years=life_cap_years,
            signs=SIGN_CODES,
            general_years=GENERAL_YEARS,
            rulers=TRADITIONAL_RULERS,
            tropical_year_days=TROPICAL_YEAR_DAYS,
        )
