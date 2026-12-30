"""Preserve the pinned root sequence around the explicit v7 additions."""

LONGITUDE_EXPORTS = (
    "LongitudeArc", "LongitudeAspect", "LongitudeCrossing",
    "LongitudeEventsFactory", "LongitudeEventsModel",
)


def root_exports_v7(reference):
    """Place the longitude API between sign ingresses and mundane aspects."""
    names = root_exports_with_score_versions(reference)
    if set(LONGITUDE_EXPORTS).intersection(names):
        raise AssertionError("longitude exports already present in the reference")
    if names.count("MundaneAspectFactory") != 1:
        raise ValueError("expected exactly one MundaneAspectFactory in the reference")
    index = names.index("MundaneAspectFactory")
    names[index:index] = LONGITUDE_EXPORTS
    return names


def root_exports_with_score_versions(reference):
    """Keep the versioned factories and typed V2 result beside their legacy names."""
    names = list(reference)
    extensions = {
        "RelationshipScoreFactory": ("RelationshipScoreFactoryV1", "RelationshipScoreFactoryV2"),
        "RelationshipScoreModel": ("RelationshipScoreV2Model",),
    }
    for anchor, additions in extensions.items():
        if any(name in names for name in additions):
            raise AssertionError("expected the immutable pre-extension root sequence")
        if names.count(anchor) != 1:
            raise ValueError(f"expected exactly one {anchor} in the reference")
        index = names.index(anchor) + 1
        names[index:index] = additions
    return names
