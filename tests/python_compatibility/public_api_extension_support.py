"""Preserve the pinned root sequence around the versioned score exports."""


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
