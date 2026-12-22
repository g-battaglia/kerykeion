# -*- coding: utf-8 -*-
"""
Ephemeris Backend Abstraction
=============================

This module exposes the native ephemeris owner used by Kerykeion Core.
LibEphemeris Rust is the default engine. It runs inside the PyO3 extension;
no Python astronomy package or Python calculation pipeline is required.

Backend selection
-----------------
``KERYKEION_BACKEND=libephemeris`` selects the default native engine.
An unavailable engine or missing data produces an explicit error. Selection
never retries through another backend.

LibEphemeris calculation mode
----------------------------
With no ``KERYKEION_LEB_MODE`` override, supported planetary positions try LEB,
local JPL and then offline DE441-H1. Other operations retain sealed LEB.
Explicit ``auto`` selects full SDK routing, which can require a local SPK for
planetocentric positions and topocentric stars. Set ``leb`` before import to
require LEB for planets. Explicit ``skyfield`` and ``horizons`` modes use
the SDK's native provider policies. The historical ``skyfield`` mode name
selects the Rust JPL pipeline; it does not import Python Skyfield.

Usage
-----
Access the shared provider through this module::

    from kerykeion.ephemeris_backend.backend import ephe

    ephe.calc_ut(jd, planet_id, flags)
    ephe.houses_ex2(jd, lat, lon, hsys, flags)

The ``ephe`` object exposes the same API regardless of which backend is active.

Detecting the active backend
----------------------------
::

    from kerykeion.ephemeris_backend.backend import BACKEND_NAME
    print(BACKEND_NAME)  # "libephemeris"

Author: Giacomo Battaglia
Copyright: (C) 2025-2026 Kerykeion Project
License: AGPL-3.0
"""

from __future__ import annotations

import importlib  # noqa: F401 - retained public import from the pinned module
import logging
import math  # noqa: F401 - retained public import from the pinned module
import operator  # noqa: F401 - retained public import from the pinned module
import os
import struct  # noqa: F401 - retained public import from the pinned module
import types  # noqa: F401 - retained public import from the pinned module
import warnings  # noqa: F401 - retained public import from the pinned module
from contextlib import contextmanager
from dataclasses import dataclass, field
from functools import lru_cache, wraps
from pathlib import Path  # noqa: F401 - retained public import from the pinned module

# Capture both types through the original single import-hook invocation.
from threading import RLock

from typing import TYPE_CHECKING, Any, Iterator, Optional, Sequence, Tuple

from kerykeion import _native


logger = _native.ephe_logger()


#: Actual native backend selected by this facade.
BACKEND_NAME: str = _native.ephe_import_backend()

#: Serializes access to the shared handle, mirroring the source contract.
EPHEMERIS_LOCK = _native.ephe_lock()


#: Default target of the external data setup script, re-exported here for
#: backward compatibility exactly like the pinned backend module (which
#: re-exports it from ``settings.config_constants``). The setup script
#: itself is a network downloader, not a runtime ingress, and is not ported.
from kerykeion.settings.config_constants import DEFAULT_SWEPH_DOWNLOAD_DIR  # noqa: E402


#: Import-selected ephemeris data path. Explicit paths keep their spelling
#: after surrounding whitespace is stripped. Blank input retains an empty path.
#: File acquisition occurs on the first operation that needs ephemeris data.
EPHE_DATA_PATH = _native.ephe_import_path(
    backend=BACKEND_NAME,
    default=DEFAULT_SWEPH_DOWNLOAD_DIR,
)

# Preserve source annotation order without acquiring the later native owner.
POLAR_HOUSES_ERROR_TYPES: Tuple[type[BaseException], ...]

#: Source-exact calculation-mode vocabulary, public and unconditional like
#: the pin (until 6.0.0a85 the tuple lived in hand-synced copies, so agent
#: diagnostics import it from here). LEB/Auto keep their bound-image owner;
#: explicit Skyfield/Horizons select their existing native setup lazily.
#: Individual unavailable operations still refuse without engine substitution.
VALID_LEB_MODES = ("leb", "auto", "skyfield", "horizons")


#: Import snapshot of a requested canonical LEB calculation mode.
#: The LibEphemeris backend reads ``KERYKEION_LEB_MODE``.
#: Later additive LEB selectors/getters share the existing native ``"leb"``
#: default only when this pin is None, without replacing the import snapshot.
#: This record validates the requested native leg. Import does not apply mode
#: setters to a Python provider, open an image or acquire an owning session.
#: An explicit LEB import stores its native file or setup selection for the
#: existing first-bind acquisition. Subsequent additive selectors keep their current
#: configuration contract; reset preserves the selected owner and this record.
#: Full Source startup logging and other module-initialization order remain
#: outside this finite selection repair.


#: Polar-fallback strategies accepted by :meth:`_NativeEphe.houses_ring`,
#: mirroring the pinned backend helper.

#: Julian and Gregorian calendar flags accepted by :meth:`_NativeEphe.julday`
#: and :meth:`_NativeEphe.revjul`, mirroring the pinned backend module
#: (``SE_JUL_CAL``/``SE_GREG_CAL``) the byte-identical utilities facade
#: reads off this handle.


class Error(Exception):
    """Base for the source-compatible validation and raw-star error families."""


class CalculationError(Error):
    """The selected native engine could not complete a numerical calculation."""


class EphemerisRangeError(CalculationError):
    """A LibEphemeris calculation requested data outside the available window.

    ``requested_jd`` is the Julian day of the sample refused by the engine,
    which can differ from the caller's instant near the coverage limits.
    The native handle supplies the original diagnostic and available metadata.
    """

    message: str
    requested_jd: float
    start_jd: float
    end_jd: float
    start_date: Optional[str]
    end_date: Optional[str]
    body_id: Optional[int]
    body_name: Optional[str]
    ephemeris_file: Optional[str]


class ConfigurationError(Error):
    """Required configuration absence with the source message and optional advice."""

    def __init__(self, message: str, missing_config: Optional[str] = None,
                 suggestion: Optional[str] = None):
        """Store original unitless error fields without acquiring data or state."""
        Exception.__init__(self, message)
        self.message = message
        self.missing_config = missing_config
        self.suggestion = suggestion

    def __str__(self) -> str:
        """Return the original source message without adding diagnostic text."""
        return self.message

    def __repr__(self) -> str:
        """Render the public source record with both optional configuration fields."""
        return (
            f"{type(self).__name__}({self.message!r}, missing_config={self.missing_config!r}, "
            f"suggestion={self.suggestion!r})"
        )


class DataNotFoundError(Error):
    """Source category for an admitted query absent from the native catalog."""


class SPKRequiredError(DataNotFoundError):
    """Strict precision requires a usable SPK for the requested body."""

    def __init__(self, message: str, body_id: Optional[int] = None,
                 body_name: Optional[str] = None):
        """Store the message, optional library identifier and optional body name."""
        message, body_id, body_name = _native.ephe_spk_error_fields(
            message=message, body_id=body_id, body_name=body_name,
        )
        Exception.__init__(self, message)
        self.message = message
        self.body_id = body_id
        self.body_name = body_name

    @classmethod
    def for_body(cls, body_id: int, body_name: str, horizons_id: str) -> "SPKRequiredError":
        """Construct an error with a Horizons registration hint."""
        return _native.ephe_spk_required_error_for_body(
            class_=cls,
            body_id=body_id,
            body_name=body_name,
            horizons_id=horizons_id,
        )


class UnknownBodyError(DataNotFoundError):
    """An unplaceable body with its original identifier and source message."""

    def __init__(self, message: str, body_id: Any = None):
        """Store message and original body without numeric coercion or geometry."""
        Exception.__init__(self, message)
        self.body_id = body_id
        self.message = message

    def __str__(self) -> str:
        """Render the source message unchanged."""
        return self.message

    def __repr__(self) -> str:
        """Render the source family record, also inherited by IllegalBodyError."""
        return f"{type(self).__name__}({self.message!r}, body_id={self.body_id!s})"


class IllegalBodyError(UnknownBodyError, ValueError):
    """A target no active native backend can place, also caught as ValueError."""


class StarNotFoundError(DataNotFoundError):
    """Native star lookup miss with the original query and search-form metadata."""

    def __init__(self, message: str, star_id: Any = None, search_type: Any = None):
        """Store the native message/form and original query without normalization."""
        Exception.__init__(self, message)
        self.message = message
        self.star_id = star_id
        self.search_type = search_type

    def __str__(self) -> str:
        """Return the unchanged native lookup message."""
        return self.message

    def __repr__(self) -> str:
        """Return the source record's message, query and search-form fields."""
        return (
            f"{type(self).__name__}({self.message!r}, star_id={self.star_id!r}, "
            f"search_type={self.search_type!r})"
        )


class InputValidationError(Error):
    """Source input-validation category; numeric native errors remain native."""


class CoordinateError(InputValidationError):
    """Invalid latitude/longitude with source message and range attributes.

    Degree values and bounds retain the original types. This pure error record
    carries no observer identity or astronomy; set_topo validates latitude
    before longitude, accepting the latter through360 degrees.
    """
    def __init__(self, message: str, coordinate_name: Any = None, value: Any = None,
                 min_value: Any = None, max_value: Any = None):
        """Store message, coordinate label and original degree value/bounds."""
        Exception.__init__(self, message)
        self.message = message
        self.coordinate_name = coordinate_name
        self.value = value
        self.min_value = min_value
        self.max_value = max_value

    def __str__(self) -> str:
        """Return the unchanged validation message, without calculated fields."""
        return self.message

    def __repr__(self) -> str:
        """Return the source error record's labels and scalar degree fields."""
        return (
            f"{type(self).__name__}({self.message!r}, coordinate_name={self.coordinate_name!r}, "
            f"value={self.value!s}, min_value={self.min_value!s}, max_value={self.max_value!s})"
        )


class EpheSessionClosedError(RuntimeError):
    """The shared handle was closed and must be reopened before use."""


@dataclass(frozen=True)
class EphemerisSessionConfig:
    """Effective configuration recorded for one open session block."""

    zodiac_type: Optional[str] = None
    sidereal_mode: Optional[str] = None
    custom_ayanamsa_t0: Optional[float] = None
    custom_ayanamsa_ayan_t0: Optional[float] = None
    perspective_type: Optional[str] = None
    topo: Optional[Tuple[float, float, float]] = None
    ephe_path: Optional[str] = None


# Declared source IDs; numerical support is checked by the selected engine.


# Distinct identity sentinels: globally absent site versus never synchronized.


# Source numeric constants are independent of selection and metadata labels.


#: The single shared handle. Facade modules must import this object, never a
#: copy, so configuration, lifecycle and test patches are visible everywhere.
# Original provider identity distinguishes native admission from real patches.


def _initialize_ephemeris(backend, path):
    def publish_optional(owner, methods):
        owner.get_saros_number, owner.sol_eclipse_max_time, owner.calc_solar_eclipse_duration = methods

    def finish_logging(logger):
        logger.propagate = False

    handle = _native.ephe_create(
        backend=backend,
        _path=path,
        publish_optional=publish_optional,
        finish_logging=finish_logging,
    )
    handle.__dict__.update(_native.ephe_declarations())
    return handle


ephe = _initialize_ephemeris(BACKEND_NAME, EPHE_DATA_PATH)
del _initialize_ephemeris

# The approved native backend is this shared facade, not a Python vendor module.
# Retain its current object identity for Source-compatible exception discovery.


POLAR_HOUSES_ERROR_TYPES: Tuple[type[BaseException], ...] = _native.ephe_polar_error_types(
    provider=ephe,
)


def houses_ex2_with_polar_fallback_ex(tjdut: float, lat: float, lon: float, hsys: bytes, flags: int, *, context: str='', polar_strategy: str='substitute_system') -> Tuple[Sequence[float], Sequence[float], Sequence[float], Sequence[float], Optional['PolarHouseFallbackModel']]:
    """Compute house cusps at the REAL latitude, substituting the SYSTEM if needed.

    Calls ``ephe.houses_ex2`` at the real observer ``lat``. If — and only if — the
    backend reports the chosen house system is undefined inside the polar circle
    (see :data:`POLAR_HOUSES_ERROR_TYPES`), it retries once and returns a record
    describing what was traded away. Every house system that IS defined at all
    latitudes (Whole Sign, Equal, Porphyry, Morinus, Meridian/axial, …) keeps the
    real latitude untouched.

    The default ``substitute_system`` strategy retries with Porphyry at the REAL
    latitude. This matters beyond tidiness: the Ascendant is the intersection of
    the ecliptic with the horizon, so it is a function of latitude alone and
    cannot depend on which house system was requested. Retrying at a clamped
    latitude — the previous behaviour — pushed the substituted latitude into
    ``ascmc`` and hence into the reported angles, so one place and instant
    yielded a DIFFERENT Ascendant under Placidus than under Whole Sign, and every
    latitude beyond the circle collapsed onto the same frozen 66° value.
    Substituting the system leaves the angles exact and confines the
    approximation to the intermediate cusps, which is where the ambiguity
    genuinely lives.

    ``clamp_latitude`` keeps the requested system and retries just inside the
    polar limit — the backend-reported threshold when it names one, the ±66° rule
    of thumb otherwise, whichever is tighter, since the limit is 90° − obliquity
    and so moves with the epoch.
    It is the honest choice only where the output has no angles to protect
    and no equivalent substitute — Gauquelin's 36 sectors — and is selected
    automatically for those identifiers.

    Args:
        tjdut: Julian Day (UT).
        lat: The REAL observer latitude.
        lon: Observer longitude.
        hsys: House system identifier as a 1-byte value (e.g. ``b"P"``).
        flags: Ephemeris iflag.
        context: Optional label for the WARNING (e.g. the subject/relocation name).
        polar_strategy: ``"substitute_system"`` (default) or ``"clamp_latitude"``.

    Returns:
        The 5-tuple ``(cusps, ascmc, cusps_speed, ascmc_speed, fallback)`` where
        ``fallback`` is a ``PolarHouseFallbackModel`` describing the substitution,
        or ``None`` when the requested system computed normally.
    """
    return _native.ephe_polar_extended(
        day=tjdut,
        latitude=lat,
        longitude=lon,
        system=hsys,
        flags=flags,
        context=context,
        strategy=polar_strategy,
        error_types=POLAR_HOUSES_ERROR_TYPES,
    )


@dataclass(frozen=True)
class HouseRing:
    """Everything one house call knows about the ring it just produced.

    The cusps and the angles come out of the same ephemeris call, and that is the
    only moment at which anything knows both. Twelve numbers on their own cannot
    say which house a Midheaven standing on a crowd of identical cusps opens —
    the information is not in them — so it is recorded here, once, instead of
    being re-derived by each factory or guessed at by each reader.
    """
    cusps: Sequence[float]
    ascmc: Sequence[float]
    cusps_speed: Sequence[float]
    ascmc_speed: Sequence[float]
    polar_fallback: Optional['PolarHouseFallbackModel'] = None
    angle_houses: dict[str, 'Houses'] = field(default_factory=dict)
    coincident_cusps: list[list[int]] = field(default_factory=list)


def houses_ring_with_polar_fallback(tjdut: float, lat: float, lon: float, hsys: bytes, flags: int, *, context: str='', polar_strategy: str='substitute_system') -> HouseRing:
    """The house ring, with what only this call can know recorded on it.

    Same computation and same polar substitution as
    :func:`houses_ex2_with_polar_fallback_ex` — this adds the two facts that are
    knowable here and nowhere downstream: which house each angle opens, and which
    cusps stand on top of each other. The natal factory calls this; the relocated
    chart, which has to shift the ring by the ayanamsa first, asks the same two
    questions of the shifted ring itself. The tuple-returning siblings stay for
    callers that want neither.
    """
    return _native.ephe_polar_ring(
        day=tjdut,
        latitude=lat,
        longitude=lon,
        system=hsys,
        flags=flags,
        context=context,
        strategy=polar_strategy,
        error_types=POLAR_HOUSES_ERROR_TYPES,
    )


def houses_ex2_with_polar_fallback(tjdut: float, lat: float, lon: float, hsys: bytes, flags: int, *, context: str='') -> Tuple[Sequence[float], Sequence[float], Sequence[float], Sequence[float]]:
    """Backwards-compatible view of :func:`houses_ex2_with_polar_fallback_ex`.

    Same behaviour, minus the fallback record: callers that have nowhere to put a
    ``PolarHouseFallbackModel`` still get the corrected cusps and the WARNING.

    Returns:
        The 4-tuple ``(cusps, ascmc, cusps_speed, ascmc_speed)``.
    """
    return _native.ephe_polar_compatible(
        day=tjdut,
        latitude=lat,
        longitude=lon,
        system=hsys,
        flags=flags,
        context=context,
        error_types=POLAR_HOUSES_ERROR_TYPES,
    )

def reset_ephemeris_session() -> None:
    """Reset per-calculation ephemeris state without degrading the backend.

    Uses ``reset_session()`` when the backend provides it (libephemeris),
    which clears sidereal mode, topocentric coordinates and per-call flags
    while keeping the LEB reader, Skyfield timescale and SPK kernels alive.
    Falls back to ``close()`` on backends without ``reset_session()``.

    Both reset paths clear the libephemeris calculation mode, so the mode
    pinned at import time (``KERYKEION_LEB_MODE``, default ``"auto"``) is
    re-applied afterwards, including an explicit strict ``"leb"`` selection.

    Callers must hold ``EPHEMERIS_LOCK``. Never call ``ephe.close()``
    directly; use this function (or ``ephemeris_session``) instead.
    """
    return _native.ephe_reset_session()


def ephemeris_session(
    *,
    zodiac_type: Optional[str] = None,
    sidereal_mode: Optional[str] = None,
    custom_ayanamsa_t0: Optional[float] = None,
    custom_ayanamsa_ayan_t0: Optional[float] = None,
    perspective_type: Optional[str] = None,
    topo: Optional[Tuple[float, float, float]] = None,
    ephe_path: Optional[str] = None,
) -> Iterator[int]:
    """Serialized, self-cleaning ephemeris calculation session.

    This is the single supported way for kerykeion code to touch the
    process-global ephemeris state (``set_ephe_path``, ``set_sid_mode``,
    ``set_topo``). It acquires ``EPHEMERIS_LOCK``, applies the requested
    configuration, yields the ``iflag`` to pass to ``ephe.calc_ut``-style
    functions, and on exit resets the session via
    :func:`reset_ephemeris_session` and releases the lock.

    Args:
        zodiac_type: ``"Tropical"`` (default) or ``"Sidereal"``. When sidereal,
            ``FLG_SIDEREAL`` is OR-ed into the yielded iflag and the sidereal
            mode is configured on the backend.
        sidereal_mode: Named ayanamsa (e.g. ``"LAHIRI"``) or ``"USER"``. Raw
            callers that leave it unset fall back to the shared
            ``DEFAULT_SIDEREAL_MODE`` (currently ``"FAGAN_BRADLEY"``) when
            ``zodiac_type`` is sidereal.
        custom_ayanamsa_t0: Reference epoch (JD) for ``sidereal_mode="USER"``.
        custom_ayanamsa_ayan_t0: Ayanamsa value (degrees) at ``t0`` for
            ``sidereal_mode="USER"``.
        perspective_type: One of ``"Apparent Geocentric"`` (default),
            ``"True Geocentric"``, ``"Heliocentric"``, ``"Topocentric"``,
            ``"Barycentric"``, or a supported planetocentric perspective.
        topo: ``(lng, lat, altitude_m)`` observer tuple, required when
            ``perspective_type="Topocentric"``.
        ephe_path: Temporary ephemeris data path. The built-in handle uses
            its persistent override when supplied, or ``EPHE_DATA_PATH``.
            The previous path is restored when the context exits.

    Yields:
        int: Base iflag (``FLG_SWIEPH | FLG_SPEED`` plus perspective/sidereal
        flags). OR in additional flags (e.g. ``FLG_EQUATORIAL``) as needed.

    Usage::

        from kerykeion.ephemeris_backend.backend import ephemeris_session

        with ephemeris_session(zodiac_type=subject.zodiac_type,
                               sidereal_mode=subject.sidereal_mode) as iflag:
            lon = ephe.calc_ut(jd, ephe.SUN, iflag)[0][0]

    Notes:
        - Nested sessions on the same thread raise ``RuntimeError`` before the
          inner session mutates backend state. Keep sessions as narrow as
          possible and exit the outer session before building subjects or
          calling another factory that opens its own session.
        - Unknown zodiac/perspective names raise ``ValueError`` rather than
          silently selecting the apparent-tropical defaults.
        - Planetocentric perspective names (``"Selenocentric"``,
          ``"Marscentric"``, ...) are accepted as valid, but the session sets
          no calculation flag for them: ``calc_ut`` inside such a session still
          returns geocentric positions. Planetocentric positions must be
          fetched with ``ephe.calc_pctr`` (TT Julian Day), as the subject and
          primary-directions factories do.
        - ``sidereal_mode="USER"`` raises ``ValueError`` when the custom
          ayanamsa parameters are missing or non-finite.
    """
    return _native.ephe_session(
        zodiac_type=zodiac_type,
        sidereal_mode=sidereal_mode,
        custom_ayanamsa_t0=custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0=custom_ayanamsa_ayan_t0,
        perspective_type=perspective_type,
        topo=topo,
        ephe_path=ephe_path,
    )


def ephemeris_trace() -> Iterator[Optional[int]]:
    """Scope per-call source tracing to the block, resetting the token always.

    Opens the live selection's tracing channel and yields its generation
    token; the map stays readable inside the block (provenance logging runs
    there) and the token is reset on exit, including early errors. Losing
    the token would leave the channel active, so every later un-scoped
    calculation would keep appending to an orphan map — which is why the
    reset lives in a ``finally`` rather than on the success path. Yields
    ``None`` on selections without a channel (analytical), mirroring the
    pin's backend guard that yields ``None`` where ``start_tracing`` is
    absent. Adaptation: the pin's token is a producer-internal
    ``ContextVar`` token reset via ``token.var.reset(token)``; this
    boundary's token is an opaque generation int reset here via
    :meth:`ephe.reset_tracing`, and the reset failure is swallowed broadly
    on purpose so it never replaces an in-flight calculation exception.
    """
    return _native.ephe_trace()


__all__ = [
    "ephe",
    "BACKEND_NAME",
    "EPHE_DATA_PATH",
    "EPHEMERIS_LOCK",
    "ephemeris_session",
    "reset_ephemeris_session",
]
