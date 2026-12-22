# -*- coding: utf-8 -*-
"""
Relationship Score

Ciro Discepolo's Cosmic Synastry scoring: weighted aspect and placement
counts between two subjects, with a per-item breakdown.

The main entry point is:
    - RelationshipScoreFactory
"""

from kerykeion import _native
from .v2.models import RelationshipScoreV2Model, ScoreContactV2Model, ScoreMetadataV2Model

__all__ = [
    "RelationshipScoreFactory",
    "RelationshipScoreV2Model",
    "ScoreContactV2Model",
    "ScoreMetadataV2Model",
    "RelationshipScoreFactoryV1",
    "RelationshipScoreFactoryV2",
]


def __getattr__(name: str):
    """Load factories only after the chart schemas they depend on are ready."""
    return _native.relationship_factory_export(name=name, v2_only=False)


def __dir__():
    """Include the lazy factories in the public package listing."""
    return _native.relationship_exports(names=__all__, v2_only=False)
