"""S1 chart-data factories use identical supplied points on both implementations."""

import json
import copy
from contextlib import ExitStack
from unittest.mock import patch
from pathlib import Path
import sys
from types import MappingProxyType
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from installed_charts_support import differential, observe, subject


def snapshot():
    from kerykeion.chart_data import ChartDataFactory
    from inspect import signature
    legacy = {"score_version": "v1"} if "score_version" in signature(ChartDataFactory.create_chart_data).parameters else {}
    from kerykeion.schemas import models as m
    first, second = subject(), subject("Second")
    composite = m.CompositeSubjectModel.model_construct(**first.__dict__, first_subject=first, second_subject=second, composite_chart_type="Midpoint")
    returning = m.PlanetReturnModel.model_construct(**second.__dict__, return_type="Solar")
    result = {}
    for kind, left, right in (
        ("Natal", first, None), ("Synastry", first, second), ("Transit", first, second),
        ("Progression", first, second), ("Composite", composite, None),
        ("SingleReturnChart", returning, None), ("DualReturnChart", first, returning),
    ):
        result[kind] = observe(lambda kind=kind, left=left, right=right:
            ChartDataFactory.create_chart_data(kind, left, right, **legacy))
    for method in ("create_natal_chart_data", "create_composite_chart_data", "create_single_wheel_return_chart_data"):
        value = composite if "composite" in method else returning if "return" in method else first
        result[method] = observe(lambda method=method, value=value: getattr(ChartDataFactory, method)(value))
    for method in ("create_synastry_chart_data", "create_transit_chart_data", "create_progression_chart_data", "create_return_chart_data"):
        right = returning if "return" in method else second
        result[method] = observe(lambda method=method, right=right: getattr(ChartDataFactory, method)(first, right, **(legacy if method == "create_synastry_chart_data" else {})))
    for options in (
        {"active_points": ["Sun", "Moon"]}, {"axis_orb_limit": 0.5},
        {"distribution_method": "pure_count"}, {"custom_distribution_weights": {"Sun": 5.0}},
        {"point_orb_adjustments": {"Sun": 1.5}},
    ):
        result["option_" + next(iter(options))] = observe(lambda options=options:
            ChartDataFactory.create_natal_chart_data(first, **options))
    result["unknown_chart"] = observe(lambda: ChartDataFactory.create_chart_data("Unknown", first, **legacy))
    result["missing_second"] = observe(lambda: ChartDataFactory.create_chart_data("Synastry", first, **legacy))
    result["wrong_composite"] = observe(lambda: ChartDataFactory.create_chart_data("Composite", first, **legacy))
    result["wrong_return"] = observe(lambda: ChartDataFactory.create_chart_data("SingleReturnChart", first, **legacy))
    # Public construction shape and original subject sharing are observable.
    def shape(value):
        if hasattr(value, "model_fields_set"):
            return {"type": type(value).__name__, "fields_set": sorted(value.model_fields_set),
                "children": {name: shape(getattr(value, name)) for name in type(value).model_fields}}
        if isinstance(value, (list, tuple)):
            return [shape(item) for item in value]
        if isinstance(value, dict):
            return {key: shape(item) for key, item in value.items()}
        return type(value).__name__
    for kind, left, right in (
        ("Natal", first, None), ("Synastry", first, second),
        ("Transit", first, second), ("Composite", composite, None),
        ("SingleReturnChart", returning, None), ("DualReturnChart", first, returning),
        ("Progression", first, second),
    ):
        def details(kind=kind, left=left, right=right):
            value = ChartDataFactory.create_chart_data(kind, left, right,
                include_relationship_score=True, **legacy)
            if right is None:
                identity = [value.subject is left]
            else:
                identity = [value.first_subject is left, value.second_subject is right]
                if value.relationship_score is not None:
                    identity.extend([value.relationship_score.subjects[0] is left,
                                     value.relationship_score.subjects[1] is right])
            return {"identity": identity, "shape": shape(value)}
        result["public_shape_" + kind] = observe(details)
    for label, options in (
        ("empty", {"active_points": [], "active_aspects": []}),
        ("duplicates", {"active_points": ["Moon", "Sun", "Moon"]}),
        ("explicit_empty_adjustments", {"point_orb_adjustments": {}}),
        ("aspect_keyed_orbs", {"point_orb_adjustments": {"Sun": {"*": 1.5, "conjunction": 2.0}}}),
        ("bad_orb_leaf", {"point_orb_adjustments": {"Sun": "wide"}}),
        ("bad_orb_strategy", {"point_orb_adjustment_strategy": "widest"}),
        ("bad_axis_limit", {"axis_orb_limit": -1.0}),
        ("unknown_aspect", {"active_aspects": [{"name": "unrecognized", "orb": 3.0}]}),
    ):
        result["boundary_" + label] = observe(lambda options=options:
            ChartDataFactory.create_natal_chart_data(first, **options))
    for spelling in ("classic", "traditional", "counts", "any nonweighted spelling"):
        result["nonweighted_" + spelling] = observe(lambda spelling=spelling:
            ChartDataFactory.create_natal_chart_data(first, distribution_method=spelling))
    # Mutable child settings belong to the child owner, even when invoked by
    # ChartDataFactory. Restore all declarations before the remaining cases.
    import kerykeion.relationship_score.factory as score_owner
    changed = {
        "DESTINY_SIGN_POINTS": 11,
        "HIGH_PRECISION_ORBIT_THRESHOLD": 0.125,
        "MAJOR_ASPECT_POINTS_HIGH_PRECISION": 9,
        "MAJOR_ASPECT_POINTS_STANDARD": 6,
        "MINOR_ASPECT_POINTS": 3,
        "SUN_ASCENDANT_ASPECT_POINTS": 2,
        "MOON_ASCENDANT_ASPECT_POINTS": 4,
        "VENUS_MARS_ASPECT_POINTS": 5,
        "DISCEPOLO_SCORE_ACTIVE_ASPECTS": [{"name": "conjunction", "orb": 0.125}],
    }
    with ExitStack() as settings:
        for name, value in changed.items():
            settings.enter_context(patch.object(score_owner, name, value))
        settings.enter_context(patch.object(score_owner.RelationshipScoreFactory,
            "MAJOR_ASPECTS", {"conjunction"}))
        settings.enter_context(patch.object(score_owner.RelationshipScoreFactory,
            "SCORE_MAPPING", [("Minimal", 1000.0), ("Rare Exceptional", float("inf"))]))
        result["captured_public_score_settings"] = observe(lambda:
            ChartDataFactory.create_synastry_chart_data(first, second, **legacy))
    no_sun = first.model_copy(update={"sun": None})
    result["missing_sun_warning"] = observe(lambda:
        ChartDataFactory.create_synastry_chart_data(no_sun, second, **legacy))
    def mutation():
        value = subject("Mutable")
        one = ChartDataFactory.create_natal_chart_data(value, active_aspects=[])
        old = copy.deepcopy(one.angularities)
        value.name = "Changed <&>"
        value.sun.abs_pos = value.ascendant.abs_pos + 0.03125
        two = ChartDataFactory.create_natal_chart_data(value, active_aspects=[])
        return {"same_subject": [one.subject is value, two.subject is value],
                "current_name": one.subject.name, "old_angularities": old,
                "new_angularities": two.angularities}
    result["between_call_mutation"] = observe(mutation)
    # Synastry counts and analyses use the shared tracking intersection;
    # transit temperament and per-subject analyses retain each subject's set.
    restricted = second.model_copy(deep=True)
    restricted.active_points = ["Moon"]
    for kind in ("Synastry", "Transit"):
        result["distinct_tracking_" + kind] = observe(lambda kind=kind:
            ChartDataFactory.create_chart_data(kind, first, restricted,
                active_aspects=[], include_house_comparison=False, **legacy))
    grouped = first.model_copy(deep=True)
    grouped.jupiter = grouped.mars.model_copy(update={"name": "Jupiter"})
    grouped.active_points = ["Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter"]
    for field in ("sun", "moon", "mercury"):
        getattr(grouped, field).house = "First_House"
        getattr(grouped, field).abs_pos = 10.03125
    for field in ("venus", "mars", "jupiter"):
        getattr(grouped, field).house = "Second_House"
        getattr(grouped, field).abs_pos = 190.03125
    for field, absolute in (("ascendant", 10.0), ("medium_coeli", 10.0),
                            ("descendant", 190.0), ("imum_coeli", 190.0)):
        getattr(grouped, field).abs_pos = absolute
    result["stable_analysis_ties"] = observe(lambda:
        ChartDataFactory.create_natal_chart_data(grouped, active_aspects=[]))
    nonterrestrial = grouped.model_copy(update={"perspective_type": "Heliocentric"})
    result["nonterrestrial_analyses"] = observe(lambda:
        ChartDataFactory.create_natal_chart_data(nonterrestrial, active_aspects=[]))
    for label, weight in (("zero", 0.0), ("negative", -1.0)):
        result["distribution_total_" + label] = observe(lambda weight=weight:
            ChartDataFactory.create_natal_chart_data(first, active_points=["Sun", "Moon"],
                active_aspects=[], custom_distribution_weights={"Sun": weight, "Moon": weight}))
    for label, kind, left, right in (
        ("dual_return", "DualReturnChart", first, second),
        ("progression_first", "Progression", returning, second),
        ("progression_second", "Progression", first, returning),
    ):
        result["wrong_role_" + label] = observe(lambda kind=kind, left=left, right=right:
            ChartDataFactory.create_chart_data(kind, left, right, **legacy))
    # Composite analyses consume its own base geometry. Its public parents,
    # point aliases and their sparse construction fields stay in the original
    # owner rather than being rebuilt during chart calculation.
    def composite_aliases():
        parent_one, parent_two = subject("Parent one"), subject("Parent two")
        value = m.CompositeSubjectModel.model_construct(**parent_one.__dict__,
            first_subject=parent_one, second_subject=parent_two,
            composite_chart_type="Midpoint")
        before = ChartDataFactory.create_composite_chart_data(value,
            active_points=["Sun", "Moon", "Mercury"], active_aspects=[])
        old = {"json": before.model_dump(mode="json"), "shape": shape(before)}
        parent_one.name = "Changed original parent"
        parent_two.moon.declination = -0.0
        value.sun.abs_pos = value.ascendant.abs_pos + 0.125
        value.sun.house = "First_House"
        after = ChartDataFactory.create_composite_chart_data(value,
            active_points=["Sun", "Moon", "Mercury"], active_aspects=[])
        aliases = [before.subject is value, after.subject is value,
            after.subject.first_subject is parent_one,
            after.subject.second_subject is parent_two,
            after.subject.sun is value.sun,
            after.subject.sun is parent_one.sun,
            before.subject.first_subject.name == "Changed original parent"]
        assert all(aliases)
        return {"before": old, "after": after.model_dump(mode="json"),
            "shape": shape(after), "aliases": aliases}
    result["composite_original_parent_and_point_aliases"] = observe(composite_aliases)
    # Install only the documented shared ephe seam, identically on both sides.
    # The provider has no astronomical engine and consumes supplied longitudes.
    from kerykeion.ephemeris_backend import backend
    class Geometry:
        def __init__(self, original): self.original = original
        def __getattr__(self, name): return getattr(self.original, name)
        def difdeg2n(self, one, two):
            return ((one - two + 180.0) % 360.0) - 180.0
    saved = backend.ephe
    try:
        backend.ephe = Geometry(saved)
        result["supplied_geometry"] = observe(lambda:
            ChartDataFactory.create_synastry_chart_data(first, second,
                active_points=["Sun", "Moon"], include_house_comparison=False, **legacy))
    finally:
        backend.ephe = saved
    return result


def distribution_snapshot():
    from kerykeion.chart_data import ChartDataFactory as factory
    from kerykeion.charts import utils
    from kerykeion.schemas import models

    first, second = subject(), subject("Second")
    composite = models.CompositeSubjectModel.model_construct(
        **first.__dict__, first_subject=first, second_subject=second, composite_chart_type="Midpoint")
    returning = models.PlanetReturnModel.model_construct(**second.__dict__, return_type="Solar")
    calls = [
        (factory.create_chart_data, ("Natal", first), {}),
        (factory.create_natal_chart_data, (first,), {}),
        (factory.create_composite_chart_data, (composite,), {}),
        (factory.create_single_wheel_return_chart_data, (returning,), {}),
        (factory.create_synastry_chart_data, (first, second), {"include_relationship_score": False}),
        (factory.create_transit_chart_data, (first, second), {}),
        (factory.create_progression_chart_data, (first, second), {}),
        (factory.create_return_chart_data, (first, returning), {}),
    ]
    result = {}
    for phase in ("mapping", "changed", "removed", "pure_count"):
        with patch.dict(utils.DEFAULT_WEIGHTED_POINT_WEIGHTS, {}):
            options = {"active_points": ["Sun"], "active_aspects": []}
            if phase == "mapping":
                options["custom_distribution_weights"] = MappingProxyType({"SUN": 2.5, "sun": 4.5})
            elif phase == "removed":
                del utils.DEFAULT_WEIGHTED_POINT_WEIGHTS["sun"]
            else:
                utils.DEFAULT_WEIGHTED_POINT_WEIGHTS["sun"] = 7.0
                if phase == "pure_count":
                    options["distribution_method"] = "pure_count"
            for create, args, extra in calls:
                chart = create(*args, **options, **extra)
                result[f"{phase}:{create.__name__}"] = [
                    [(key, value.hex() if isinstance(value, float) else value)
                     for key, value in distribution.model_dump().items()]
                    for distribution in (chart.element_distribution, chart.quality_distribution)
                ]
    return result


class S1ChartDataTests(unittest.TestCase):
    def test_public_chart_data_match_source(self):
        differential(self, Path(__file__))

    def test_public_factory_distribution_inputs_match_source(self):
        differential(self, Path(__file__), snapshot="--distribution-snapshot")


if __name__ == "__main__":
    if "--distribution-snapshot" in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        print(json.dumps(distribution_snapshot()))
    elif "--snapshot" in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        print(json.dumps(snapshot(), ensure_ascii=True))
    else:
        unittest.main()
