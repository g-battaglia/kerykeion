"""Public GeoNames lookup and native-cache API."""

from .fetcher import (
    DEFAULT_GEONAMES_CACHE_NAME,
    GEONAMES_CACHE_ENV_VAR,
    TRANSIENT_GEONAMES_ERROR_CODES,
    FetchGeonames,
)

__all__ = [
    "FetchGeonames",
    "DEFAULT_GEONAMES_CACHE_NAME",
    "GEONAMES_CACHE_ENV_VAR",
    "TRANSIENT_GEONAMES_ERROR_CODES",
]
