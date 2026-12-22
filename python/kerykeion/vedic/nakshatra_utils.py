# -*- coding: utf-8 -*-
"""Calculate Nakshatra placement for an astrological point.

Nakshatras divide the sidereal zodiac into 27 equal segments of 13°20'.
The absolute sidereal longitude (0-360) is used to determine which
nakshatra a point falls in, along with the pada (quarter 1-4) and
the Vimsottari Dasha lord.

This function takes the longitude it is given and divides the circle: it
applies no ayanamsa of its own, so the caller must hand it a SIDEREAL
longitude. ``AstrologicalSubjectFactory`` does exactly that — a sidereal
chart's own longitudes, or a non-sidereal chart's rotated by its
``nakshatra_ayanamsa`` — and a caller working from raw tropical positions
must subtract the ayanamsa itself, or every result lands about two
nakshatras away.
"""

from __future__ import annotations

from .nakshatra_data import NAKSHATRAS, get_dasha_lord
from kerykeion import _native


def calculate_nakshatra(abs_pos: float) -> dict:
    """Calculate Nakshatra data for a given absolute zodiacal position.

    Args:
        abs_pos: Absolute SIDEREAL longitude (0-360 degrees). No ayanamsa is
            applied here: a tropical longitude passed in is divided as if it
            were sidereal, which lands about two nakshatras off.

    Returns:
        Dict with keys:
            nakshatra: Name of the nakshatra (e.g. "Rohini")
            nakshatra_number: Number 1-27
            nakshatra_pada: Pada (quarter) 1-4
            nakshatra_lord: Vimsottari Dasha lord planet name
    """
    return _native.vedic_calculate_nakshatra(longitude=abs_pos)
