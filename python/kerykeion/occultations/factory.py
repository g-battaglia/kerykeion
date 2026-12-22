"""
Occultation Factory Module

This module provides the OccultationFactory class for searching lunar
occultations -- events where the Moon passes in front of a planet or star
as seen from Earth.

It wraps the native functions ``ephe.lun_occult_when_glob`` (global
search) and ``ephe.lun_occult_when_loc`` (location-specific search) and
returns structured Pydantic models.

Classes:
    OccultationFactory: Find upcoming (or past) lunar occultation events.
    OccultationModel: Pydantic model describing a single occultation event.

Example:
    >>> from kerykeion.ephemeris_backend.backend import ephe
    >>> from kerykeion.occultations import OccultationFactory
    >>>
    >>> jd = ephe.julday(2024, 1, 1, 0.0)
    >>> factory = OccultationFactory()
    >>> results = factory.search_global(jd, ephe.VENUS, count=3)
    >>> for occ in results:
    ...     print(occ.planet_name, occ.type, occ.datestamp)

Author: Giacomo Battaglia
Copyright: (C) 2025 Kerykeion Project
License: AGPL-3.0
"""
from kerykeion import _native
import logging
from kerykeion.ephemeris_backend.backend import ephe, ephemeris_session
from kerykeion.predictive.utils import validate_julian_day
from kerykeion.settings.config_constants import STANDARD_PLANETS
from pydantic import Field
from typing import List, Union, cast
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.schemas.literals import AstrologicalPoint
from kerykeion.schemas.models import SubscriptableBaseModel
from kerykeion.utilities.core import validate_latitude, validate_longitude

class OccultationModel(SubscriptableBaseModel):
    """Describes a single lunar occultation event.

    Attributes:
        planet_name: Name of the occulted body (e.g. ``"Venus"``).
        type: Human-readable occultation type (``"Total"``, ``"Partial"``, etc.).
        maximum_jd: Julian Day of the moment of maximum occultation.
        datestamp: ISO-8601 UTC string of the maximum moment.
    """
    planet_name: str = Field(..., description='Name of the occulted body')
    type: str = Field(..., description='Occultation type (Total, Partial, ...)')
    maximum_jd: float = Field(..., description='Julian Day of maximum occultation')
    datestamp: str = Field(..., description='ISO-8601 UTC datestamp of maximum')

class OccultationFactory:
    """Search for lunar occultation events using LibEphemeris.

    The factory is stateless -- each search method takes the required inputs
    and returns a list of :class:`OccultationModel` instances.

    Example::

        factory = OccultationFactory()
        events = factory.search_global(jd_start, ephe.SATURN, count=5)
    """

    def search_global(self, julian_day: float, planet_id: Union[int, str], count: int=5) -> List[OccultationModel]:
        """Find the next *count* global lunar occultations of *planet_id*.

        A global search answers the question "when does an occultation of
        this body happen *anywhere* on Earth?"

        Args:
            julian_day: Starting Julian Day (UT) for the search.
            planet_id: planet identifier (e.g. ``ephe.VENUS``)
                or planet name (e.g. ``"Venus"``).
            count: Number of events to return. Defaults to ``5``.

        Returns:
            A list of :class:`OccultationModel` instances ordered by date.

        Raises:
            KerykeionException: If the planet name is unknown, or if the
                ephemeris backend fails mid-search (most often a date outside
                the available ephemeris range); the search never returns
                silently truncated results.
            ValueError: If ``count`` is negative or exceeds the supported maximum.
        """
        return _native.occultations_search(
            julian_day=julian_day,
            body=planet_id,
            count=count,
            site=None,
            planets=STANDARD_PLANETS,
            model=OccultationModel,
        )

    def search_local(self, julian_day: float, planet_id: Union[int, str], lat: float, lng: float, count: int=5) -> List[OccultationModel]:
        """Find the next *count* lunar occultations visible from a location.

        A local search answers the question "when is an occultation of this
        body visible from *this* place on Earth?"

        Args:
            julian_day: Starting Julian Day (UT) for the search.
            planet_id: planet identifier (e.g. ``ephe.MARS``)
                or planet name (e.g. ``"Mars"``).
            lat: Geographic latitude (northern positive).
            lng: Geographic longitude (eastern positive).
            count: Number of events to return. Defaults to ``5``.

        Returns:
            A list of :class:`OccultationModel` instances ordered by date.

        Raises:
            KerykeionException: If the planet name is unknown or not a physically
                occultable body, if ``lat`` is outside the geometrically-possible
                ±90° range, if ``lng`` is outside ±180°, or if the ephemeris backend fails mid-search (most
                often a date outside the available ephemeris range); the search
                never returns silently truncated results.
            ValueError: If ``count`` is negative or exceeds the supported maximum.
        """
        return _native.occultations_search(
            julian_day=julian_day,
            body=planet_id,
            count=count,
            site=(lat, lng),
            planets=STANDARD_PLANETS,
            model=OccultationModel,
        )
