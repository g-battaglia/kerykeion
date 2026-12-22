# -*- coding: utf-8 -*-
# ruff: noqa: E501, I001
"""
Secondary progressions factory.

The *secondary progression* is the most widely used predictive technique
in Western astrology. Its symbolism is "a day for a year": the chart
calculated for the natal location ``N`` real days after birth represents
the ``N``-th year of the native's life. The Sun progresses ~1° / year, the
Moon ~12° / year, and the slower planets shift only a few degrees in a
lifetime — most of the predictive value sits in the fast bodies and in
their angular contacts with the natal chart.

This factory wraps :class:`AstrologicalSubjectFactory` to build the
progressed chart for any target moment, reusing all of the natal subject's
calculation settings (zodiac type, sidereal mode, house system,
perspective, active points, altitude, location, timezone).

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

import logging  # noqa: F401
from datetime import datetime, timezone  # noqa: F401
from typing import Any, Dict, List, Mapping, Optional, Sequence  # noqa: F401

from pydantic import Field  # noqa: F401
from kerykeion.schemas.models import SubscriptableBaseModel  # noqa: F401

from kerykeion.astrological_subject.factory import AstrologicalSubjectFactory  # noqa: F401
from kerykeion.aspects.utils import get_aspect_from_two_points  # noqa: F401
from kerykeion.aspects.orb_utils import (  # noqa: F401
    OrbAdjustmentStrategy,
    PointOrbAdjustment,
    has_aspect_keyed_adjustments,
    resolve_pair_orb_adjustment,
    resolve_pair_orb_adjustments_for_aspects,
    validate_point_orb_adjustments,
)  # noqa: F401
from kerykeion.ephemeris_backend.backend import ephe  # noqa: F401
from kerykeion.schemas.models import AstrologicalSubjectModel  # noqa: F401
from kerykeion.schemas import KerykeionException  # noqa: F401
from kerykeion.predictive.utils import gather_active_points, build_aspect_settings, PTOLEMAIC_ASPECTS  # noqa: F401
from kerykeion.utilities.core import datetime_to_julian, get_available_astrological_points_list  # noqa: F401

import kerykeion.predictive.utils
from kerykeion import _native

# Mean tropical year (epoch J2000) — the "year" unit of the day-for-a-year
# method. Previously 365.25 (the Julian year), which contradicted this name
# and drifted from reference progressed-chart calculators by up to ~3.5 min
# on long progression spans; 365.24219 is the astronomically correct value.
DAYS_PER_TROPICAL_YEAR = 365.24219

class ProgressedToNatalAspectModel(SubscriptableBaseModel):
    """A progressed-to-natal aspect contact — the predictive timing signal."""

    progressed_point: str = Field(description="Name of the progressed (moving) point.")
    natal_point: str = Field(description="Name of the natal (receiving) point.")
    progressed_abs_pos: float
    natal_abs_pos: float
    aspect: str
    aspect_degrees: int
    orb: float


class ProgressedPointModel(SubscriptableBaseModel):
    """A natal point next to its secondary-progressed position.

    The per-point counterpart of :class:`SolarArcDirectedPointModel`'s
    ``sign_changed``: consumers highlighting progressed sign ingresses read
    the flag instead of re-deriving it by comparing sign strings.
    """

    name: str = Field(description="Name of the point (Sun, Moon, Mercury, ...).")
    natal_abs_pos: float = Field(description="Natal longitude (0-360).")
    progressed_abs_pos: float = Field(description="Progressed longitude (0-360).")
    natal_sign: str
    progressed_sign: str
    sign_changed: bool = Field(description="True if the progressed position is in a different sign than the natal one.")


class SecondaryProgressionsResultModel(SubscriptableBaseModel):
    """Full secondary progressions result: progressed subject + cross-aspects."""

    natal_name: str
    target_iso_utc_datetime: str = Field(description="Target moment — the real-world date requested (ISO UTC).")
    ephemeris_iso_utc_datetime: str = Field(
        description=(
            "Ephemeris date — the actual date looked up in the ephemeris. "
            "E.g. for a subject born 1990-01-01 progressed to 2026, this "
            "is ~36 days after birth: 1990-02-06."
        )
    )
    progressed_subject: AstrologicalSubjectModel
    progressed_points: List[ProgressedPointModel] = Field(
        default_factory=list,
        description="Natal-vs-progressed comparison per point, with the sign_changed ingress flag.",
    )
    progressed_to_natal_aspects: List[ProgressedToNatalAspectModel] = Field(default_factory=list)



class SecondaryProgressionFactory:
    """Compute the secondary-progressed chart for a given target moment.

    Example::

        from kerykeion import AstrologicalSubjectFactory, SecondaryProgressionFactory

        natal = AstrologicalSubjectFactory.from_birth_data(
            "John", 1990, 6, 15, 14, 30,
            lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False,
        )
        progressed = SecondaryProgressionFactory.compute(
            natal,
            target_iso_utc_datetime="2026-04-25T00:00:00Z",
        )
        print(progressed.sun.sign, progressed.moon.sign)

    The returned object is a regular :class:`AstrologicalSubjectModel` whose
    ``year/month/day/hour/minute`` fields refer to the *progressed* moment
    (i.e. the moment ``birth_date + delta_years_in_days``), so every
    downstream tool (aspects, dignities, chart drawer) keeps working
    transparently.

    Progressed angles convention (Asc/MC/houses):
        This factory casts a complete chart for the progressed instant at the
        natal location — the **"Q2 / daily houses"** convention. The
        progressed MC is therefore the actual MC of the sky on the ephemeris
        date, sweeping a full ~360° per year of life, and the Ascendant and
        house cusps move with it. This differs from the mainstream default of
        astro.com and Astro-Seek, which keep the *solar-arc-advanced* MC
        (natal MC + the Sun's progressed arc, ~1°/year) and derive the
        Ascendant/houses from that slow-moving MC. Progressed **planet**
        positions are identical under both conventions; only the angles and
        house cusps (and anything derived from them, such as house
        placements) differ — so the progressed Asc/MC reported here will not
        match astro.com's default output.
    """









    @staticmethod
    def compute(
        natal_subject: AstrologicalSubjectModel,
        *,
        target_iso_utc_datetime: Optional[str] = None,
        target_year: Optional[int] = None,
        progressed_subject_name: Optional[str] = None,
    ) -> AstrologicalSubjectModel:
        """Build the secondary-progressed chart for ``natal_subject`` at the
        requested target moment.

        Args:
            natal_subject: A fully-built natal :class:`AstrologicalSubjectModel`.
                All calculation settings (zodiac type, sidereal mode,
                house system, perspective, altitude, active points) are
                copied from this subject so the progressed chart stays
                consistent with the natal one.
            target_iso_utc_datetime: ISO-8601 UTC timestamp of the target
                moment (e.g. ``"2026-04-25T00:00:00Z"``). Mutually
                exclusive with ``target_year``.
            target_year: Convenience: the calendar year for which to
                progress (the moment used is January 1st of that year at
                00:00 UTC). Mutually exclusive with ``target_iso_utc_datetime``.
            progressed_subject_name: Optional override for the returned
                subject's ``name``. Defaults to
                ``"<natal.name> (Progressed YYYY-MM-DD)"``.

        Returns:
            An :class:`AstrologicalSubjectModel` representing the progressed
            chart at the natal location.

        Raises:
            KerykeionException: If neither ``target_iso_utc_datetime`` nor
                ``target_year`` is supplied, or if both are supplied, or
                if the natal subject is missing critical data.

        Note:
            Angles and house cusps follow the "Q2 / daily houses" convention:
            they are the real angles of the sky at the progressed instant
            (progressed MC ≈ 360°/year), NOT the solar-arc-advanced angles
            (~1°/year) that astro.com / Astro-Seek report by default.
            Progressed planet positions are unaffected by this choice. See
            the class docstring for details.
        """
        return _native.secondary_progression_compute(
            natal=natal_subject,
            iso=target_iso_utc_datetime,
            year=target_year,
            name=progressed_subject_name,
            days=DAYS_PER_TROPICAL_YEAR,
        )

    @staticmethod
    def compute_full(
        natal_subject: AstrologicalSubjectModel,
        *,
        target_iso_utc_datetime: Optional[str] = None,
        target_year: Optional[int] = None,
        progressed_subject_name: Optional[str] = None,
        active_points: Optional[Sequence[str]] = None,
        compute_aspects: bool = True,
        aspect_orb: float = 3.0,
        aspects: Optional[Sequence[str]] = None,
        point_orb_adjustments: Optional[Mapping[str, PointOrbAdjustment]] = None,
        point_orb_adjustment_strategy: OrbAdjustmentStrategy = "max_explicit",
    ) -> SecondaryProgressionsResultModel:
        """Build the progressed chart with optional progressed-to-natal aspects.

        Wraps :meth:`compute` and adds cross-chart aspect detection, following
        the same pattern as :meth:`SolarArcFactory.compute`. The progressed
        angles follow the same "Q2 / daily houses" convention as
        :meth:`compute` (progressed MC ≈ 360°/year, unlike astro.com's
        solar-arc-advanced default — see the class docstring).

        Args:
            natal_subject: Fully-built natal subject.
            target_iso_utc_datetime: ISO-8601 UTC target timestamp.
            target_year: Convenience target year (Jan 1 00:00 UTC).
            progressed_subject_name: Optional name override for the progressed
                subject.
            active_points: Points to include in aspect detection.
                Defaults to :data:`DEFAULT_PREDICTIVE_POINTS`.
            compute_aspects: If ``True`` (default), compute the progressed-to-
                natal aspect list.
            aspect_orb: Orb in degrees for cross-aspect detection (default 3.0,
                the conventional tight orb for predictive work).
            aspects: Optional whitelist of aspect names to detect.
            point_orb_adjustments: Optional per-point orb adjustment table.
                ``None`` (default) means no adjustment — progressions use a
                flat, tight orb regardless of which point is involved.
            point_orb_adjustment_strategy: How to combine the two points'
                adjustments when a table is supplied (default ``"max_explicit"``).

        Returns:
            A :class:`SecondaryProgressionsResultModel` with the progressed subject
            and (optionally) the cross-aspect contacts.
        """
        # Validate the WHOLE table up front, like the AspectsFactory entry
        # points do: the per-pair resolver only ever validates the leaves it
        # resolves, so a typo'd aspect key or a non-finite leaf outside the
        # selected aspects would otherwise be silently ignored.
        return _native.secondary_progression_full(
            natal=natal_subject,
            iso=target_iso_utc_datetime,
            year=target_year,
            name=progressed_subject_name,
            active=active_points,
            enabled=compute_aspects,
            orb=aspect_orb,
            aspects=aspects,
            adjustments=point_orb_adjustments,
            strategy=point_orb_adjustment_strategy,
            days=DAYS_PER_TROPICAL_YEAR,
            default_points=kerykeion.predictive.utils.DEFAULT_PREDICTIVE_POINTS,
            ptolemaic=PTOLEMAIC_ASPECTS,
            aspect_table=kerykeion.predictive.utils.DEFAULT_CHART_ASPECTS_SETTINGS,
            result_type=SecondaryProgressionsResultModel,
        )
