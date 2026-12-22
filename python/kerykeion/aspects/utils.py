# -*- coding: utf-8 -*-
"""
This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

import logging

from kerykeion import _native

difdeg2n = _native.aspect_difdeg2n
from typing import Mapping, Optional, Union, get_args
from kerykeion.schemas.models import AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel
from kerykeion.schemas.literals import AspectMovementType, AstrologicalPoint
from kerykeion.schemas.settings_models import KerykeionSettingsCelestialPointModel
from kerykeion.settings.chart_defaults import DEFAULT_CELESTIAL_POINTS_SETTINGS, _CelestialPointSetting


# The closed catalog of recognized astrological point names (planets, nodes,
# asteroids, TNOs, fixed stars, Arabic parts, axes). Used to tell a genuine typo
# (not in the catalog → WARNING) from a known point simply absent from a given
# subject (e.g. disabled Chiron → DEBUG).
# Case-insensitive membership: a case-variant of a canonical name (e.g. 'sun'
# for 'Sun') is a case mismatch, not a typo, so it must be classified as
# known-but-absent (DEBUG) rather than a typo (WARNING). Point resolution above
# stays case-sensitive and unchanged — only the log classification is relaxed.


def get_aspect_from_two_points(
    aspects_settings: list[dict],
    point_one: Union[float, int],
    point_two: Union[float, int],
    extra_orb: Union[float, Mapping[str, float]] = 0.0,
):
    """
    Utility function to calculate the aspects between two points.

    Args:
        aspects_settings (list[dict]): List of aspect setting dictionaries.
        point_one (Union[float, int]): First point.
        point_two (Union[float, int]): Second point.
        extra_orb (Union[float, Mapping[str, float]]): Additive orb adjustment
            in degrees. A number applies to every aspect's base orb (e.g. a
            luminary widening); a mapping of aspect name → adjustment applies
            per aspect, with missing names getting ``0.0`` (callers resolve
            any ``"*"`` wildcard *before* building the mapping). Defaults to
            ``0.0``. The effective orb is clamped to ``>= 0.0``.

    Returns:
        dict: Dictionary containing the aspect details. The ``orbit`` field
        always reports the actual distance from exactness, not the tolerance
        window — ``extra_orb`` only widens which aspects qualify.
    """
    return _native.aspect_from_points(
        settings=aspects_settings,
        first=point_one,
        second=point_two,
        extra=extra_orb,
    )


def calculate_aspect_movement(
    point_one_abs_pos: float,
    point_two_abs_pos: float,
    aspect_degrees: float,
    point_one_speed: float,
    point_two_speed: float,
) -> AspectMovementType:
    """
    Determine whether the aspect orb is decreasing (Applying), increasing
    (Separating), or not changing (Static).

    This implementation uses a "lookahead" approach:
    1. Calculate the current orb (deviation from exact aspect).
    2. Project positions forward by a small time step (dt).
    3. Calculate the future orb.
    4. Compare: if future_orb < current_orb => Applying, else Separating.

    The function handles edge cases including:
    - Retrograde motion (negative speeds)
    - Boundary crossings at 0°/360°
    - Aspects > 180° (normalized correctly)
    - Extreme speed differences (e.g., Ascendant vs slow planets)
    - Very small orbs and speed differences

    Args:
        point_one_abs_pos (float): Absolute position of point 1 (0-360).
        point_two_abs_pos (float): Absolute position of point 2 (0-360).
        aspect_degrees (float): The exact aspect angle (e.g., 0, 60, 90, 120, 180).
            Can be > 180° (will be normalized).
        point_one_speed (float): Speed of point 1 in degrees/day (negative for retrograde).
        point_two_speed (float): Speed of point 2 in degrees/day (negative for retrograde).

    Returns:
        AspectMovementType: "Applying", "Separating", or "Static".

    Raises:
        ValueError: If speed values are None or if positions/aspect are invalid.

    Notes:
        - Static is returned when relative speed is effectively zero (< EPSILON)
        - The function uses a small time step (dt) for numerical differentiation
        - Precision: Changes in orb < EPSILON are considered Static
    """
    return _native.aspect_movement(
        first=point_one_abs_pos,
        second=point_two_abs_pos,
        aspect=aspect_degrees,
        first_speed=point_one_speed,
        second_speed=point_two_speed,
    )


def planet_id_decoder(planets_settings: list[KerykeionSettingsCelestialPointModel], name: str) -> int:
    """
    Check if the name of the planet is the same in the settings and return
    the correct id for the planet.
    """
    return _native.aspect_planet_id(settings=planets_settings, name=name)


def get_active_points_list(
    subject: Union[AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel],
    active_points: Optional[list] = None,
    *,
    celestial_points: Union[list[_CelestialPointSetting], list[dict]] = DEFAULT_CELESTIAL_POINTS_SETTINGS,
) -> list:
    """
    Given an astrological subject and the settings, return a list of the active points.

    Args:
        subject (AstrologicalSubject): The astrological subject to get the active points from.
        active_points (list, optional): List of active point names to filter. Defaults to None.
        celestial_points (Union[list[_CelestialPointSetting], list[dict]]): Settings for celestial points.

    Returns:
        list: List of the active points.
    """
    return _native.aspect_active_points(
        subject=subject,
        requested=active_points,
        settings=celestial_points,
    )


# Binding identity metadata for native generic min/max comparison paths.
