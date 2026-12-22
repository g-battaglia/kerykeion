# -*- coding: utf-8 -*-
"""Calculate essential dignities for astrological points.

Essential dignities evaluate how well a planet can express itself in its
current zodiacal position. The Ptolemaic scoring system assigns:
    +5  Domicile (planet rules the sign)
    +4  Exaltation
    +3  Triplicity (by sect)
    +2  Term (Egyptian bounds)
    +1  Face (Chaldean decan)
     0  Peregrine (no dignity)
    -4  Fall
    -5  Detriment
"""

from __future__ import annotations

import math  # noqa: F401 -- public module alias
from typing import Optional

from .. import _native
from .data import (
    CHALDEAN_DECANS,
    DETRIMENT_RULERS,
    DIGNITY_PLANETS,
    DOMICILE_RULERS,
    EGYPTIAN_TERMS,
    EXALTATION_TABLE,
    FALL_TABLE,
    TRIPLICITY_RULERS,
)


def calculate_essential_dignity(
    planet_name: str,
    sign: str,
    element: str,
    position: float,
    is_diurnal: bool,
) -> dict:
    """Calculate essential dignity data for a planet.

    Args:
        planet_name: Name of the planet (e.g. "Mars").
        sign: 3-letter sign abbreviation (e.g. "Ari").
        element: Element of the sign (e.g. "Fire").
        position: Degree within the sign (0-30).
        is_diurnal: Whether the chart is diurnal (day chart).

    Returns:
        Dict with keys: decan_number, decan_ruler, term_ruler,
        essential_dignity, dignity_score. All None for non-classical planets.
    """
    return _native.dignity_calculate(
        planet_name=planet_name,
        sign=sign,
        element=element,
        position=position,
        is_diurnal=is_diurnal,
        decans=CHALDEAN_DECANS,
        detriments=DETRIMENT_RULERS,
        planets=DIGNITY_PLANETS,
        domiciles=DOMICILE_RULERS,
        terms=EGYPTIAN_TERMS,
        exaltations=EXALTATION_TABLE,
        falls=FALL_TABLE,
        triplicities=TRIPLICITY_RULERS,
    )
