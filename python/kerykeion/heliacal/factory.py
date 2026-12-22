"""
Heliacal Risings and Settings Factory
======================================

Calculates heliacal events (first/last visibility of planets and stars
relative to the Sun) using ``ephe.heliacal_ut()``
function.

A heliacal rising is the first morning a celestial body becomes visible
above the eastern horizon just before sunrise after a period of
invisibility.  A heliacal setting is the last evening it is visible
above the western horizon just after sunset.

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""
from __future__ import annotations
from kerykeion import _native
import logging
import math
from numbers import Real
from typing import List, Optional, Sequence, Tuple
from kerykeion.ephemeris_backend.backend import ephe, ephemeris_session
from kerykeion.predictive.utils import jd_to_iso_utc, validate_julian_day
from kerykeion.schemas.exceptions import KerykeionException
from kerykeion.schemas.models import SubscriptableBaseModel
from kerykeion.utilities.core import validate_latitude, validate_longitude
HELIACAL_RISING: int = 1
HELIACAL_SETTING: int = 2
EVENING_FIRST: int = 3
MORNING_LAST: int = 4
EVENT_TYPE_LABELS = {HELIACAL_RISING: 'heliacal_rising', HELIACAL_SETTING: 'heliacal_setting', EVENING_FIRST: 'evening_first', MORNING_LAST: 'morning_last'}
DEFAULT_PRESSURE: float = 1013.25
DEFAULT_TEMPERATURE: float = 15.0
DEFAULT_HUMIDITY: float = 40.0
DEFAULT_EXTINCTION: float = 0.2
DEFAULT_ATMO: Tuple[float, float, float, float] = (DEFAULT_PRESSURE, DEFAULT_TEMPERATURE, DEFAULT_HUMIDITY, DEFAULT_EXTINCTION)
DEFAULT_OBSERVER: Tuple[float, float, float, float, float, float] = (36.0, 1.0, 0.0, 0.0, 0.0, 0.0)
PLANETS = ('Mercury', 'Venus', 'Mars', 'Jupiter', 'Saturn')
INNER_PLANETS = {'Mercury', 'Venus'}

class HeliacalEventModel(SubscriptableBaseModel):
    """Model representing a single heliacal event."""
    event_type: str
    "Human-readable event type, e.g. 'heliacal_rising'."
    julian_day: float
    'Julian Day (UT) of the start of visibility.'
    planet_name: str
    'Name of the planet or star.'
    datestamp: str
    'ISO-style date string (YYYY-MM-DD) for quick reference.'

class HeliacalFactory:
    """Find heliacal rising and setting events for planets.

    Usage::

        factory = HeliacalFactory()
        event = factory.next_heliacal_rising(
            julian_day=2461125.5,
            planet_name_or_star="Venus",
            geopos=(12.4964, 41.9028, 50),
        )
        print(event.datestamp)

    Parameters
    ----------
    ephe_path : str or None
        Path to the ephemeris data directory.  Defaults to the path
        configured via ``KERYKEION_EPHE_PATH`` (or empty string). The path
        is applied per calculation via ``ephemeris_session`` rather than
        mutating global state at construction time.
    """

    def __init__(self, ephe_path: Optional[str]=None) -> None:
        """Retain the optional ephemeris directory without searching for an event.

        None uses the configured public data path when a calculation runs.
        Configuration is call-local; construction changes no global engine state.
        """
        self._state = _native.heliacal_state(ephe_path=ephe_path)

    def next_heliacal_rising(self, julian_day: float, planet_name_or_star: str, geopos: Optional[Tuple[float, float, float]]=None, atmo: Optional[Tuple[float, float, float, float]]=None, observer: Optional[Tuple[float, float, float, float, float, float]]=None, *, lat: Optional[float]=None, lng: Optional[float]=None, altitude: Optional[float]=None) -> HeliacalEventModel:
        """Find the next heliacal rising after *julian_day*.

        Parameters
        ----------
        julian_day:
            Starting Julian Day (UT).
        planet_name_or_star:
            Planet name (e.g. ``"Venus"``) or fixed-star name.
        geopos:
            ``(longitude, latitude, altitude_m)`` of the observer — note the
            Supply longitude first, then latitude, then
            altitude in meters. Mutually exclusive with the
            ``lat``/``lng``/``altitude`` keywords.
        atmo:
            ``(pressure, temperature, humidity, extinction)``; uses
            sensible defaults when *None*.
        observer:
            Observer parameters tuple of length 6; uses defaults when
            *None*.
        lat, lng, altitude:
            Keyword-only alternative to ``geopos`` that cannot be passed in
            the wrong order. ``altitude`` (meters) defaults to 0 when only
            ``lat``/``lng`` are given.

        Returns
        -------
        HeliacalEventModel

        Raises
        ------
        KerykeionException
            If no heliacal rising occurs in the search window (the library's
            user-facing "no result" convention; the internal backend/guard
            signals ``_NO_EVENT_ERRORS`` are normalized here so callers see one
            exception type regardless of backend); or if the observer position
            is given both as ``geopos`` and as keywords (or not at all).
        """
        return _native.heliacal_next(
            state=self._state,
            julian_day=julian_day,
            body=planet_name_or_star,
            geopos=geopos,
            atmo=atmo,
            viewer=observer,
            lat=lat,
            lng=lng,
            altitude=altitude,
            default_atmo=DEFAULT_ATMO,
            default_observer=DEFAULT_OBSERVER,
            planets=PLANETS,
            inner_planets=INNER_PLANETS,
            labels=EVENT_TYPE_LABELS,
            rising=HELIACAL_RISING,
            setting=HELIACAL_SETTING,
            evening_first=EVENING_FIRST,
            morning_last=MORNING_LAST,
            model=HeliacalEventModel,
        )

    def search_events(self, julian_day: float, geopos: Optional[Tuple[float, float, float]]=None, count: int=5, planets: Optional[Sequence[str]]=None, event_types: Optional[Sequence[int]]=None, atmo: Optional[Tuple[float, float, float, float]]=None, observer: Optional[Tuple[float, float, float, float, float, float]]=None, *, lat: Optional[float]=None, lng: Optional[float]=None, altitude: Optional[float]=None) -> List[HeliacalEventModel]:
        """Find the next *count* heliacal events across multiple planets.

        Events are returned sorted by Julian Day (chronologically).

        Parameters
        ----------
        julian_day:
            Starting Julian Day (UT).
        geopos:
            ``(longitude, latitude, altitude_m)`` of the observer — note the
            Supply longitude first, then latitude, then
            altitude in meters. Mutually exclusive with the
            ``lat``/``lng``/``altitude`` keywords.
        count:
            Maximum number of events to return.
        planets:
            Planet names to scan.  Defaults to all five visible planets.
        event_types:
            Event type constants to look for.  Defaults to
            ``[HELIACAL_RISING, HELIACAL_SETTING]``.
        atmo:
            Atmospheric parameters; uses defaults when *None*.
        observer:
            Observer parameters; uses defaults when *None*.
        lat, lng, altitude:
            Keyword-only alternative to ``geopos`` that cannot be passed in
            the wrong order. ``altitude`` (meters) defaults to 0 when only
            ``lat``/``lng`` are given.

        Returns
        -------
        list[HeliacalEventModel]

        Raises
        ------
        KerykeionException
            If the observer position is given both as ``geopos`` and as
            keywords (or not at all).
        """
        return _native.heliacal_search(
            state=self._state,
            julian_day=julian_day,
            geopos=geopos,
            count=count,
            selected_planets=planets,
            event_types=event_types,
            atmo=atmo,
            viewer=observer,
            lat=lat,
            lng=lng,
            altitude=altitude,
            default_atmo=DEFAULT_ATMO,
            default_observer=DEFAULT_OBSERVER,
            planets=PLANETS,
            inner_planets=INNER_PLANETS,
            labels=EVENT_TYPE_LABELS,
            rising=HELIACAL_RISING,
            setting=HELIACAL_SETTING,
            evening_first=EVENING_FIRST,
            morning_last=MORNING_LAST,
            model=HeliacalEventModel,
        )
