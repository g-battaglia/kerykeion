# -*- coding: utf-8 -*-
"""Calculate planetary nodes and apsides for any planet.

For each planet, computes:
- Ascending node: where the orbit crosses the ecliptic northward
- Descending node: where the orbit crosses southward
- Periapsis: closest point of the orbit to the body it goes round
- Apoapsis: farthest point of the orbit from that body

The apsides are exposed twice. ``periapsis``/``apoapsis`` are the generic
names and are always right; ``perihelion``/``aphelion`` are the older fields,
kept for compatibility, and name the Sun. For the eight planets the two pairs
say the same thing. For the MOON they do not: the Moon goes round the Earth,
so its apsides are the perigee and the apogee — the far one being the point
the tradition calls the Black Moon Lilith. ``apsis_kind`` says which reading
applies, and is ``"geocentric"`` for the Moon alone.

The Sun is NOT supported: it has no geocentric orbital nodes or apsides
(the ephemeris returns all-zero placeholders for it), so it is excluded
from the defaults and an explicit request for it raises a
:class:`KerykeionException`.

Native function: ephe.nod_aps_ut(jd_ut, planet, method, iflag)
Methods: NODBIT_MEAN (mean elements), NODBIT_OSCU (osculating/instantaneous)
"""

from __future__ import annotations

# ruff: noqa: F401,I001

import logging
from typing import Any, Dict, List, Optional

from kerykeion import _native
from kerykeion.ephemeris_backend.backend import ephe, ephemeris_session
from kerykeion.predictive.utils import validate_julian_day

from kerykeion.schemas import KerykeionException
from kerykeion.schemas.literals import ApsisKind, AstrologicalPoint
from kerykeion.schemas.models import (
    AstrologicalSubjectModel,
    KerykeionPointModel,
    SubscriptableBaseModel,
)
from kerykeion.utilities.core import get_kerykeion_point_from_degree
from pydantic import Field, model_validator


NODBIT_MEAN = 1
NODBIT_OSCU = 2


class PlanetaryNodeModel(SubscriptableBaseModel):
    """Nodes and apsides for a single planet.

    The apsides appear under two pairs of names holding the same two points.
    ``periapsis``/``apoapsis`` are generic and always correct;
    ``perihelion``/``aphelion`` are DEPRECATED — they name the Sun, which is
    right for the planets and wrong for the Moon, whose apsides are geocentric
    (perigee and apogee). Read ``apsis_kind`` to know which is in force. The
    old pair is kept, and populated, so nothing that reads it breaks.

    "The same two points" is meant literally: ``periapsis is perihelion`` and
    ``apoapsis is aphelion`` — one object under two names, not two objects that
    happen to agree (see :meth:`_derive_generic_apsides`). They cannot drift
    apart, and mutating one mutates the other. The names differ; the points do
    not.
    """

    planet_name: str
    ascending_node: KerykeionPointModel
    descending_node: KerykeionPointModel
    perihelion: KerykeionPointModel = Field(
        description="DEPRECATED, use periapsis: closest orbital point, named for the Sun"  # noqa: E501
    )
    aphelion: KerykeionPointModel = Field(
        description="DEPRECATED, use apoapsis: farthest orbital point, named for the Sun"  # noqa: E501
    )
    periapsis: KerykeionPointModel = Field(
        description="Closest point of the orbit to the body it goes round"
    )
    apoapsis: KerykeionPointModel = Field(
        description="Farthest point of the orbit from the body it goes round"
    )
    apsis_kind: ApsisKind = Field(
        description="Which body the apsides are measured against — geocentric for the Moon alone"  # noqa: E501
    )

    @model_validator(mode="before")
    @classmethod
    def _derive_generic_apsides(cls, data: Any) -> Any:
        """Fill the generic names from the legacy pair when only that is given.

        The three fields below were added after this model shipped, and every
        construction site that predates them passes only perihelion/aphelion.
        Deriving here keeps those callers valid — the addition is additive in
        the strict sense — and makes it impossible for two names of the same
        point to drift apart, because there is only ever one object.
        """
        return _native.nodes_derive_aliases(_class=cls, value=data)


class PlanetaryNodesCollectionModel(SubscriptableBaseModel):
    """Collection of planetary nodes for a specific moment."""
    iso_datetime: str = Field(default="")
    julian_day: float
    method: str = Field(description="Calculation method: 'mean' or 'osculating'")
    nodes: List[PlanetaryNodeModel]


class PlanetaryNodesFactory:
    """Calculate planetary nodes and apsides for any planet (except the Sun).

    Computes ascending/descending nodes and perihelion/aphelion
    in both mean and osculating modes.

    Example:
        >>> from kerykeion import PlanetaryNodesFactory
        >>> results = PlanetaryNodesFactory.from_subject(subject, method="mean")
    """

    @staticmethod
    def from_subject(
        subject: AstrologicalSubjectModel,
        method: str = "mean",
        planets: Optional[List[str]] = None,
    ) -> PlanetaryNodesCollectionModel:
        """Calculate nodes from an existing astrological subject.

        The node/apsis longitudes (and the sign metadata derived from them)
        are computed in the subject's own zodiac frame: a sidereal subject
        gets sidereal node longitudes, consistent with the rest of its chart.

        Args:
            subject: An astrological subject.
            method: "mean" or "osculating".
            planets: Optional list of planet names. Defaults to all
                supported planets (Moon through Pluto). Requesting "Sun"
                raises a :class:`KerykeionException` — the Sun has no
                geocentric nodes or apsides.
        """
        return _native.nodes_from_subject(
            subject=subject,
            method=method,
            planets=planets,
            mean=NODBIT_MEAN,
            osculating=NODBIT_OSCU,
            node_class=PlanetaryNodeModel,
            collection_class=PlanetaryNodesCollectionModel,
        )

    @staticmethod
    def from_julian_day(
        julian_day: float,
        method: str = "mean",
        planets: Optional[List[str]] = None,
    ) -> PlanetaryNodesCollectionModel:
        """Calculate nodes from a Julian Day number (tropical zodiac)."""
        return _native.nodes_from_julian_day(
            day=julian_day,
            method=method,
            planets=planets,
            mean=NODBIT_MEAN,
            osculating=NODBIT_OSCU,
            node_class=PlanetaryNodeModel,
            collection_class=PlanetaryNodesCollectionModel,
        )
