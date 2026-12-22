"""Pure typed Rust scoring from five canonical longitudes per subject."""

from collections.abc import Mapping

from kerykeion import _native
from kerykeion.schemas.exceptions import KerykeionException  # noqa: F401 - public import
from kerykeion.schemas.models import (  # noqa: F401
    RelationshipScoreAspectModel,
    ScoreBreakdownItemModel,
)

from .models import RelationshipScoreV2Model, ScoreContactV2Model, ScoreMetadataV2Model  # noqa: F401


def validate_positions(values: Mapping[str, float]) -> dict[str, float]:
    """Return a fresh mapping of the five scoring longitudes in profile order.

    Extra points are ignored. Missing points, booleans, non-numbers and values
    outside the finite range [0, 360) degrees raise KerykeionException.
    """
    return _native.relationship_validate_positions(values=values)


def score_positions(first: Mapping[str, float], second: Mapping[str, float], *, subject_names: tuple[str, str] = ("A", "B")) -> RelationshipScoreV2Model:
    """Score five longitudes per subject, with no ephemeris calls or I/O.

    Args:
        first: Sun, Moon, Ascendant, Venus and Mars in finite [0, 360) degrees.
        second: The same five longitudes for subject B. Extra points are ignored.
        subject_names: Two names retained verbatim, in A/B order.

    Returns:
        Fresh contacts, breakdown and policy metadata. Physical distance/orbit
        remain unrounded; scoring geometry is floored before the >190° wrap.
        The subjects list is empty for this position-only entry point.

    Raises:
        KerykeionException: Missing, boolean, nonnumeric or invalid longitudes.
    """
    return _native.relationship_score_positions(
        first=first,
        second=second,
        subject_names=subject_names,
    )
