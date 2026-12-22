"""Find upcoming solar and lunar eclipses, optionally for a specific location.

Native functions used:
    - ephe.sol_eclipse_when_loc(tjdut, geopos, flags, backwards)
    - ephe.sol_eclipse_when_glob(tjdut, flags, ecl_type, backwards)
    - ephe.lun_eclipse_when(tjdut, flags, ecl_type, backwards)
    - ephe.lun_eclipse_when_loc(tjdut, geopos, flags, backwards)

Eclipse type flags accept names with and without the SE_ prefix.
    ECL_TOTAL, ECL_ANNULAR, ECL_PARTIAL, ECL_PENUMBRAL
"""

from __future__ import annotations

from typing import List, Optional

from kerykeion.ephemeris_backend.backend import ephe, ephemeris_session

from kerykeion.schemas.exceptions import KerykeionException

from kerykeion.schemas.literals import AstrologicalPoint, SiderealMode, ZodiacType

from kerykeion.schemas.models import SubscriptableBaseModel

from kerykeion.utilities.core import get_kerykeion_point_from_degree, validate_latitude, validate_longitude

from pydantic import Field

from kerykeion import _native

ECL_TOTAL = 4
ECL_ANNULAR = 8
ECL_PARTIAL = 16
ECL_PENUMBRAL = 64
ECL_ANNULAR_TOTAL = 32

class SolarEclipseModel(SubscriptableBaseModel):
    """Solar eclipse data."""
    type: str = Field(description="Eclipse type: total, annular, partial, annular-total")
    maximum_jd: float = Field(description="Julian Day of maximum eclipse")
    datestamp: str = Field(description="ISO 8601 formatted datetime of maximum")
    magnitude: Optional[float] = Field(default=None, description="Fraction of solar diameter covered; None for global searches, populated for local searches")
    obscuration: Optional[float] = Field(default=None, description="Fraction of solar disk area covered; None for global searches, populated for local searches")
    sun_altitude: Optional[float] = Field(default=None, description="Sun altitude at maximum (degrees)")
    # Zodiac position of the eclipse (Sun/Moon conjunction longitude at maximum).
    ecliptic_longitude: Optional[float] = Field(default=None, description="Ecliptic longitude at maximum (0-360)")
    sign: Optional[str] = Field(default=None, description="Zodiac sign of the eclipse")
    sign_num: Optional[int] = Field(default=None, description="Zodiac sign number (0=Aries)")
    degree: Optional[float] = Field(default=None, description="Degree within the sign (0-30)")
    # Catalogued series + geometry (optional LibEphemeris metadata).
    saros: Optional[int] = Field(default=None, description="Saros series number (None when the eclipse is absent from the catalog tables)")
    inex: Optional[int] = Field(default=None, description="Inex series number. Currently always None: libephemeris <= 2.0.2 get_inex_number lacks a residual threshold and returns nearest-series values for arbitrary eclipses; the field is reserved until a trustworthy source is available")
    gamma: Optional[float] = Field(default=None, description="Gamma: shadow-axis distance from Earth's centre (Earth radii)")
    duration_minutes: Optional[float] = Field(default=None, description="Duration of the central (total/annular) phase in minutes, at the point of greatest eclipse — i.e. the local totality/annularity duration there, not the global span of the shadow path across the Earth; None if partial")

class LunarEclipseModel(SubscriptableBaseModel):
    """Lunar eclipse data."""
    type: str = Field(description="Eclipse type: total, partial, penumbral")
    maximum_jd: float = Field(description="Julian Day of maximum eclipse")
    datestamp: str = Field(description="ISO 8601 formatted datetime of maximum")
    magnitude_umbral: Optional[float] = Field(default=None, description="Umbral magnitude at maximum_jd, populated in both global and local searches (lunar magnitudes are observer-independent; non-positive when the Moon misses the umbra, i.e. penumbral eclipses)")
    magnitude_penumbral: Optional[float] = Field(default=None, description="Penumbral magnitude at maximum_jd, populated in both global and local searches (lunar magnitudes are observer-independent)")
    # Zodiac position of the eclipse (Moon longitude / Full Moon point at maximum).
    ecliptic_longitude: Optional[float] = Field(default=None, description="Ecliptic longitude at maximum (0-360)")
    sign: Optional[str] = Field(default=None, description="Zodiac sign of the eclipse")
    sign_num: Optional[int] = Field(default=None, description="Zodiac sign number (0=Aries)")
    degree: Optional[float] = Field(default=None, description="Degree within the sign (0-30)")
    # Catalogued series (optional LibEphemeris metadata).
    saros: Optional[int] = Field(default=None, description="Saros series number (None when the eclipse is absent from the catalog tables)")
    inex: Optional[int] = Field(default=None, description="Inex series number. Currently always None: libephemeris <= 2.0.2 get_inex_number lacks a residual threshold and returns nearest-series values for arbitrary eclipses; the field is reserved until a trustworthy source is available")

class EclipseSearchResultModel(SubscriptableBaseModel):
    """Result of an eclipse search."""
    solar_eclipses: List[SolarEclipseModel] = Field(description="Solar eclipses found")
    lunar_eclipses: List[LunarEclipseModel] = Field(description="Lunar eclipses found")
    latitude: Optional[float] = Field(default=None, description="Search latitude (None for global)")
    longitude: Optional[float] = Field(default=None, description="Search longitude (None for global)")

class EclipseFactory:
    """Find upcoming solar and lunar eclipses visible globally or from a specific location.

    Provides two search modes:
    - ``search_from_location()``: finds eclipses visible from given coordinates.
    - ``search_global()``: finds eclipses regardless of observer position.

    Example:
        >>> from kerykeion import EclipseFactory
        >>> results = EclipseFactory.search_from_location(lat=41.90, lng=12.49)
    """

    @staticmethod
    def search_from_location(
        lat: float,
        lng: float,
        start_year: Optional[int] = None,
        count: int = 5,
        zodiac_type: ZodiacType = "Tropical",
        sidereal_mode: Optional[SiderealMode] = None,
    ) -> EclipseSearchResultModel:
        """Search for eclipses visible from a specific location.

        Args:
            lat: Geographic latitude (north positive).
            lng: Geographic longitude (east positive).
            start_year: Year to start searching from. Defaults to the current
                UTC year when ``None`` (a wired-in default year would silently
                age).
            count: Number of each type to find.
            zodiac_type: ``"Tropical"`` (default) or ``"Sidereal"``. Eclipse
                maximum TIMES are pure shadow geometry and are
                zodiac-independent; only the reported sign/degree shift.
            sidereal_mode: Ayanamsha when ``zodiac_type='Sidereal'``.

        Returns:
            EclipseSearchResultModel with solar and lunar eclipses.

        Raises:
            KerykeionException: If ``lat`` is outside the geometrically-possible
                ±90° range, if ``lng`` is outside ±180°, for an invalid zodiac configuration, or if the
                ephemeris backend fails mid-search (most often a date outside
                the available ephemeris range); the search never returns
                silently truncated results.
            ValueError: If ``count`` is negative or exceeds the supported maximum.
        """

        return _native.eclipses_search(
            year=start_year,
            count=count,
            zodiac=zodiac_type,
            mode=sidereal_mode,
            location=(lat, lng),
            masks=(ECL_TOTAL, ECL_ANNULAR_TOTAL, ECL_ANNULAR, ECL_PARTIAL, ECL_PENUMBRAL),
            solar_class=SolarEclipseModel,
            lunar_class=LunarEclipseModel,
            result_class=EclipseSearchResultModel,
        )

    @staticmethod
    def search_global(
        start_year: Optional[int] = None,
        count: int = 10,
        zodiac_type: ZodiacType = "Tropical",
        sidereal_mode: Optional[SiderealMode] = None,
    ) -> EclipseSearchResultModel:
        """Search for global eclipses (any location).

        Args:
            start_year: Year to start searching from. Defaults to the current
                UTC year when ``None`` (a wired-in default year would silently
                age).
            count: Number of each type to find.
            zodiac_type: ``"Tropical"`` (default) or ``"Sidereal"``. Eclipse
                maximum TIMES are zodiac-independent; only the reported
                sign/degree shift.
            sidereal_mode: Ayanamsha when ``zodiac_type='Sidereal'``.

        Returns:
            EclipseSearchResultModel with solar and lunar eclipses. Global
            solar results carry ``magnitude``/``obscuration`` as ``None`` (they
            are observer-dependent quantities; use a local search to obtain
            them). Lunar magnitudes are observer-independent and are populated
            in global results too.

        Raises:
            KerykeionException: For an invalid zodiac configuration, or if the
                ephemeris backend fails mid-search (most often a date outside
                the available ephemeris range); the search never returns
                silently truncated results.
            ValueError: If ``count`` is negative or exceeds the supported maximum.
        """

        return _native.eclipses_search(
            year=start_year,
            count=count,
            zodiac=zodiac_type,
            mode=sidereal_mode,
            location=None,
            masks=(ECL_TOTAL, ECL_ANNULAR_TOTAL, ECL_ANNULAR, ECL_PARTIAL, ECL_PENUMBRAL),
            solar_class=SolarEclipseModel,
            lunar_class=LunarEclipseModel,
            result_class=EclipseSearchResultModel,
        )
