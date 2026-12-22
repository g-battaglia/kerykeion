# -*- coding: utf-8 -*-
"""
Find catalog stars conjunct calculated natal points, over the shared native API.

The canonical catalog projects published native metadata; importing this module
does not load a Python astronomy engine. Validate orb and UT Julian Day first,
collect active points/houses, then scan unique catalog names in the subject's
zodiac session. Each star has its own real source-trace scope. Read the raw
ecliptic place with the session mask; only a surviving conjunction triggers the
equatorial read, with SIDEREAL removed. Sort points by catalog magnitude.

Angles/orb are degrees, speed is degrees/day, the instant is UT days, and visual
magnitude is dimensionless (lower is brighter). Orb must be finite/nonnegative.
Invalid orb/JD raises KerykeionException; individual native failures are debug
logged and skipped. The selected data must cover the requested instant.
A catalog label does not prove
numerical support or independent scientific acceptance.

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

from kerykeion import _native
from kerykeion.ephemeris_backend.backend import BACKEND_NAME, EPHE_DATA_PATH
from kerykeion.fixed_stars.catalog import CONSTELLATION_NAMES, FixedStarCatalog, FixedStarMetadataModel
from kerykeion.schemas.models import AstrologicalSubjectModel, KerykeionPointModel


class FixedStarDiscoveryFactory:
    """Factory for discovering fixed-star conjunctions in a chart.

    Catalog source is ``libephemeris`` (single source of truth, v6).
    """

    @staticmethod
    def find_prominent_stars(
        subject: AstrologicalSubjectModel,
        orb: float = 1.0,
    ) -> list[KerykeionPointModel]:
        """Find fixed stars conjunct natal planets within ``orb`` degrees.

        Star longitudes are computed in the subject's own zodiac frame (the
        ephemeris session is opened with the subject's zodiac configuration),
        so the conjunction comparison against the natal ``abs_pos`` values is
        frame-consistent for sidereal charts too. Equatorial data (declination)
        is fetched without the sidereal flag: it is physical and independent of
        the zodiac convention.

        Each returned point also carries the backend source that produced it
        and the matching precision class, so a discovered star is as auditable
        as the planets it is reported against.

        Returns a list of KerykeionPointModel sorted by magnitude (brightest first).
        Only stars that are within ``orb`` degrees of any natal planet are included.
        ``orb`` must be finite and non-negative.
        """
        return _native.fixed_star_discovery(
            subject=subject,
            orb=orb,
            metadata_class=FixedStarMetadataModel,
            constellations=CONSTELLATION_NAMES,
            backend_name=BACKEND_NAME,
            data_path=EPHE_DATA_PATH,
        )
