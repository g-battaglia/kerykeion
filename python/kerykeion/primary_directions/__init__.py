# -*- coding: utf-8 -*-
"""Primary directions.

Placidus semi-arc primary directions ("under the pole" variant) for a
natal instant, computed through the shared native ephemeris boundary (no
Python astronomy engine).

The main entry points are:
    - PrimaryDirectionsFactory
    - PrimaryDirectionModel
    - SpeculumEntryModel
"""

from .factory import PrimaryDirectionModel, PrimaryDirectionsFactory, SpeculumEntryModel

__all__ = ["PrimaryDirectionsFactory", "PrimaryDirectionModel", "SpeculumEntryModel"]
