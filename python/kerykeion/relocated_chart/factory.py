# -*- coding: utf-8 -*-
"""Relocated chart factory.

A relocated chart keeps ALL planetary positions identical to the natal chart
but recalculates houses and angles (ASC, MC, DSC, IC) for a different
geographic location. This is equivalent to asking: "If I had been born at
the same Universal Time but in a different city, which houses would my
planets fall in?"

The shared native house-ring policy retains the source wrapper's fields used
by relocation, polar warnings and configured-session semantics. Astronomy
runs only through the shared native ``ephe`` boundary; the subject is converted
once into typed data and reconstructed as a canonical mutable Pydantic model,
never recast through a second subject executor.

Location-dependent derived points are recomputed as well: the Vertex /
Anti-Vertex (from the same house call), the Ascendant-based Arabic
parts (with the day/night formula re-selected from the Sun's altitude at the
new location), and the local ISO datetime when a new timezone is provided.
Sidereal subjects are recast with the backend's sidereal house mode directly,
so Whole Sign and fixed-reference-frame systems preserve their own construction
rather than being approximated by rotating tropical cusps.

Per-point local-space / Gauquelin enrichments (``azimuth``,
``altitude_above_horizon``, ``gauquelin_sector``) and the subject-level
``gauquelin_sector_cusps`` are also location-dependent but are NOT recomputed
for the new location: they are reset to ``None`` on the relocated subject.
"""

from __future__ import annotations

import math  # noqa: F401 (current namespace consumed by native policy)
from datetime import datetime, timezone  # noqa: F401 (current namespace consumed by native policy)
from typing import Optional

from kerykeion import _native
from kerykeion.ephemeris_backend.backend import ephe, ephemeris_session, houses_ring_with_polar_fallback  # noqa: F401 (current namespace consumed by native policy)
from kerykeion.schemas.exceptions import KerykeionException  # noqa: F401 (current namespace consumed by native policy)
from kerykeion.schemas.literals import AstrologicalPoint, Houses  # noqa: F401 (current namespace consumed by native policy)
from kerykeion.schemas.models import AstrologicalSubjectModel
from kerykeion.settings.config_constants import AXIAL_POINTS  # noqa: F401 (current namespace consumed by native policy)
from kerykeion.utilities.core import (
    angle_house_identities,
    coincident_cusp_groups,
    get_kerykeion_point_from_degree,
    get_planet_house,
    normalize_longitude,
    safe_timezone,
    validate_latitude,
)




class RelocatedChartFactory:
    """Create a relocated chart from an existing natal chart."""


    @staticmethod
    def relocate(
        subject: AstrologicalSubjectModel,
        new_lat: float,
        new_lng: float,
        new_city: str = "Relocated",
        new_nation: str = "",
        new_tz_str: Optional[str] = None,
    ) -> AstrologicalSubjectModel:
        """Relocate a natal chart to a new geographic location.

        Planetary positions remain unchanged. Houses, angles, Vertex /
        Anti-Vertex and the Ascendant-derived Arabic parts are recalculated
        for the new latitude/longitude.

        Args:
            subject: Natal chart. Its Universal Time and planetary positions
                are carried into the result.
            new_lat: Latitude in degrees from -90 to 90, north positive.
            new_lng: Longitude in degrees, east positive. The result wraps it
                to the interval [-180, 180).
            new_city: City label. Defaults to "Relocated".
            new_nation: Country code. An empty value retains the natal code.
            new_tz_str: IANA timezone name. None or an empty name retains
                the natal timezone. BCE local time uses the new longitude
                to compute local mean time.

        Returns:
            Independent AstrologicalSubjectModel with relocated houses,
            angles and sect. Fixed stars and active midpoints use the
            relocated houses. Local-space and Gauquelin fields are cleared.
            When the natal chart contains essential dignity data, the
            dignity fields are recalculated for the relocated sect.

        Raises:
            KerykeionException: If latitude or a modern timezone is invalid,
                or if the chart uses the Topocentric perspective. Topocentric
                positions depend on the natal observer's parallax.
            EpheSessionClosedError: If the selected ephemeris handle is closed.
        """
        return _native.subject_relocate_typed(
            subject=subject,
            new_lat=new_lat,
            new_lng=new_lng,
            new_city=new_city,
            new_nation=new_nation,
            new_tz_str=new_tz_str,
        )
