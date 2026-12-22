"""
This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

# Source annotation spellings and explicit import aliases preserve public re-exports.
# ruff: noqa: PLC0414, UP006, UP035, UP045
from typing import List as List
from typing import Optional, Tuple
from typing import cast as cast

from kerykeion import _native
from kerykeion.schemas.exceptions import KerykeionException as KerykeionException
from kerykeion.schemas.literals import ClassicalPlanet as ClassicalPlanet
from kerykeion.schemas.models import AstrologicalSubjectModel, FirdariaModel
from kerykeion.schemas.models import FirdariaPeriodModel as FirdariaPeriodModel
from kerykeion.schemas.models import FirdariaSubPeriodModel as FirdariaSubPeriodModel
from kerykeion.utilities.core import civil_jd as civil_jd
from kerykeion.utilities.core import jd_to_iso_datetime as jd_to_iso_datetime
from kerykeion.utilities.core import (
    parse_astronomical_iso_moment as parse_astronomical_iso_moment,
)
from kerykeion.utilities.core import (
    resolve_subject_local_moment as resolve_subject_local_moment,
)
from kerykeion.utilities.core import (
    resolve_subject_local_now as resolve_subject_local_now,
)

# A firdaria "year" is the Julian year of 365.25 days — the convention shared
# by the common two-level implementations this factory is validated against.
# (Zodiacal releasing uses the tropical year; the two techniques carry their
# own historical conventions and are deliberately not unified.)
JULIAN_YEAR_DAYS = 365.25

# Major-period sequences (lord, years). Day charts open with the Sun, night
# charts with the Moon; the two lunar nodes close the 75-year cycle.
DIURNAL_SEQUENCE: Tuple[Tuple[str, int], ...] = (
    ("Sun", 10),
    ("Venus", 8),
    ("Mercury", 13),
    ("Moon", 9),
    ("Saturn", 11),
    ("Jupiter", 12),
    ("Mars", 7),
    ("North_Node", 3),
    ("South_Node", 2),
)
NOCTURNAL_SEQUENCE: Tuple[Tuple[str, int], ...] = (
    ("Moon", 9),
    ("Saturn", 11),
    ("Jupiter", 12),
    ("Mars", 7),
    ("Sun", 10),
    ("Venus", 8),
    ("Mercury", 13),
    ("North_Node", 3),
    ("South_Node", 2),
)

# The nodes rule no sub-periods and are excluded from the sub-lord ring.
NODES = frozenset({"North_Node", "South_Node"})


# How far the timeline is unrolled, in years of life. The 75-year cycle
# repeats, so the cap only bounds the output length.
DEFAULT_LIFE_CAP_YEARS = 120


class FirdariaFactory:
    """Compute the firdaria periods of a chart.

    All date arithmetic runs on Julian Days over the subject's LOCAL
    wall-clock anchor (never ``datetime``), so deep-BCE births — which the
    engine supports elsewhere — build a timeline too.

    Example:
        >>> from kerykeion import AstrologicalSubjectFactory, FirdariaFactory
        >>> subject = AstrologicalSubjectFactory.from_birth_data(
        ...     "Jane", 1990, 6, 15, 12, 0, lat=41.9, lng=12.5, tz_str="Europe/Rome")
        >>> firdaria = FirdariaFactory.from_subject(subject, target_date="2026-06-04")
        >>> firdaria.periods[0].lord in ("Sun", "Moon")
        True
    """

    @classmethod
    def from_subject(
        cls,
        subject: AstrologicalSubjectModel,
        *,
        target_date: Optional[str] = None,
        life_cap_years: int = DEFAULT_LIFE_CAP_YEARS,
    ) -> FirdariaModel:
        """Build the firdaria timeline for a subject.

        Args:
            subject: The natal chart. Requires a real sect: ``is_diurnal``
                must be a boolean. A midpoint composite (``None``) has no
                horizon and is rejected — never guessed.
            target_date: ISO date or datetime the current period is resolved
                against; astronomical year numbering is accepted (e.g.
                ``'-0550-10-07'``). When omitted, now in the subject's
                timezone.
            life_cap_years: How far the timeline is unrolled.

        Returns:
            A :class:`FirdariaModel`.

        Raises:
            KerykeionException: When the sect is unresolvable, the birth
                moment is missing, or ``target_date`` is unparseable.
        """
        return _native.firdaria_from_subject(
            subject=subject,
            target_date=target_date,
            life_cap_years=life_cap_years,
        )
