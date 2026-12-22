# ruff: noqa: E501, F401, I001
# -*- coding: utf-8 -*-
"""
Primary Directions Factory (v6.0)

Implements Placidus semi-arc primary directions ("under the pole" variant) —
the most widely used method in classical/traditional astrology for predicting
life events. Formulas follow the standard recipe as documented in
M. Gansten, "Primary Directions: Astrology's Old Master Technique".

Algorithm:
    1. Convert each point's position to true equatorial coordinates (RA, Dec).
    2. Compute the ascensional difference at the birth latitude:
           AD_phi = asin(tan(dec) * tan(geo_lat))
       and from it the diurnal/nocturnal semi-arcs:
           DSA = 90 + AD_phi,  NSA = 90 - AD_phi
    3. Compute the meridian distance (MD) from the nearer meridian: from the
       MC when the point is above the horizon (|MD_MC| <= DSA), from the IC
       otherwise.
    4. Compute the pole of the significator ("under the pole" recipe):
           AD_P = (MD / SA) * AD_phi      # proportional ascensional difference
           pole = atan(sin(AD_P) / tan(dec))
       A point on the meridian (MD ~ 0) has pole 0 — directions to the MC/IC
       are pure right-ascension arcs.
    5. Build each promissor's aspect points on the ECLIPTIC: longitude
       lambda_promissor +/- aspect with latitude 0, converted to RA/Dec
       through the obliquity.
    6. Take the oblique ascension (eastern significators) or oblique
       descension (western significators) of the aspect point under the
       significator's pole:
           OA = RA - AD,  OD = RA + AD,  AD = asin(tan(dec) * tan(pole))
    7. Arc of direction:
           direct   = (OA_promissor - OA_significator) mod 360
           converse = 360 - direct
       Both are reported as separate entries (``is_converse`` marker).

       .. warning::
           The converse arc here is the arithmetic complement of the direct
           arc, NOT the classical converse method (which swaps the roles of
           significator and promissor and recomputes the oblique ascension
           under the *promissor's* pole). Converse (``is_converse=True``)
           timings are therefore an approximation and should not be relied on
           for precise converse-direction work; a proper implementation is
           planned for a future release. Direct directions are unaffected.
    8. Convert the arc to years using the rate key (Ptolemy: 1 deg = 1 year,
       Naibod: 0.98564 deg = 1 year).

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from kerykeion import _native
import kerykeion.astrological_subject.factory as astrological_subject_factory

import logging
import math
from kerykeion.ephemeris_backend.backend import ephe, ephemeris_session
from typing import List, Optional, Literal, Tuple, cast
from pydantic import Field
from kerykeion.schemas.models import SubscriptableBaseModel

from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.schemas.literals import AstrologicalPoint
from kerykeion.schemas.models import AstrologicalSubjectModel







# MD (in degrees of RA) below which a point is treated as being on the meridian.


class SpeculumEntryModel(SubscriptableBaseModel):
    """Speculum (coordinate table) entry for a single celestial point."""
    name: str
    ecliptic_longitude: float = Field(description="Ecliptic longitude (0-360), in the subject's zodiac")
    right_ascension: float = Field(description="Right Ascension in degrees (0-360)")
    declination: float = Field(description="Declination in degrees (-90 to +90)")
    meridian_distance: float = Field(description="MD = signed angular distance from MC in RA degrees (-180 to 180)")
    semi_arc: float = Field(description="Semi-arc (diurnal if above horizon, nocturnal if below) in degrees")
    is_above_horizon: bool = Field(description="True if the point is above the horizon (|MD| <= DSA)")
    pole: float = Field(description="Placidian pole of the point ('under the pole' recipe)")
    oblique_ascension: float = Field(
        description="Oblique ascension (eastern hemisphere) or oblique descension (western) under own pole"
    )


class PrimaryDirectionModel(SubscriptableBaseModel):
    """A single primary direction result."""
    promissor: str = Field(description="The directed planet (moving point)")
    significator: str = Field(description="The receiving point (fixed target)")
    aspect: str = Field(description="Aspect type (conjunction, opposition, trine, square, sextile)")
    arc: float = Field(description="Arc of direction in degrees of RA")
    direction_years: float = Field(description="Equivalent years using the selected rate key")
    rate_key: str = Field(description="Rate key used (ptolemy or naibod)")
    is_converse: bool = Field(
        default=False,
        description="False for direct directions (with primary motion), True for converse (against it)",
    )


class PrimaryDirectionsFactory:
    """
    Factory for computing primary directions using the Placidus semi-arc method.

    Example:
        >>> subject = AstrologicalSubjectFactory.from_birth_data(
        ...     "John", 1940, 10, 9, 18, 30, "Liverpool", "GB"
        ... )
        >>> directions = PrimaryDirectionsFactory.compute(subject, max_years=80)
        >>> for d in directions:
        ...     print(f"Year {d.direction_years:.1f}: {d.promissor} {d.aspect} {d.significator}")
    """

    # Planets used as promissors and significators
    DIRECTION_POINTS = ["Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn",
                        "Ascendant", "Medium_Coeli"]

    ASPECT_ANGLES = {
        "conjunction": 0,
        "sextile": 60,
        "square": 90,
        "trine": 120,
        "opposition": 180,
    }

    @staticmethod
    def compute(
        subject: AstrologicalSubjectModel,
        *,
        max_years: float = 100,
        rate_key: Literal["ptolemy", "naibod"] = "ptolemy",
        aspects: Optional[List[str]] = None,
    ) -> List[PrimaryDirectionModel]:
        """
        Compute primary directions for a natal chart.

        Args:
            subject: The natal chart subject.
            max_years: Maximum number of years to compute directions for.
            rate_key: Conversion rate — "ptolemy" (1 deg = 1 year) or
                "naibod" (0.98564 deg = 1 year, the mean daily motion of the Sun).
            aspects: List of aspect names to compute. Defaults to all major aspects.

        Returns:
            List of PrimaryDirectionModel sorted by direction_years. Both
            direct and converse directions are included, distinguished by the
            ``is_converse`` field. For sextile, square and trine, both the
            dexter and sinister aspect points (lambda - aspect and
            lambda + aspect) are directed.

        Raises:
            KerykeionException: If ``rate_key`` is unknown or ``max_years`` is
                negative/non-finite.
        """
        return _native.primary_direction_compute(
            subject=subject,
            maximum=max_years,
            key=rate_key,
            aspects=aspects,
            points=PrimaryDirectionsFactory.DIRECTION_POINTS,
            angles=PrimaryDirectionsFactory.ASPECT_ANGLES,
            planets=astrological_subject_factory.STANDARD_PLANETS,
            result_type=PrimaryDirectionModel,
        )

    @staticmethod
    def compute_speculum(subject: AstrologicalSubjectModel) -> List[SpeculumEntryModel]:
        """Compute and return the speculum (coordinate table) for a chart."""
        return _native.primary_direction_speculum(
            subject=subject,
            points=PrimaryDirectionsFactory.DIRECTION_POINTS,
            angles=PrimaryDirectionsFactory.ASPECT_ANGLES,
            planets=astrological_subject_factory.STANDARD_PLANETS,
            result_type=SpeculumEntryModel,
        )
