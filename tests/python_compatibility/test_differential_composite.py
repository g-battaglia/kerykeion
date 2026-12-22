"""Public composite behavior against the complete isolated Source package.

Manual canonical subjects and the existing identical SubjectEphe fixture test
application rules only. Model observations stay in child-process RAM.
"""

import contextlib
import copy
import inspect
import io
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from installed_charts_support import differential, observe, subject
from documentation_additions_support import reference_docstring


def field_sets(value):
    """Retain canonical nested types and supplied fields, not private state."""
    if hasattr(type(value), "model_fields"):
        return {
            "type": type(value).__module__ + "." + type(value).__name__,
            "fields_set": sorted(value.model_fields_set),
            "models": {
                name: field_sets(getattr(value, name))
                for name in type(value).model_fields
                if hasattr(type(getattr(value, name)), "model_fields")
                or isinstance(getattr(value, name), (list, tuple, dict))
            },
        }
    if isinstance(value, (list, tuple)):
        return [field_sets(item) for item in value]
    if isinstance(value, dict):
        return {key: field_sets(item) for key, item in value.items()}
    return None


def serialized(model):
    return {
        "types_and_field_sets": field_sets(model),
        "json_mode": model.model_dump(mode="json"),
        "supplied_json": model.model_dump(mode="json", exclude_unset=True),
        "json_text": model.model_dump_json(),
    }


def snapshot():
    from kerykeion.composite_subject import factory
    from kerykeion.schemas.models import CompositeSubjectModel
    from test_differential_subjects import (
        SubjectEphe, composite_snapshot, subject_provider,
    )

    # Preserve the existing independent synthetic cases: all anchors, active
    # point sets, perspectives, reverse rings, public mutation, constructor
    # errors, CE/BCE Davison recasts, enrichment and original calendar errors.
    result = composite_snapshot()
    for case, outcome in result.items():
        if not case.startswith("error/"):
            assert "result" in outcome, "ordinary composite fixture failed: " + case

    cls = factory.CompositeSubjectFactory

    def declarations():
        names = ("__init__", "__str__", "__repr__", "__eq__", "__hash__",
                 "__copy__", "__setitem__", "__getitem__",
                 "get_midpoint_composite_subject_model",
                 "get_davison_composite_subject_model")
        functions = [(name, getattr(factory, name)) for name in (
            "composite_frame", "place_on_composite_frame", "composite_house_cusps")]
        functions += [("CompositeSubjectFactory." + name, getattr(cls, name)) for name in names]
        return {
            "class": [cls.__module__, cls.__name__, cls.__doc__],
            "annotations": {name: repr(value) for name, value in cls.__annotations__.items()},
            "callables": {
                name: [str(inspect.signature(function)), reference_docstring(
                    "python/kerykeion/composite_subject/factory.py", name, function.__doc__)]
                for name, function in functions
            },
        }

    result["public/declarations"] = observe(declarations)

    def seams_and_anchors():
        # These are the exact nine inputs formerly executed in the candidate's
        # namespace by test_native_composite_subject. Each child now imports
        # and calls its own complete package, including the utility functions.
        forward = [index * 30.0 for index in range(12)]
        shifted = [(index * 30.0 + 20.0) % 360.0 for index in range(12)]
        reverse = [(-index * 30.0) % 360.0 for index in range(12)]
        values = []
        for second in (forward, shifted, reverse):
            for anchor in ("auto", "ascendant", "midheaven"):
                frame = factory.composite_frame(
                    forward, second, (0.0, 270.0), (second[0], second[9]), anchor)
                placed = factory.place_on_composite_frame(359.0, 1.0, frame[0])
                cusps = factory.composite_house_cusps(forward, second, anchor)
                assert type(frame) is tuple and type(frame[0]) is tuple
                assert type(frame[1]) is list and type(frame[2]) is bool
                assert type(placed) is float and type(cusps) is list
                values.append([frame, placed, cusps])
        return values

    result["public/nine-frame-seams-and-anchors"] = observe(seams_and_anchors)

    def midpoint(anchor):
        first, second = subject("First <&>"), subject("Second <&>")
        owner = cls(first, second, "Manual composite <&>", house_anchor=anchor)
        model = owner.get_midpoint_composite_subject_model()
        assert type(model) is CompositeSubjectModel
        sharing = [
            owner.first_subject is first, owner.second_subject is second,
            model.first_subject is first, model.second_subject is second,
            owner.houses_names_list is first.houses_names_list,
            model.sun is owner.sun, model.moon is owner.moon,
            model.first_house is owner.first_house,
            model.lunar_phase is owner.lunar_phase,
        ]
        assert all(sharing), "canonical composite references changed"
        return {"model": serialized(model), "sharing": sharing,
                "new_points": model.sun is not first.sun and model.sun is not second.sun}

    for anchor in ("auto", "ascendant", "midheaven"):
        result["public/midpoint-serialization/" + anchor] = observe(
            lambda anchor=anchor: midpoint(anchor))

    def mutations():
        first, second = subject("First"), subject("Second")
        owner = cls(first, second)
        before = owner.get_midpoint_composite_subject_model()
        old_sun = before.sun
        old_longitude = old_sun.abs_pos
        first.sun.abs_pos = 315.0
        owner["name"] = "Changed relationship"
        after = owner.get_midpoint_composite_subject_model()
        assert after.first_subject is first and after.second_subject is second
        assert before.sun is old_sun and before.sun.abs_pos == old_longitude
        assert after.sun is owner.sun and after.sun is not old_sun
        return {"before": serialized(before), "after": serialized(after),
                "name": owner["name"], "parent_changed": before.first_subject.sun.abs_pos}

    result["public/point-and-factory-mutation"] = observe(mutations)

    def dunders():
        first, second = subject("First"), subject("Second")
        owner = cls(first, second, "Shared parents", house_anchor="midheaven")
        twin = copy.copy(owner)
        changed_anchor = cls(first, second, "Shared parents", house_anchor="ascendant")
        scalar_hash = hash((first.name, first.julian_day, second.name,
                            second.julian_day, owner.name, owner.house_anchor))
        value = {
            "str": str(owner), "repr": repr(owner),
            "equal": owner == twin, "different_anchor": owner != changed_anchor,
            "nonfactory": owner.__eq__(object()) is NotImplemented,
            "hash_matches_public_scalars": hash(owner) == scalar_hash,
            "copy_hash": hash(owner) == hash(twin),
            "copy_class": type(twin) is cls,
            "copy_parents": twin.first_subject is first and twin.second_subject is second,
            "copy_model": twin.model,
        }
        owner["name"] = "Public item assignment"
        value["item"] = owner["name"]
        value["renamed_unequal"] = owner != twin
        return value

    result["public/dunders"] = observe(dunders)
    result["error/public-item-missing"] = observe(
        lambda: cls(subject("First"), subject("Second"))["missing_field"])

    def davison():
        first, second = subject("First"), subject("Second")
        second.julian_day += 2.0
        second.lng = 14.5
        with subject_provider(SubjectEphe()):
            owner = cls(first, second, "Davison with manual parents")
            model = owner.get_davison_composite_subject_model()
        assert type(model) is CompositeSubjectModel
        assert model.composite_chart_type == "Davison"
        assert model.first_subject is first and model.second_subject is second
        return serialized(model)

    result["public/davison-serialization"] = observe(davison)
    for case, outcome in result.items():
        if case.startswith("public/"):
            assert "value" in outcome, "ordinary public composite fixture failed: " + case
    def longitude_only_parents():
        from kerykeion.schemas.models import KerykeionPointModel

        first, second = subject("Minimal first"), subject("Minimal second")
        keys = ["sun", "moon", "mercury", "venus", "mars", "ascendant",
                "descendant", "medium_coeli", "imum_coeli"]
        keys += [name.lower() for name in first.houses_names_list]
        for parent in (first, second):
            for key in keys:
                original = getattr(parent, key)
                setattr(parent, key, KerykeionPointModel.model_construct(abs_pos=original.abs_pos))
        owner = cls(first, second, "Longitude-only canonical parents")
        model = owner.get_midpoint_composite_subject_model()
        assert model.first_subject is first and model.second_subject is second
        assert not hasattr(first.sun, "name") and not hasattr(first.first_house, "name")
        assert model.sun is owner.sun and model.first_house is owner.first_house
        return {"model": model.model_dump(mode="json"),
                "json": model.model_dump_json(by_alias=True),
                "fields_set": sorted(model.model_fields_set),
                "sun_fields": sorted(model.sun.model_fields_set),
                "parent_fields": sorted(first.sun.model_fields_set)}

    result["public/longitude-only-canonical-parents"] = observe(longitude_only_parents)
    assert "value" in result["public/longitude-only-canonical-parents"]

    def unused_parent_point_metadata_mutation():
        first, second = subject("Motion first"), subject("Motion second")
        owner = cls(first, second)
        before = owner.get_midpoint_composite_subject_model()
        first.sun.speed = -3.25
        first.sun.retrograde = True
        first.sun.declination = 11.5
        second.moon.speed = 0.125
        second.moon.declination = -7.25
        after = owner.get_midpoint_composite_subject_model()
        for key in ("sun", "moon", "mercury", "venus", "mars"):
            assert getattr(after, key).model_dump() == getattr(before, key).model_dump()
        assert after.first_subject is first and after.second_subject is second
        return {"model": serialized(after), "same_geometry": True}

    result["public/unused-point-metadata-mutation"] = observe(unused_parent_point_metadata_mutation)
    assert "value" in result["public/unused-point-metadata-mutation"]

    def computed_output_fields_and_precision():
        first, second = subject("Precision first"), subject("Precision second")
        first.sun.abs_pos = 359.99999999999994
        second.sun.abs_pos = 2.0 ** -44
        first.moon.abs_pos = 29.999999999999996
        second.moon.abs_pos = 30.000000000000004
        owner = cls(first, second, "Typed computed children")
        model = owner.get_midpoint_composite_subject_model()
        point_fields = {"name", "quality", "element", "sign", "sign_num", "position",
            "abs_pos", "emoji", "point_type", "speed", "declination", "magnitude",
            "ecliptic_latitude"}
        for point in (model.sun, model.moon, model.ascendant, model.medium_coeli):
            assert point.model_fields_set == point_fields | {"house"}
            assert type(point.sign_num) is int
            assert type(point.position) is float and type(point.abs_pos) is float
        assert model.first_house.model_fields_set == point_fields
        assert model.lunar_phase.model_fields_set == {"degrees_between_s_m", "moon_phase",
            "moon_emoji", "moon_phase_name", "major_phase", "stage"}
        assert type(model.lunar_phase.degrees_between_s_m) is float
        assert type(model.lunar_phase.moon_phase) is int
        assert model.sun is owner.sun and model.lunar_phase is owner.lunar_phase
        reconstructed = CompositeSubjectModel.model_validate(model.model_dump())
        assert reconstructed == model
        return {"model": serialized(model), "validated_equality": reconstructed == model}

    result["public/computed-output-fields-and-precision"] = observe(computed_output_fields_and_precision)
    assert "value" in result["public/computed-output-fields-and-precision"]

    def repeated_results_are_independently_mutable():
        first, second = subject("Repeated first"), subject("Repeated second")
        owner = cls(first, second, "Repeated midpoint result")
        one = owner.get_midpoint_composite_subject_model()
        two = owner.get_midpoint_composite_subject_model()
        assert one == two
        independent = [one is not two, one.sun is not two.sun,
            one.first_house is not two.first_house,
            one.lunar_phase is not two.lunar_phase]
        assert all(independent)
        old_longitude = one.sun.abs_pos
        two.sun.abs_pos = 123.125
        assert one.sun.abs_pos == old_longitude
        assert one.first_subject is two.first_subject is first
        assert one.second_subject is two.second_subject is second
        return {"first": serialized(one), "second": serialized(two),
                "independent": independent}

    result["public/repeated-output-mutation-isolation"] = observe(repeated_results_are_independently_mutable)
    assert "value" in result["public/repeated-output-mutation-isolation"]

    return result


class CompositeDifferentialTests(unittest.TestCase):
    def test_public_composite_group_matches_source(self):
        differential(self, Path(__file__))


if __name__ == "__main__":
    if "--snapshot" in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            value = snapshot()
        print(json.dumps(value, ensure_ascii=True))
    else:
        unittest.main()
