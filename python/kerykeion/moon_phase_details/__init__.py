# -*- coding: utf-8 -*-
"""
Moon Phase Details

This module exposes the high-level factory for building rich moon
phase context data structures, suitable for API responses and user
interfaces.

The main entry point is:
    - MoonPhaseDetailsFactory

It composes per-call ephemeris operations from the shared
``kerykeion.ephemeris_backend`` boundary with Kerykeion's existing
astrological subject models to produce a `MoonPhaseOverviewModel`
instance.
"""

from .factory import MoonPhaseDetailsFactory

__all__ = ["MoonPhaseDetailsFactory"]
