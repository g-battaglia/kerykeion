"""LibEphemeris adapter for the Kerykeion V5 subject and event APIs.

The legacy factory configures observer and sidereal state before making a
series of calls. Serialize the entire transaction, not just individual calls.
The minor-body coverage checks preserve V5's absent-point behavior; they do
not adjust any position returned by LibEphemeris.
"""

from contextlib import contextmanager
from functools import wraps
from threading import RLock

import libephemeris as _engine


_LOCK = RLock()
_MAIN_MINOR_BODIES = frozenset(range(15, 21))
_TNOS = frozenset((146199, 100377, 146108, 146472, 38978, 100482, 60000))
# Main file selection stops at 2400-01-01 on a fresh legacy request, even
# though the shipped Swiss file's header advertises a later upper limit.
_MAIN_TT = (2378496.5, 2597641.5)
_TNO_TT = (2268932.5, 2488932.5)
_SPEED_OF_LIGHT_AU_PER_DAY = 173.144632674240
_LEGACY_NODE_MODES = frozenset(
    getattr(_engine, "SIDM_" + name)
    for name in (
        "GALCENT_0SAG", "GALCENT_COCHRANE", "GALCENT_MULA_WILHELM", "GALCENT_RGILBRAND",
        "GALEQU_IAU1958", "GALEQU_MULA", "GALEQU_TRUE", "TRUE_CITRA", "TRUE_MULA",
        "TRUE_PUSHYA", "TRUE_REVATI", "TRUE_SHEORAN",
    )
)


def serial_transaction(factory):
    """Keep the shared lock held across configuration, calculation and cleanup."""
    @wraps(factory)
    @contextmanager
    def transaction(*args, **kwargs):
        with _LOCK, factory(*args, **kwargs) as result:
            yield result

    return transaction


def calc_ut(tjdut, planet, flags=258):
    """Calculate an apparent position with V5's legacy availability policy."""
    with _LOCK:
        if (
            planet == _engine.TRUE_NODE
            and flags & _engine.FLG_SIDEREAL
            and _engine.get_sid_mode() in _LEGACY_NODE_MODES
        ):
            raise RuntimeError("True Node unavailable in this legacy sidereal mode")
        main_file = planet in _MAIN_MINOR_BODIES
        if not (main_file or planet in _TNOS):
            return _engine.calc_ut(tjdut, planet, flags)

        start, end = _MAIN_TT if main_file else _TNO_TT
        tt = tjdut + _engine.deltat_ex(tjdut, flags & 7)
        if not start <= tt <= end or (main_file and tt == end):
            raise RuntimeError(f"Minor body {planet} outside legacy file coverage")

        token = _engine.start_tracing()
        try:
            result = _engine.calc_ut(tjdut, planet, flags)
            if _engine.get_trace_results().get(planet) != "LEB":
                raise RuntimeError(f"Unqualified provider for minor body {planet}")
        finally:
            token.reset()

        if not flags & (_engine.FLG_TRUEPOS | _engine.FLG_HELCTR):
            # Apparent coordinates depend on the retarded epoch as well.
            retarded_tt = tt - result[0][2] / _SPEED_OF_LIGHT_AU_PER_DAY
            if not start <= retarded_tt <= end:
                raise RuntimeError(f"Minor body {planet} outside legacy apparent-position coverage")
        return result


def __getattr__(name):
    attr = getattr(_engine, name)
    if not callable(attr):
        return attr

    @wraps(attr)
    def guarded(*args, **kwargs):
        with _LOCK:
            return attr(*args, **kwargs)

    return guarded
