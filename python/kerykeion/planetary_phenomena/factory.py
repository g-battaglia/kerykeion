# -*- coding: utf-8 -*-
"""Calculate planetary phenomena (elongation, phase, magnitude, etc.).

Uses ``ephe.pheno_ut()`` which returns:
    [0] phase angle (degrees)
    [1] phase (illuminated fraction, 0-1)
    [2] elongation (degrees from Sun)
    [3] apparent diameter (degrees)
    [4] apparent magnitude

For Mercury and Venus, the elongation and Sun position are used to
determine morning/evening star status. That pair of flags is purely
geometric — which side of the Sun the planet stands on — and says nothing
about whether the planet can actually be seen. Visibility is a separate
field, ``solar_phase``: it reads the elongation against three configurable
cut-offs and names the body cazimi, combust, under the beams, or free.
"""

from __future__ import annotations

# ruff: noqa: E501,F401,I001

from kerykeion import _native

import logging
from typing import List, Optional

from kerykeion.ephemeris_backend.backend import ephe, ephemeris_session
from kerykeion.predictive.utils import validate_julian_day
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.settings.config_constants import POINT_NUMBER_MAP

from kerykeion.schemas.literals import SolarPhase
from kerykeion.schemas.models import (
    AstrologicalSubjectModel,
    PlanetaryPhenomenaModel,
    PlanetaryPhenomenaCollectionModel,
    SolarPhaseThresholdsModel,
)


# Planets for which phenomena are meaningful (not fixed stars, nodes, etc.)

# Planets that can be morning/evening stars


def classify_solar_phase(elongation: float, thresholds: SolarPhaseThresholdsModel) -> SolarPhase:
    """Name a body's condition relative to the Sun from its elongation.

    The cut-offs are walked from the inside out and every comparison is strict,
    so a body sitting exactly on one takes the outer name.

    The argument is the elongation as the ephemeris reports it: a TRUE angular
    separation, latitude included. It is not the difference in ecliptic
    longitude, which is what the tradition's tables were built on. The two part
    company for a body off the ecliptic — Mercury can share the Sun's longitude
    while standing three degrees away from it in the sky — and the separation is
    the honest quantity to ask about visibility, so it is the one used here.

    Args:
        elongation: Angular distance from the Sun in degrees (0-180).
        thresholds: The three cut-offs to read it against.

    Returns:
        One of ``"cazimi"``, ``"combust"``, ``"under_the_beams"``, ``"free"``.
    """
    return _native.phenomena_classify(elongation=elongation, value=thresholds)


class PlanetaryPhenomenaFactory:
    """Calculate observational phenomena for planets.

    Computes elongation, illumination fraction, phase angle, apparent
    diameter/magnitude, morning/evening star status, and the condition
    relative to the Sun (``solar_phase``).

    Example:
        >>> from kerykeion import PlanetaryPhenomenaFactory
        >>> results = PlanetaryPhenomenaFactory.from_subject(subject)
    """

    @staticmethod
    def from_subject(
        subject: AstrologicalSubjectModel,
        planets: Optional[List[str]] = None,
        solar_phase_thresholds: Optional[SolarPhaseThresholdsModel] = None,
    ) -> PlanetaryPhenomenaCollectionModel:
        """Calculate phenomena from an existing astrological subject.

        Args:
            subject: An astrological subject with a known Julian Day.
            planets: Optional list of planet names. Defaults to all planets.
            solar_phase_thresholds: Optional cut-offs for ``solar_phase``.
                Defaults to the classical 0.2833° / 8.5° / 17°; whatever is
                used is echoed on the returned collection.

        Returns:
            PlanetaryPhenomenaCollectionModel with phenomena for each planet.
        """
        return _native.phenomena_from_subject(
            subject=subject,
            planets=planets,
            solar_phase_thresholds=solar_phase_thresholds,
        )

    @staticmethod
    def from_julian_day(
        julian_day: float,
        planets: Optional[List[str]] = None,
        solar_phase_thresholds: Optional[SolarPhaseThresholdsModel] = None,
    ) -> PlanetaryPhenomenaCollectionModel:
        """Calculate phenomena from a Julian Day number.

        Args:
            julian_day: Julian Day number.
            planets: Optional list of planet names. Defaults to all planets.
            solar_phase_thresholds: Optional cut-offs for ``solar_phase``.
                Defaults to the classical 0.2833° / 8.5° / 17°; whatever is
                used is echoed on the returned collection.

        Returns:
            PlanetaryPhenomenaCollectionModel with phenomena for each planet.
        """
        return _native.phenomena_from_julian_day(
            day=julian_day,
            planets=planets,
            solar_phase_thresholds=solar_phase_thresholds,
        )
