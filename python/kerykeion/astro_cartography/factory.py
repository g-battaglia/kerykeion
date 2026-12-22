"""
Astro-Cartography (ACG) Factory (v6.0)

Computes where each planet's angular lines (ASC, DSC, MC, IC) fall
across the globe for a given birth moment. The output is a set of
geographic line coordinates that can be plotted on a map.

Algorithm:
    For a fixed Julian Day, fetch each body's TRUE equatorial
    coordinates (right ascension alpha, declination delta) and the
    Greenwich sidereal time (GST). The body culminates where local
    sidereal time equals alpha, so the MC line is the meridian at
    geographic longitude wrap(alpha - GST) and the IC line is its
    antimeridian. For ASC/DSC, scan geographic latitudes phi and solve
    the horizon equation cos H = -tan(phi) * tan(delta) for the hour
    angle H; rising (H = -H0) and setting (H = +H0) then give the
    geographic longitudes wrap(alpha -/+ H0 - GST) directly.

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from kerykeion import _native

from kerykeion.ephemeris_backend.backend import ephe, ephemeris_session

from kerykeion.settings.config_constants import POINT_NUMBER_MAP

from typing import List, Optional, Dict, Literal

from pydantic import Field

from kerykeion.schemas.models import SubscriptableBaseModel

from kerykeion.schemas.models import AstrologicalSubjectModel

from kerykeion.schemas import KerykeionException

from kerykeion.utilities.core import wrap_180

class ACGLinePointModel(SubscriptableBaseModel):
    """A single point on a planetary line."""
    longitude: float = Field(description="Geographic longitude (-180 to +180)")
    latitude: float = Field(description="Geographic latitude (-90 to +90)")

class ACGLineModel(SubscriptableBaseModel):
    """A planetary line on the astro-cartography map."""
    planet: str = Field(description="Planet name")
    line_type: Literal["ASC", "DSC", "MC", "IC"] = Field(description="Angular line type")
    points: List[ACGLinePointModel] = Field(description="Geographic coordinates of the line")

class AstroCartographyFactory:
    """
    Factory for computing astro-cartography (ACG) lines.

    Produces geographic coordinates where each planet's angular lines
    (Ascendant, Descendant, MC, IC) fall across the globe.

    Example:
        >>> subject = AstrologicalSubjectFactory.from_birth_data(...)
        >>> lines = AstroCartographyFactory.compute(subject, step=2)
        >>> for line in lines:
        ...     print(f"{line.planet} {line.line_type}: {len(line.points)} points")
    """

    PLANETS = ["Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn",
               "Uranus", "Neptune", "Pluto"]

    MAX_PROJECTED_POINTS = 1_000_000

    @staticmethod
    def compute(
        subject: AstrologicalSubjectModel,
        *,
        step: float = 1.0,
        tolerance: Optional[float] = None,
        lat_range: tuple[float, float] = (-66, 66),
        planets: Optional[List[str]] = None,
    ) -> List[ACGLineModel]:
        """
        Compute ACG lines for a natal chart.

        Lines are computed in mundo, from each body's TRUE equatorial
        coordinates (right ascension and declination): they mark where the
        body physically sits on the local meridian or geometric horizon,
        which does not depend on the zodiac convention. A tropical and a
        sidereal chart of the same instant therefore produce identical
        geographic lines, and bodies with nonzero ecliptic latitude (Moon,
        Pluto, ...) land where reference ACG maps (Jim Lewis / astro.com)
        draw them rather than where their zodiacal degree would project.

        MC/IC lines are the meridians where the body culminates
        (geographic longitude = RA - GST) and anti-culminates. ASC/DSC
        lines solve, per scanned latitude, the horizon equation
        ``cos H = -tan(lat) * tan(declination)``; latitudes where the body
        is circumpolar (or never rises) have no line point. Atmospheric
        refraction is ignored: the lines use the geometric horizon, which
        is also the Jim Lewis convention (refracted rise/set lines would
        sit slightly differently).

        Args:
            subject: The natal chart subject.
            step: Latitude scanning step in degrees for the line points
                (default 1.0). Must be finite and positive.
            tolerance: Unused since v6 (the horizon equation is solved
                exactly, so there is no proximity matching). Accepted for
                backward compatibility.
            lat_range: Two finite latitude bounds within -90..+90, ordered
                minimum first (default -66 to +66, avoids polar).
            planets: List of supported planet names. Defaults to Sun through
                Pluto. Unknown/malformed entries raise ``KerykeionException``.

        Returns:
            List of ACGLineModel objects, one per planet per line type.

        Raises:
            KerykeionException: For invalid inputs, or when the requested grid
                would project more than ``MAX_PROJECTED_POINTS`` (1,000,000)
                line points — increase ``step``, narrow ``lat_range``, or
                request fewer planets.
        """

        return _native.astro_cartography(
            subject=subject,
            step=step,
            tolerance=tolerance,
            lat_range=lat_range,
            selected_planets=planets,
            default_planets=AstroCartographyFactory.PLANETS,
            max_projected_points=AstroCartographyFactory.MAX_PROJECTED_POINTS,
            point_class=ACGLinePointModel,
            line_class=ACGLineModel,
        )
