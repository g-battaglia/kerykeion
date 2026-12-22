# -*- coding: utf-8 -*-
"""
Fixed Star Catalog

Single source of truth for the fixed-star catalog used across kerykeion.
Uses the canonical native LibEphemeris metadata inventory and exposes a
metadata model that downstream consumers (Astrologer API, frontend)
can rely on. The static inventory is independent of the selected positional
backend.

This is part of Kerykeion (C) 2025 Giacomo Battaglia
"""

from __future__ import annotations

from typing import Optional

from pydantic import ConfigDict, Field

from kerykeion import _native
from kerykeion.schemas.models import SubscriptableBaseModel


class FixedStarMetadataModel(SubscriptableBaseModel):
    """Metadata for a single fixed star entry from the catalog."""

    # Frozen public metadata is safe to share from the immutable native cache.
    model_config = ConfigDict(frozen=True)

    name: str = Field(description="IAU canonical name (e.g. 'Vindemiatrix', 'Deneb Algedi').")
    slug: str = Field(description="URL/identifier-safe slug (spaces → underscores).")
    hip_number: Optional[int] = Field(default=None, description="Hipparcos catalog number.")
    nomenclature: Optional[str] = Field(
        default=None,
        description="Bayer/Flamsteed nomenclature (e.g. 'alLeo', 'epVir').",
    )
    magnitude: Optional[float] = Field(default=None, description="Visual magnitude.")
    constellation: Optional[str] = Field(
        default=None,
        description="Full IAU constellation name (e.g. 'Eridanus'), derived from the nomenclature suffix.",
    )


# IAU three-letter constellation abbreviations → full names. The Bayer/
# Flamsteed nomenclature in the catalog always ends with this abbreviation
# ('alLeo' → Leo, 'epVir' → Virgo), so the constellation is factual catalog
# data derived once here — not something for clients to hardcode per star.
CONSTELLATION_NAMES: dict[str, str] = {
    "And": "Andromeda", "Ant": "Antlia", "Aps": "Apus", "Aqr": "Aquarius",
    "Aql": "Aquila", "Ara": "Ara", "Ari": "Aries", "Aur": "Auriga",
    "Boo": "Boötes", "Cae": "Caelum", "Cam": "Camelopardalis", "Cnc": "Cancer",
    "CVn": "Canes Venatici", "CMa": "Canis Major", "CMi": "Canis Minor",
    "Cap": "Capricornus", "Car": "Carina", "Cas": "Cassiopeia",
    "Cen": "Centaurus", "Cep": "Cepheus", "Cet": "Cetus", "Cha": "Chamaeleon",
    "Cir": "Circinus", "Col": "Columba", "Com": "Coma Berenices",
    "CrA": "Corona Australis", "CrB": "Corona Borealis", "Crv": "Corvus",
    "Crt": "Crater", "Cru": "Crux", "Cyg": "Cygnus", "Del": "Delphinus",
    "Dor": "Dorado", "Dra": "Draco", "Equ": "Equuleus", "Eri": "Eridanus",
    "For": "Fornax", "Gem": "Gemini", "Gru": "Grus", "Her": "Hercules",
    "Hor": "Horologium", "Hya": "Hydra", "Hyi": "Hydrus", "Ind": "Indus",
    "Lac": "Lacerta", "Leo": "Leo", "LMi": "Leo Minor", "Lep": "Lepus",
    "Lib": "Libra", "Lup": "Lupus", "Lyn": "Lynx", "Lyr": "Lyra",
    "Men": "Mensa", "Mic": "Microscopium", "Mon": "Monoceros", "Mus": "Musca",
    "Nor": "Norma", "Oct": "Octans", "Oph": "Ophiuchus", "Ori": "Orion",
    "Pav": "Pavo", "Peg": "Pegasus", "Per": "Perseus", "Phe": "Phoenix",
    "Pic": "Pictor", "Psc": "Pisces", "PsA": "Piscis Austrinus",
    "Pup": "Puppis", "Pyx": "Pyxis", "Ret": "Reticulum", "Sge": "Sagitta",
    "Sgr": "Sagittarius", "Sco": "Scorpius", "Scl": "Sculptor",
    "Sct": "Scutum", "Ser": "Serpens", "Sex": "Sextans", "Tau": "Taurus",
    "Tel": "Telescopium", "Tri": "Triangulum", "TrA": "Triangulum Australe",
    "Tuc": "Tucana", "UMa": "Ursa Major", "UMi": "Ursa Minor", "Vel": "Vela",
    "Vir": "Virgo", "Vol": "Volans", "Vul": "Vulpecula",
}


def star_slug(name: str) -> str:
    """Public canonical slug for a fixed-star name (strip, spaces/hyphens → underscores).

    Case is preserved (catalog slugs are cased); lowercase the result for
    case-insensitive table lookups.
    """
    return _native.catalog_star_slug(name=name)


class FixedStarCatalog:
    """Read-only accessor over the libephemeris fixed-star catalog."""

    @staticmethod
    def list_all() -> list[FixedStarMetadataModel]:
        """Return the full catalog as a list (a fresh shallow copy each call)."""
        return _native.catalog_list_all(
            model=FixedStarMetadataModel,
            constellations=CONSTELLATION_NAMES,
        )

    @staticmethod
    def count() -> int:
        """Return the number of stars in the catalog."""
        return _native.catalog_count(
            model=FixedStarMetadataModel,
            constellations=CONSTELLATION_NAMES,
        )

    @staticmethod
    def find(name: str) -> Optional[FixedStarMetadataModel]:
        """Look up by IAU name or slug, case-insensitive, ``-``/``_``/space-insensitive."""
        return _native.catalog_find(
            name=name,
            model=FixedStarMetadataModel,
            constellations=CONSTELLATION_NAMES,
        )


    @staticmethod
    def is_known_name(name: str) -> bool:
        """True iff ``find(name)`` would resolve — O(1), used for hot-path detection."""
        return _native.catalog_is_known_name(
            name=name,
            model=FixedStarMetadataModel,
            constellations=CONSTELLATION_NAMES,
        )

    @staticmethod
    def known_slugs() -> frozenset[str]:
        """Return all slug identifiers available in the catalog."""
        return _native.catalog_known_slugs(
            model=FixedStarMetadataModel,
            constellations=CONSTELLATION_NAMES,
        )


# Source-owned declaration identity only; never an application executor.
