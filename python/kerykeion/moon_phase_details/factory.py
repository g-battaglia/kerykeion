# -*- coding: utf-8 -*-
"""
Moon Phase Details Factory

This module defines the `MoonPhaseDetailsFactory`, a lightweight helper that
builds a complete `MoonPhaseOverviewModel` from an existing
`AstrologicalSubjectModel`.

Compared to the legacy `LunarPhaseModel` attached to subjects, this factory
produces a richer, UI-oriented structure that includes:

    - Normalized phase information and qualitative labels
    - Approximate illumination and age in days
    - Surrounding major phases (previous/next New, First Quarter, Full, Last Quarter)
    - Next global solar and lunar eclipses (via LibEphemeris)
    - Approximate sunrise, sunset, solar noon and day length for the subject location
    - Moonrise and moonset for the subject's civil day (absent on the days that have neither)
    - Apparent Sun position (altitude, azimuth, distance)
    - Simple Sun/Moon zodiac signs snapshot

The goal is to keep the public API very simple:

    - You create an `AstrologicalSubjectModel` with `AstrologicalSubjectFactory`
    - You pass that subject to `MoonPhaseDetailsFactory.from_subject(...)`
    - You get back a `MoonPhaseOverviewModel` ready for serialization or UI use
"""

from __future__ import annotations

from kerykeion import _native
from kerykeion.moon_phase_details import utils as moon_utils


from kerykeion.schemas.models import (
    AstrologicalSubjectModel,
    KerykeionPointModel,
    LunarPhaseModel,
    MoonPhaseOverviewModel,
    MoonPhaseMoonSummaryModel,
    MoonPhaseZodiacModel,
    MoonPhaseMoonDetailedModel,
    MoonPhaseIlluminationDetailsModel,
    MoonPhaseLocationModel,
    MoonPhaseUpcomingPhasesModel,
    MoonPhaseMajorPhaseWindowModel,
    MoonPhaseEventMomentModel,
    MoonPhaseSunInfoModel,
    MoonPhaseSolarEclipseModel,
    MoonPhaseEclipseModel,
    MoonPhaseSunPositionModel,
)
from kerykeion.moon_phase_details.utils import (
    safe_parse_iso_datetime,
    describe_solar_eclipse_type,
    describe_lunar_eclipse_type,
    compute_next_solar_eclipse_jd,
    compute_next_lunar_eclipse_jd,
    compute_rise_set_ephe,
    compute_sun_rise_set_ephe,
    compute_sun_transit_ephe,
    compute_lunar_phase_jd,
    compute_sun_position,
)
from kerykeion.ephemeris_backend.backend import ephemeris_session, ephe
from kerykeion.schemas.literals import LunarPhaseEmoji, LunarPhaseName, LunarPhaseStage
from kerykeion.utilities.core import (
    datetime_to_julian,
    is_ambiguous,
    is_nonexistent,
    julian_to_datetime,
    localize_naive,
    lunar_major_phase_from_degrees,
    lunar_stage_from_degrees,
)




# Mean synodic month length in days (lunation period)
# This is the average time from New Moon to New Moon.
# Value from Chapront ELP 2000-82B lunar theory
# Source: https://eclipse.gsfc.nasa.gov/SEhelp/moonorbit.html
# Note: Actual lunations vary between ~29.27 and ~29.83 days due to orbital eccentricity
SYNODIC_MONTH_DAYS = 29.530588853


class MoonPhaseDetailsFactory:
    """
    Factory for generating high-level moon phase context models.

    This factory has a single, simple entry point:

        - `from_subject(subject: AstrologicalSubjectModel, ...)`

    It assumes you already created an `AstrologicalSubjectModel` using
    `AstrologicalSubjectFactory` (or equivalent), and enriches it with
    contextual moon/sun information in a `MoonPhaseOverviewModel`.
    """

    @classmethod
    def from_subject(
        cls,
        subject: AstrologicalSubjectModel,
        *,
        using_default_location: bool = False,
        location_precision: int = 0,
    ) -> MoonPhaseOverviewModel:
        """
        Build a `MoonPhaseOverviewModel` from an existing astrological subject.

        Args:
            subject: AstrologicalSubjectModel with at least Sun, Moon, and
                time/location data. The subject's `lunar_phase` attribute is
                used when available.
            using_default_location: Whether the location used comes from a
                default configuration (useful for API consumers).
            location_precision: Optional precision indicator for the location.

        Returns:
            MoonPhaseOverviewModel with moon summary, sun summary and
            basic location metadata.
        """
        return _native.moon_details(
            subject=subject,
            default_location=using_default_location,
            precision=location_precision,
            synodic=SYNODIC_MONTH_DAYS,
            path=moon_utils.EPHE_DATA_PATH,
            au=moon_utils.AU_KM,
            pressure=moon_utils.STANDARD_ATMOSPHERIC_PRESSURE_HPA,
            temperature=moon_utils.STANDARD_TEMPERATURE_CELSIUS,
            bits=(moon_utils.ECL_TOTAL, moon_utils.ECL_ANNULAR_TOTAL, moon_utils.ECL_ANNULAR, moon_utils.ECL_PARTIAL, moon_utils.ECL_PENUMBRAL),
        )


__all__ = ["MoonPhaseDetailsFactory"]
