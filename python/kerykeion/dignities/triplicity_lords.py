# -*- coding: utf-8 -*-
"""Classical (Dorothean) triplicity lords.

Exposes the three triplicity rulers of an element, ordered by sect. This is the
rulership set used for the traditional triplicity-lords technique (e.g. dividing
a topic into thirds of time). It is deliberately kept separate from the
essential-dignity *score*, which credits only the in-sect lord with +3 — see
``kerykeion.dignities.data.TRIPLICITY_RULERS`` and ``_compute_dignity``.
"""

from __future__ import annotations

from typing import Literal  # noqa: F401 -- original public alias retained

from kerykeion import _native
from kerykeion.schemas import KerykeionException
from kerykeion.schemas.literals import Element
from kerykeion.schemas.models import TriplicityLordsModel

from .data import TRIPLICITY_RULERS


def get_triplicity_lords(element: Element, is_diurnal: bool) -> TriplicityLordsModel:
    """Return the three Dorothean triplicity lords of ``element``, ordered by sect.

    Args:
        element: Triplicity element — ``"Fire"``, ``"Earth"``, ``"Air"`` or ``"Water"``.
        is_diurnal: ``True`` for a day chart, ``False`` for a night chart. This
            selects which lord is ``primary`` (in-sect) and which is ``secondary``
            (out-of-sect); the participating lord is the same for both sects.

    Returns:
        A :class:`~kerykeion.schemas.models.TriplicityLordsModel` with
        ``primary`` (in-sect lord), ``secondary`` (out-of-sect lord) and
        ``participating`` (active in both sects).

    Raises:
        KerykeionException: If ``element`` is not one of the four classical elements.
    """
    return _native.dignity_triplicity(
        element=element,
        is_diurnal=is_diurnal,
        triplicities=TRIPLICITY_RULERS,
        model=TriplicityLordsModel,
    )
