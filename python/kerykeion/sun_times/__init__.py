# -*- coding: utf-8 -*-
"""Sun Times.

High-level factory for sunrise / sunset / solar-noon / day-length at a place and
civil date, computed through the shared per-call ephemeris boundary (no
astrological subject is built).

The main entry point is:
    - SunTimesFactory
"""

from .factory import SunTimesFactory

__all__ = ["SunTimesFactory"]
