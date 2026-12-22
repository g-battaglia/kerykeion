# ruff: noqa: E501, F401, I001
# -*- coding: utf-8 -*-
"""
Relationship Score Factory Module

This module calculates relationship scores between two astrological subjects using the
Ciro Discepolo method. It analyzes synastry aspects to generate numerical compatibility
scores with descriptive categories.

Key Features:
    - Point-based scoring system using synastry aspects
    - Configurable major/minor aspect filtering
    - Orbital precision weighting
    - Categorical score descriptions
    - Detailed score breakdown for transparency

Score Categories:
    - 0-5: Minimal relationship
    - 5-10: Medium relationship
    - 10-15: Important relationship
    - 15-20: Very important relationship
    - 20-30: Exceptional relationship
    - 30+: Rare exceptional relationship

Classes:
    RelationshipScoreFactory: Main factory for calculating relationship scores

Example:
    >>> from kerykeion import AstrologicalSubjectFactory
    >>> from kerykeion.relationship_score.factory import RelationshipScoreFactory
    >>>
    >>> person1 = AstrologicalSubjectFactory.from_birth_data("John", 1990, 5, 15, 12, 0, "New York", "US")
    >>> person2 = AstrologicalSubjectFactory.from_birth_data("Jane", 1988, 8, 22, 14, 30, "London", "GB")
    >>> factory = RelationshipScoreFactory(person1, person2)
    >>> score = factory.get_relationship_score()
    >>> print(f"Score: {score.score_value} ({score.score_description})")

Reference:
    Ciro Discepolo Method: http://www.cirodiscepolo.it/Articoli/Discepoloele.htm

Author: Giacomo Battaglia
Copyright: (C) 2025 Kerykeion Project
License: AGPL-3.0
"""

import logging
from kerykeion import _native
from typing import Optional

from kerykeion.aspects import AspectsFactory
from kerykeion.settings.config_constants import DISCEPOLO_SCORE_ACTIVE_ASPECTS
from kerykeion.schemas.models import (
    AstrologicalSubjectModel,
    RelationshipScoreAspectModel,
    RelationshipScoreModel,
    ScoreBreakdownItemModel,
)
from kerykeion.schemas.literals import RelationshipScoreDescription
from kerykeion.schemas.exceptions import KerykeionException

# Scoring constants
DESTINY_SIGN_POINTS = 5
HIGH_PRECISION_ORBIT_THRESHOLD = 2
MAJOR_ASPECT_POINTS_HIGH_PRECISION = 11
MAJOR_ASPECT_POINTS_STANDARD = 8
MINOR_ASPECT_POINTS = 4
SUN_ASCENDANT_ASPECT_POINTS = 4
MOON_ASCENDANT_ASPECT_POINTS = 4
VENUS_MARS_ASPECT_POINTS = 4


class RelationshipScoreFactoryV1:
    """
    Calculates relationship scores between two subjects using the Ciro Discepolo method.

    The scoring system evaluates synastry aspects between planetary positions to generate
    numerical compatibility scores with categorical descriptions.

    Score Ranges:
        - 0-5: Minimal relationship
        - 5-10: Medium relationship
        - 10-15: Important relationship
        - 15-20: Very important relationship
        - 20-30: Exceptional relationship
        - 30+: Rare exceptional relationship

    Args:
        first_subject (AstrologicalSubjectModel): First astrological subject
        second_subject (AstrologicalSubjectModel): Second astrological subject
        use_only_major_aspects (bool, optional): Filter to major aspects only. Defaults to True.
        axis_orb_limit (float | None, optional): Optional orb threshold for chart axes
            filtering during aspect calculation.

    Raises:
        KerykeionException: If either input is not an astrological subject model
            (e.g. None), or if the two subjects do not share the same reference
            frame (zodiac type, sidereal mode, perspective type).

    Reference:
        http://www.cirodiscepolo.it/Articoli/Discepoloele.htm
    """

    SCORE_MAPPING = [
        ("Minimal", 5),
        ("Medium", 10),
        ("Important", 15),
        ("Very Important", 20),
        ("Exceptional", 30),
        ("Rare Exceptional", 1e309),
    ]

    MAJOR_ASPECTS = {"conjunction", "opposition", "square", "trine", "sextile"}

    class _SubjectField:
        def __init__(self, field):
            self.field = field

        def __get__(self, factory, owner=None):
            if factory is None:
                return self
            return getattr(factory._state, self.field)

        def __set__(self, factory, subject):
            setattr(factory._state, self.field, subject)

    first_subject = _SubjectField("first_subject")
    second_subject = _SubjectField("second_subject")

    def __init__(
        self,
        first_subject: AstrologicalSubjectModel,
        second_subject: AstrologicalSubjectModel,
        use_only_major_aspects: bool = True,
        *,
        axis_orb_limit: Optional[float] = None,
    ):
        """Bind the two subjects and legacy V1 aspect-filter options.

        Inputs must share a calculation frame. use_only_major_aspects defaults
        to True; axis_orb_limit is an optional degree threshold. Invalid models
        or incompatible frames raise KerykeionException as described on the class.
        The getter performs scoring; this constructor does not return a score.
        """
        # A relationship score weighs the two natal charts against each other, so
        # it is only meaningful when both share the same reference frame (zodiac,
        # perspective, sidereal mode). Reject mixed frames early with a clear
        # error rather than emitting a plausible-but-meaningless score.
        _native.relationship_score_initialize(
            factory=self,
            first=first_subject,
            second=second_subject,
            major=use_only_major_aspects,
            axis=axis_orb_limit,
            active=DISCEPOLO_SCORE_ACTIVE_ASPECTS,
        )


    def get_relationship_score(self):
        """
        Calculates the complete relationship score using all evaluation methods.

        Returns:
            RelationshipScoreModel: Score object containing numerical value, description,
                destiny sign status, contributing aspects, and subject data.
        """
        # The Discepolo method is defined on Sun (destiny sign) and luminary
        # aspects: subjects built without the Sun cannot be scored — fail with
        # the documented exception type instead of a NoneType TypeError.
        return _native.relationship_score_compute(
            factory=self,
            state=self._state,
            major=self.use_only_major_aspects,
            major_aspects=self.MAJOR_ASPECTS,
            score_mapping=self.SCORE_MAPPING,
            destiny_sign_points=DESTINY_SIGN_POINTS,
            high_precision_orbit_threshold=HIGH_PRECISION_ORBIT_THRESHOLD,
            major_points_high_precision=MAJOR_ASPECT_POINTS_HIGH_PRECISION,
            major_points_standard=MAJOR_ASPECT_POINTS_STANDARD,
            minor_points=MINOR_ASPECT_POINTS,
            sun_ascendant_points=SUN_ASCENDANT_ASPECT_POINTS,
            moon_ascendant_points=MOON_ASCENDANT_ASPECT_POINTS,
            venus_mars_points=VENUS_MARS_ASPECT_POINTS,
        )


class RelationshipScoreFactory(RelationshipScoreFactoryV1):
    """Calculate a relationship score, using the fixed Discepolo V2 by default.

    Args:
        first_subject: First Tropical/Apparent Geocentric natal subject.
        second_subject: Second subject with Sun, Moon, Ascendant, Venus and Mars.
        use_only_major_aspects: V1-only option; requires score_version="v1".
        axis_orb_limit: V1-only degree limit; requires score_version="v1".
        score_version: "v2" (default) or explicit legacy "v1".

    V2 snapshots both subjects and returns independent results on every call.
    Its fixed recognition/award policy is reported in the result metadata.
    Physical longitudes and residuals retain full binary64 precision; only the
    separate scoring distance follows V2's floor-before-wrap convention.

    Raises:
        KerykeionException: Unsupported version/frame, incomplete or invalid
            positions, or V1-only options supplied while selecting V2.
    """

    def __init__(self, first_subject: AstrologicalSubjectModel,
                 second_subject: AstrologicalSubjectModel,
                 use_only_major_aspects: Optional[bool] = None, *,
                 axis_orb_limit: Optional[float] = None, score_version: str = "v2"):
        """Select V2 by default, or explicit score_version="v1" for legacy scoring.

        V2 snapshots two Tropical/Apparent Geocentric subjects with the five
        required scoring points. V1 alone accepts major-aspect/axis-orb options.
        Unsupported versions, frames, positions or V1-only options in V2 raise
        KerykeionException. See the class for precision and snapshot semantics.
        """
        _native.relationship_score_initialize_selected(
            factory=self,
            first=first_subject,
            second=second_subject,
            major=use_only_major_aspects,
            axis=axis_orb_limit,
            version=score_version,
            active=DISCEPOLO_SCORE_ACTIVE_ASPECTS,
        )

    def get_relationship_score(self):
        """Return fresh V2 audit data, or the explicitly selected V1 result."""
        return _native.relationship_score_compute_selected(
            factory=self,
            state=self._state,
            major_aspects=self.MAJOR_ASPECTS,
            score_mapping=self.SCORE_MAPPING,
            settings=(DESTINY_SIGN_POINTS, HIGH_PRECISION_ORBIT_THRESHOLD, MAJOR_ASPECT_POINTS_HIGH_PRECISION, MAJOR_ASPECT_POINTS_STANDARD, MINOR_ASPECT_POINTS, SUN_ASCENDANT_ASPECT_POINTS, MOON_ASCENDANT_ASPECT_POINTS, VENUS_MARS_ASPECT_POINTS),
        )
