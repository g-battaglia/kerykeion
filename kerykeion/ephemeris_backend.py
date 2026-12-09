"""Compatibility for sidereal houses in LibEphemeris 4.1.

Planet calculations use per-subject contexts. The context's houses method
only exposes tropical houses in this release; serialize the legacy sidereal
house operation and restore the previous mode even if calculation fails.
"""
from threading import RLock
import libephemeris as ephe

_sidereal_house_lock = RLock()


def sidereal_houses(context, *, tjdut, lat, lon, hsys, flags):
    with _sidereal_house_lock:
        previous = ephe.get_sid_mode(full=True)
        try:
            ephe.set_sid_mode(*context.get_sid_mode(full=True))
            return ephe.houses_ex(tjdut, lat, lon, hsys, flags)
        finally:
            ephe.set_sid_mode(*previous)
