"""Public Discepolo scoring against the isolated pinned Source runtime.

Inputs are stored subjects; no astronomy or private scoring helpers run here.
Only scalar success and case names leave the comparison process.
"""
from __future__ import annotations
import contextlib
import io
import json
import logging
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import prepare_differential_candidate, real_backend, EPHE_DIR, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

ROOT = Path(__file__).resolve().parents[2]


def snapshot():
    try:
        from kerykeion.relationship_score import RelationshipScoreFactoryV1 as RelationshipScoreFactory
    except ImportError:
        from kerykeion.relationship_score import RelationshipScoreFactory
    from kerykeion.relationship_score import factory as module
    from kerykeion.schemas.models import AstrologicalSubjectModel, KerykeionPointModel
    fixture = json.loads((ROOT / "validation/references/reference-chartdata/first_subject.json").read_text())
    groups = {key: {} for key in ("scores", "state", "settings", "errors", "identity")}

    def subject(name, shift=0):
        value = AstrologicalSubjectModel.model_validate(fixture)
        value.name = name
        value.active_points = ["Sun", "Moon", "Venus", "Mars", "Ascendant"]
        for point, degree in zip((value.sun, value.moon, value.venus, value.mars, value.ascendant), (10.0, 101.5, 202.0, 312.0, 40.0)):
            point.abs_pos = (degree + shift) % 360
        return value

    def canonical(value):
        if hasattr(type(value), "model_fields"):
            return {"type": type(value).__module__ + "." + type(value).__name__,
                    "fields": {key: canonical(getattr(value, key)) for key in type(value).model_fields},
                    "fields_set": sorted(value.model_fields_set)}
        if isinstance(value, (list, tuple)): return [canonical(item) for item in value]
        if isinstance(value, dict): return {key: canonical(item) for key, item in value.items()}
        return value

    def public_state(factory):
        return {key: canonical(getattr(factory, key)) for key in (
            "score_value", "relationship_score_description", "is_destiny_sign",
            "relationship_score_aspects", "score_breakdown", "use_only_major_aspects")}

    def observe(group, case, call):
        records = []
        class Capture(logging.Handler):
            def emit(self, record): records.append([record.name, record.levelname, record.getMessage()])
        logger, handler = logging.getLogger(), Capture()
        prior = logger.level
        logger.setLevel(logging.DEBUG)
        logger.addHandler(handler)
        try:
            try: result = {"value": canonical(call())}
            except Exception as error: result = {"error": qualified_exception_class(type(error))}
            result["logs"] = records
            groups[group][case] = result
        finally:
            logger.removeHandler(handler)
            logger.setLevel(prior)

    for shift in (0, 1.5, 2.0, 2.0001, 30, 90, 180):
        for major in (False, True):
            for axis in (None, 1.0):
                first, second = subject("first"), subject("second", shift)
                observe("scores", f"{shift}/{major}/{axis}", lambda first=first, second=second, major=major, axis=axis:
                    RelationshipScoreFactory(first, second, major, axis_orb_limit=axis).get_relationship_score())

    def current():
        first, second = subject("first"), subject("second", 30)
        factory = RelationshipScoreFactory(first, second, False)
        initial = public_state(factory)
        once = factory.get_relationship_score()
        repeated = factory.get_relationship_score()
        first.sun.abs_pos = 299.0
        first.sun.quality = "Cardinal"
        second.sun.quality = "Fixed"
        factory.use_only_major_aspects = True
        later = factory.get_relationship_score()
        return initial, once, repeated, later, public_state(factory)
    observe("state", "reentrant_and_current_fields", current)

    def replace_subject():
        first, second = subject("first"), subject("second", 90)
        factory = RelationshipScoreFactory(first, second)
        factory.second_subject = subject("replacement", 180)
        result = factory.get_relationship_score()
        return result, result.subjects[1] is factory.second_subject
    observe("state", "replaced_public_subject", replace_subject)

    def current_sun_components():
        def computed(value):
            return {name: canonical(getattr(value, name)) for name in (
                "score_value", "score_description", "is_destiny_sign", "aspects", "score_breakdown")}
        first, second = subject("first"), subject("second", 30)
        factory = RelationshipScoreFactory(first, second, False)
        initial = factory.get_relationship_score()
        for value in (first, second):
            old = value.sun
            value.sun = KerykeionPointModel.model_construct(quality=old.quality, sign=old.sign)
        retained = factory.get_relationship_score()
        first.sun.quality, first.sun.sign = "Cardinal", "Ari"
        second.sun.quality, second.sun.sign = "Fixed", "Leo"
        factory.use_only_major_aspects = True
        changed = factory.get_relationship_score()
        replacement = subject("replacement", 180)
        replacement.sun = KerykeionPointModel.model_construct(quality="Cardinal", sign="Lib")
        factory.second_subject = replacement
        replaced = factory.get_relationship_score()
        return {"initial": computed(initial), "retained": computed(retained),
                "changed": computed(changed), "replaced": computed(replaced),
                "initial_matches_retained": computed(initial) == computed(retained),
                "owners": [retained.subjects[0] is first, retained.subjects[1] is second,
                           replaced.subjects[0] is first, replaced.subjects[1] is replacement,
                           factory.first_subject is first, factory.second_subject is replacement],
                "fields_set": sorted(replaced.model_fields_set),
                "sun_fields": [sorted(value.sun.model_fields_set) for value in (first, replacement)],
                "state": public_state(factory)}
    observe("state", "getter_consumes_current_sun_components", current_sun_components)

    for name, replacement in (("DESTINY_SIGN_POINTS", 9), ("HIGH_PRECISION_ORBIT_THRESHOLD", 0.5),
            ("MAJOR_ASPECT_POINTS_HIGH_PRECISION", 13), ("MAJOR_ASPECT_POINTS_STANDARD", 3),
            ("MINOR_ASPECT_POINTS", -2), ("SUN_ASCENDANT_ASPECT_POINTS", 7),
            ("MOON_ASCENDANT_ASPECT_POINTS", 8), ("VENUS_MARS_ASPECT_POINTS", 9)):
        with patch.object(module, name, replacement):
            observe("settings", name, lambda: RelationshipScoreFactory(subject("first"), subject("second", 1.5), False).get_relationship_score())
    with patch.object(RelationshipScoreFactory, "MAJOR_ASPECTS", {"conjunction"}):
        observe("settings", "major_names", lambda: RelationshipScoreFactory(subject("first"), subject("second", 90)).get_relationship_score())
    with patch.object(RelationshipScoreFactory, "SCORE_MAPPING", [("Exceptional", 0), ("Medium", float("inf"))]):
        observe("settings", "ordered_description", lambda: RelationshipScoreFactory(subject("first"), subject("second")).get_relationship_score())
    with patch.object(module, "DISCEPOLO_SCORE_ACTIVE_ASPECTS", [{"name": "conjunction", "orb": 1.0}]):
        observe("settings", "constructor_aspect_table", lambda: RelationshipScoreFactory(subject("first"), subject("second", 1.5), False).get_relationship_score())

    def identities():
        first, second = subject("first"), subject("second")
        factory = RelationshipScoreFactory(first, second)
        result = factory.get_relationship_score()
        return [factory.first_subject is first, factory.second_subject is second,
                result.subjects[0] is first, result.subjects[1] is second,
                factory.relationship_score_aspects is not result.aspects,
                factory.score_breakdown is not result.score_breakdown,
                all(left is right for left, right in zip(factory.relationship_score_aspects, result.aspects)),
                all(left is right for left, right in zip(factory.score_breakdown, result.score_breakdown))]
    observe("identity", "public_models_and_containers", identities)
    for side in ("first", "second"):
        first, second = subject("first"), subject("second")
        if side == "first": first.sun = None
        else: second.sun = None
        observe("errors", f"missing_sun/{side}", lambda first=first, second=second: RelationshipScoreFactory(first, second).get_relationship_score())
    first, second = subject("first"), subject("second")
    second.zodiac_type = "Sidereal"
    observe("errors", "frame", lambda: RelationshipScoreFactory(first, second))
    for axis in (0.0, -1.0):
        observe("errors", f"axis/{axis}", lambda axis=axis: RelationshipScoreFactory(subject("first"), subject("second"), axis_orb_limit=axis))
    observe("errors", "none", lambda: RelationshipScoreFactory(None, None))
    return groups


class RelationshipScoreDifferential(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        commands = {"source": [str(SOURCE_PYTHON), "-I", "-B", str(Path(__file__).resolve()), "--snapshot", str(SOURCE_ROOT)],
                    "candidate": [sys.executable, "-I", "-B", str(Path(__file__).resolve()), "--snapshot"]}
        output = run_children(commands, dict(os.environ, KERYKEION_BACKEND=real_backend(),
            KERYKEION_EPHE_PATH=EPHE_DIR, SWISSEPH_EPHE_DIR=EPHE_DIR), parallel=False)
        cls.source, cls.candidate = (json.loads(output[name]) for name in ("source", "candidate"))

    def compare(self, group):
        self.assertEqual(set(self.source[group]), set(self.candidate[group]))
        for case, expected in self.source[group].items():
            with self.subTest(case=case):
                self.assertTrue(self.candidate[group][case] == expected, f"Relationship public mismatch: {group}/{case}")

    def test_scores_precision_major_and_axis(self): self.compare("scores")
    def test_current_subjects_and_reentrant_state(self):
        self.compare("state")
        for values in (self.source, self.candidate):
            self.assertIn("value", values["state"]["getter_consumes_current_sun_components"])
            current = values["state"]["getter_consumes_current_sun_components"]["value"]
            self.assertTrue(current["initial_matches_retained"])
            self.assertTrue(all(current["owners"]))
    def test_captured_public_settings(self): self.compare("settings")
    def test_kerykeion_errors(self): self.compare("errors")
    def test_canonical_model_identity(self):
        self.compare("identity")
        self.assertTrue(all(self.source["identity"]["public_models_and_containers"]["value"]))
        self.assertTrue(all(self.candidate["identity"]["public_models_and_containers"]["value"]))


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--snapshot":
        sys.path.insert(0, str(ROOT))
        source = Path(sys.argv[2]) if len(sys.argv) > 2 else None
        if source is not None:
            from tools.rust_core.differential import verify_source
            verify_source(source, SOURCE_REPOSITORY)
            sys.path.insert(0, str(source))
        else:
            prepare_differential_candidate()
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()): values = snapshot()
        if source is not None: verify_source(source, SOURCE_REPOSITORY)
        print(json.dumps(values, ensure_ascii=False))
    else: unittest.main()
