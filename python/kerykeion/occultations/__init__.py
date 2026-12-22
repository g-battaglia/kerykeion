# -*- coding: utf-8 -*-
"""Occultations sub-package.

Provides the :class:`OccultationFactory` for searching lunar occultation
events via the shared ephemeris boundary.
"""

from .factory import OccultationFactory, OccultationModel

__all__ = ["OccultationFactory", "OccultationModel"]
