"""Explicit fixed-profile factory backed by typed Rust Core."""

from kerykeion import _native
from kerykeion.relationship_score.factory import RelationshipScoreFactory
from kerykeion.schemas.exceptions import KerykeionException  # noqa: F401 - public import
from kerykeion.schemas.models import AstrologicalSubjectModel
from kerykeion.utilities.core import require_same_frame  # noqa: F401 - public import

from .calculator import score_positions, validate_positions  # noqa: F401 - public imports
from .models import RelationshipScoreV2Model


class RelationshipScoreFactoryV2(RelationshipScoreFactory):
    """Snapshot two Tropical/Apparent Geocentric natal subjects for V2 scoring.

    Both subjects require Sun, Moon, Ascendant, Venus and Mars. The score
    getter returns independent result data, and subject properties return copies.
    Invalid frames or positions raise KerykeionException during construction.
    """

    def __init__(self, first_subject: AstrologicalSubjectModel, second_subject: AstrologicalSubjectModel):
        """Snapshot both subjects for the fixed V2 recognition and award policy.

        Each needs Sun, Moon, Ascendant, Venus and Mars in Tropical/Apparent
        Geocentric coordinates. Invalid frames or positions raise
        KerykeionException. Later getters return independent result data.
        """
        _native.relationship_score_initialize_v2(factory=self, first=first_subject, second=second_subject)

    @property
    def first_subject(self) -> AstrologicalSubjectModel:
        """Return an independent copy of the first subject as supplied at construction."""
        return _native.relationship_score_subject_v2(state=self._state, second=False)

    @property
    def second_subject(self) -> AstrologicalSubjectModel:
        """Return an independent copy of the second subject as supplied at construction."""
        return _native.relationship_score_subject_v2(state=self._state, second=True)

    def get_relationship_score(self) -> RelationshipScoreV2Model:
        """Return a new V2 score with its audit metadata and independent subject copies."""
        return _native.relationship_score_compute_v2(state=self._state)
