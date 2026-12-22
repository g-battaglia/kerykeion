"""Fixed, explicit Discepolo V2 scoring and reproducible numerical data."""
from kerykeion import _native
from .calculator import score_positions
from .models import RelationshipScoreV2Model, ScoreContactV2Model, ScoreMetadataV2Model

__all__ = ["RelationshipScoreFactoryV2", "RelationshipScoreV2Model", "ScoreContactV2Model", "ScoreMetadataV2Model", "score_positions"]


def __getattr__(name: str):
    """Resolve the V2 factory without importing subject factories during schema setup."""
    return _native.relationship_factory_export(name=name, v2_only=True)


def __dir__():
    """Include the lazy factory in the public package listing."""
    return _native.relationship_exports(names=__all__, v2_only=True)
