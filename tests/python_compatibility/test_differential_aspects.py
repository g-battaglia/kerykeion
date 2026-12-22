"""Public aspect outputs, logs, settings and ephemeris seam against pinned Source."""
from __future__ import annotations
import contextlib
import importlib
import io
import json
import logging
import os
from pathlib import Path
import sys
import unittest
import warnings
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import prepare_differential_candidate, real_backend, EPHE_DIR, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

ROOT = Path(__file__).resolve().parents[2]


def snapshot():
    from kerykeion.aspects import AspectsFactory
    from kerykeion.aspects import factory, utils, orb_utils
    from kerykeion.ephemeris_backend import backend
    from kerykeion.schemas.models import AstrologicalSubjectModel, CompositeSubjectModel, KerykeionPointModel, PlanetReturnModel
    from kerykeion.utilities.core import find_common_active_points, require_same_frame
    fixture = json.loads((ROOT / "validation/references/reference-chartdata/first_subject.json").read_text())
    groups = {key: {} for key in ("longitudinal", "declination", "utilities", "orbs", "settings", "errors", "aliases", "identity", "callbacks", "frames")}

    def subject(name="first", shift=0.0):
        value = AstrologicalSubjectModel.model_validate(fixture)
        value.name = name
        value.active_points = ["Moon", "Sun", "Venus", "Mars", "Ascendant", "Descendant"]
        for field, position, speed, declination in (("sun", 10.0, 1.0, 2.0), ("moon", 70.1, 12.0, -2.0), ("venus", 101.0, -1.0, 2.7), ("mars", 189.0, 0.5, -2.7), ("ascendant", 40.0, 350.0, 0.0), ("descendant", 220.0, 350.0, 0.0)):
            point = getattr(value, field)
            point.abs_pos = (position + shift) % 360
            point.speed, point.declination = speed, declination
        return value

    def canonical(value):
        if hasattr(type(value), "model_fields"):
            return {"type": type(value).__module__ + "." + type(value).__name__, "fields": {key: canonical(getattr(value, key)) for key in type(value).model_fields}, "fields_set": sorted(value.model_fields_set)}
        if isinstance(value, (list, tuple)): return [canonical(item) for item in value]
        if isinstance(value, dict): return {key: canonical(item) for key, item in value.items()}
        if isinstance(value, (set, frozenset)): return sorted(canonical(item) for item in value)
        return value

    def observe(group, case, call):
        records = []
        class Capture(logging.Handler):
            def emit(self, record): records.append([record.name, record.levelname, record.getMessage()])
        logger, handler = logging.getLogger(), Capture()
        prior = logger.level
        logger.setLevel(logging.DEBUG)
        logger.addHandler(handler)
        try:
            with warnings.catch_warnings(record=True) as emitted:
                warnings.simplefilter("always")
                try: result = {"value": canonical(call())}
                except Exception as error: result = {"error": qualified_exception_class(type(error))}
            result["logs"] = records
            result["warnings"] = [[type(item.message).__name__, str(item.message)] for item in emitted]
            groups[group][case] = result
        finally:
            logger.removeHandler(handler)
            logger.setLevel(prior)

    active = [{"name": "conjunction", "orb": 10.0}, {"name": "square", "orb": 4.0}, {"name": "opposition", "orb": 9.0}]
    for dual in (False, True):
        for wanted in (None, [], ["Moon", "Sun", "Moon"], ["Ascendant", "Descendant", "Venus"]):
            for axis in (None, 2.0):
                first, second = subject(), subject("second", 1.5)
                operation = AspectsFactory.dual_chart_aspects if dual else AspectsFactory.single_chart_aspects
                args = (first, second) if dual else (first,)
                observe("longitudinal", f"{dual}/{wanted}/{axis}", lambda operation=operation, args=args, wanted=wanted, axis=axis: operation(*args, active_points=wanted, active_aspects=active, axis_orb_limit=axis))
    for fixed_one in (False, True):
        for fixed_two in (False, True):
            observe("longitudinal", f"fixed/{fixed_one}/{fixed_two}", lambda one=fixed_one, two=fixed_two: AspectsFactory.dual_chart_aspects(subject(), subject("second", 30), first_subject_is_fixed=one, second_subject_is_fixed=two))
    for strategy in ("max_explicit", "min_explicit", "sum", "none"):
        observe("longitudinal", strategy, lambda strategy=strategy: AspectsFactory.single_chart_aspects(subject(), point_orb_adjustments={"Sun": {"*": 1.5, "square": -0.5}, "Moon": -2.0}, point_orb_adjustment_strategy=strategy))
    for model in (CompositeSubjectModel, PlanetReturnModel):
        fields = subject().model_dump()
        if model is CompositeSubjectModel: fields.update(first_subject=subject(), second_subject=subject("second"), composite_chart_type="Midpoint")
        else: fields["return_type"] = "Solar"
        first = model.model_validate(fields)
        observe("longitudinal", model.__name__, lambda first=first: AspectsFactory.single_chart_aspects(first))
    for dual in (False, True):
        for orb in (0.0, 0.7, 1.0):
            for wanted in (None, [], ["Sun", "Moon", "Mars"]):
                operation = AspectsFactory.dual_chart_declination_aspects if dual else AspectsFactory.single_chart_declination_aspects
                args = (subject(), subject("second")) if dual else (subject(),)
                observe("declination", f"{dual}/{orb}/{wanted}", lambda operation=operation, args=args, wanted=wanted, orb=orb: operation(*args, active_points=wanted, orb=orb))
    def star_case(dual=False, declination=False):
        first, second = subject(), subject("second", 25)
        star = first.sun.model_copy(update={"name": "Sirius", "abs_pos": 10.1, "speed": 0.0, "declination": -2.0})
        first.fixed_stars = [star, star.model_copy(update={"abs_pos": 11.0})]
        second.fixed_stars = [star.model_copy(update={"name": "Rigel", "abs_pos": 190.0})]
        method = (AspectsFactory.dual_chart_declination_aspects if dual else AspectsFactory.single_chart_declination_aspects) if declination else (AspectsFactory.dual_chart_aspects if dual else AspectsFactory.single_chart_aspects)
        return method(*(first, second) if dual else (first,), active_points=["Sun"])
    for dual in (False, True):
        for declination in (False, True): observe("longitudinal" if not declination else "declination", f"stars/{dual}", lambda dual=dual, declination=declination: star_case(dual, declination))
    for one, two in ((0.0, 0.0), (359.0, 1.0), (10.0, 190.0), (0.0, 61.0)):
        for extra in (0.0, -2.0, {"conjunction": 1.5, "sextile": 2.0}):
            observe("utilities", f"hit/{one}/{two}/{extra}", lambda one=one, two=two, extra=extra: utils.get_aspect_from_two_points([{"name": "conjunction", "degree": 0, "orb": 6.0}, {"name": "sextile", "degree": 60, "orb": 2.0}], one, two, extra))
    for first, second, aspect, speed_one, speed_two in ((0.0, 60.1, 60.0, 1.0, 0.0), (0.0, 59.9, 60.0, 1.0, 0.0), (359.0, 1.0, 0.0, -0.5, 12.0), (0.0, 180.0, 180.0, 0.0, 0.0)):
        observe("utilities", f"movement/{first}/{second}/{speed_one}", lambda first=first, second=second, aspect=aspect, speed_one=speed_one, speed_two=speed_two: utils.calculate_aspect_movement(first, second, aspect, speed_one, speed_two))
    observe("utilities", "id", lambda: utils.planet_id_decoder([{"name": "Sun", "id": 73}], "Sun"))
    observe("utilities", "missing_id", lambda: utils.planet_id_decoder([], "owned"))
    for table in (None, {}, {"Sun": 1, "Moon": -2}, {"Sun": 1.5, "Moon": -2.0}, {"Sun": {"*": 1.5, "conjunction": -2.0}, "Moon": {"square": 2.0}}):
        for strategy in ("max_explicit", "min_explicit", "sum", "none"):
            observe("orbs", f"{table}/{strategy}", lambda table=table, strategy=strategy: [orb_utils.has_aspect_keyed_adjustments(table), orb_utils.resolve_pair_orb_adjustment("Sun", "Moon", table, strategy), orb_utils.resolve_pair_orb_adjustments_for_aspects("Sun", "Moon", table, strategy, ["conjunction", "square", "conjunction"]), orb_utils.resolve_pair_orb_adjustments_for_aspects("Sun", "Moon", table, strategy, [])])
    for entry in (None, 1, 1.5, {"*": -2.0, "square": 3.0}, {}):
        for name in (None, "square", "trine"): observe("orbs", f"lookup/{entry}/{name}", lambda entry=entry, name=name: orb_utils.lookup_point_adjustment(entry, name))
    for table in ({"Sun": {"owned": 1.0}}, {"Sun": True}, {"Sun": "bad"}, {1: 1.0}, {"Sun": {1: 1.0}}):
        observe("errors", f"table/{table}", lambda table=table: orb_utils.validate_point_orb_adjustments(table))
    def number_types():
        result=[]
        for strategy in ("max_explicit", "min_explicit", "sum", "none"):
            for table in ({"Sun":1,"Moon":2},{"Sun":0,"Moon":2},{"Sun":1.0,"Moon":2}):
                value=orb_utils.resolve_pair_orb_adjustment("Sun","Moon",table,strategy)
                result.append([strategy,type(value).__name__,value])
        return result
    observe("orbs","ordinary_number_types",number_types)
    for strategy in ("bad", "SUM"):
        observe("errors", f"strategy/{strategy}", lambda strategy=strategy: orb_utils.resolve_pair_orb_adjustment("Sun", "Moon", None, strategy))
    for axis in (0.0, -1.0): observe("errors", f"axis/{axis}", lambda axis=axis: AspectsFactory.single_chart_aspects(subject(), axis_orb_limit=axis))
    observe("errors", "declination_orb", lambda: AspectsFactory.single_chart_declination_aspects(subject(), orb=-1.0))
    for one,two,aspect in ((400, 0, 60), (400.0, 0.0, 60.0), (0.0, 10.0, -60)):
        observe("errors",f"movement/{one}/{two}/{aspect}", lambda one=one,two=two,aspect=aspect:utils.calculate_aspect_movement(one,two,aspect,1.0,0.0))
    observe("errors", "missing_speed", lambda: utils.calculate_aspect_movement(0.0, 60.0, 60.0, None, 1.0))
    with patch.object(factory, "DEFAULT_ACTIVE_ASPECTS", [{"name": "square", "orb": 180.0}, {"name": "parallel", "orb": 1.0}, {"name": "owned", "orb": 1.0}]):
        observe("settings", "default_aspects", lambda: AspectsFactory.single_chart_aspects(subject()))
    with patch.object(factory, "AXES_LIST", []):
        observe("settings", "axes", lambda: AspectsFactory.dual_chart_aspects(subject(), subject("second"), axis_orb_limit=0.1))
    for name in ("GEOMETRIC_OPPOSITE_PAIRS", "MEAN_TRUE_NODE_ARTIFACT_PAIRS", "SINGLE_CHART_ARTIFACT_PAIRS"):
        observe("settings", name, lambda name=name: sorted(sorted(pair) for pair in getattr(factory, name)))
    for dual in (False, True):
        method = AspectsFactory.synastry_aspects if dual else AspectsFactory.natal_aspects
        args = (subject(), subject("second")) if dual else (subject(),)
        observe("aliases", str(dual), lambda method=method, args=args: method(*args, active_points=["Sun", "Moon"]))
    def identities():
        first, second = subject(), subject("second")
        single = AspectsFactory.single_chart_aspects(first)
        dual = AspectsFactory.dual_chart_aspects(first, second)
        points = utils.get_active_points_list(first, ["Moon", "Sun", "Sun"])
        return [single.subject is first, dual.first_subject is first, dual.second_subject is second, points[0] is first.sun, points[1] is first.moon]
    observe("identity", "original_models", identities)
    observe("frames", "intersection", lambda: find_common_active_points(["Moon", "Sun", "Moon"], ["Sun", "Moon"]))
    for mismatch in ("zodiac_type", "perspective_type", None):
        one, two = subject(), subject("second")
        if mismatch: setattr(two, mismatch, "Sidereal" if mismatch == "zodiac_type" else "Heliocentric")
        observe("frames", str(mismatch), lambda one=one, two=two: require_same_frame(one, two))
    class Synthetic:
        def difdeg2n(self, first, second): return (first-second+180.0) % 360.0-180.0
    with patch.object(backend, "ephe", Synthetic()):
        importlib.reload(utils)
        observe("callbacks", "geometry", lambda: AspectsFactory.single_chart_aspects(subject()))
        observe("callbacks", "movement", lambda: utils.calculate_aspect_movement(0.0, 60.1, 60.0, 1.0, 0.0))
    importlib.reload(utils)
    def consumed_components_and_mutation():
        first = subject()
        for name in ("sun", "moon", "venus", "mars", "ascendant", "descendant"):
            point = getattr(first, name)
            setattr(first, name, KerykeionPointModel.model_construct(
                name=point.name, abs_pos=point.abs_pos, speed=point.speed,
                declination=point.declination))
        first.fixed_stars = [KerykeionPointModel.model_construct(
            name="Sirius", abs_pos=10.125, speed=0.0, declination=-2.0)]
        before = AspectsFactory.single_chart_aspects(first)
        before_declination = AspectsFactory.single_chart_declination_aspects(first)
        first.sun.abs_pos = 12.25
        first.sun.speed = -1.0
        first.fixed_stars[0].abs_pos = 11.25
        after = AspectsFactory.single_chart_aspects(first)
        assert before.subject is after.subject is first
        assert before.subject.sun is first.sun
        return {"before": before.aspects, "after": after.aspects,
                "declination": before_declination,
                "point_fields": sorted(first.sun.model_fields_set),
                "identity": [before.subject is first, after.subject is first]}
    observe("identity", "consumed_components_and_mutation", consumed_components_and_mutation)
    assert "value" in groups["identity"]["consumed_components_and_mutation"]

    changed = [dict(row, id=row["id"] + 1000)
               for row in reversed(factory.DEFAULT_CELESTIAL_POINTS_SETTINGS)]
    with patch.object(factory, "DEFAULT_CELESTIAL_POINTS_SETTINGS", changed):
        observe("settings", "celestial_order_and_ids", lambda:
            AspectsFactory.single_chart_aspects(subject()))
    assert "value" in groups["settings"]["celestial_order_and_ids"]

    class FailedGeometry:
        def difdeg2n(self, first, second): raise geometry_error
    geometry_error = RuntimeError("original aspect geometry failure")
    def geometry_failure_identity():
        try:
            AspectsFactory.single_chart_aspects(subject())
        except RuntimeError as error:
            assert error is geometry_error
            return [type(error).__name__, str(error), error is geometry_error]
        raise AssertionError("the supplied geometry failure must propagate")
    with patch.object(backend, "ephe", FailedGeometry()):
        importlib.reload(utils)
        observe("callbacks", "original_geometry_failure", geometry_failure_identity)
    importlib.reload(utils)
    assert "value" in groups["callbacks"]["original_geometry_failure"]
    return groups


class AspectsDifferential(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        from installed_differential import installed_observations
        from tools.rust_core.differential import run_children
        probe = cls("test_utilities")
        installed = installed_observations(probe, Path(__file__).resolve())
        if installed is not None:
            cls.source, cls.candidate = installed
            return
        commands = {"source": [str(SOURCE_PYTHON), "-I", "-B", str(Path(__file__).resolve()), "--snapshot", str(SOURCE_ROOT)], "candidate": [sys.executable, "-I", "-B", str(Path(__file__).resolve()), "--snapshot"]}
        output = run_children(commands, dict(os.environ, KERYKEION_BACKEND=real_backend(), KERYKEION_EPHE_PATH=EPHE_DIR, SWISSEPH_EPHE_DIR=EPHE_DIR), parallel=False)
        cls.source, cls.candidate = (json.loads(output[name]) for name in ("source", "candidate"))

    def compare(self, group):
        self.assertEqual(set(self.source[group]), set(self.candidate[group]))
        for case, expected in self.source[group].items():
            with self.subTest(case=case): self.assertTrue(self.candidate[group][case] == expected, f"Aspects public mismatch: {group}/{case}")

    def test_longitudinal(self): self.compare("longitudinal")
    def test_declination(self): self.compare("declination")
    def test_utilities(self): self.compare("utilities")
    def test_orb_tables_and_strategies(self): self.compare("orbs")
    def test_public_settings(self): self.compare("settings")
    def test_kerykeion_errors_and_warnings(self): self.compare("errors")
    def test_deprecated_public_aliases(self): self.compare("aliases")
    def test_original_public_models(self):
        self.compare("identity")
        self.assertTrue(all(self.source["identity"]["original_models"]["value"]))
        self.assertTrue(all(self.candidate["identity"]["original_models"]["value"]))
    def test_ephe_capture_seam(self): self.compare("callbacks")
    def test_common_points_and_reference_frames(self): self.compare("frames")


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--snapshot":
        sys.path.insert(0, str(ROOT))
        source = Path(sys.argv[2]) if len(sys.argv) > 2 else None
        installed = os.environ.get("KERYKEION_TEST_INSTALLED_PREFIX")
        if source is not None and not (installed and source.is_relative_to(Path(installed))):
            from tools.rust_core.differential import verify_source
            verify_source(source, SOURCE_REPOSITORY)
            sys.path.insert(0, str(source))
            verify = True
        elif source is None:
            prepare_differential_candidate()
            verify = False
        else:
            verify = False
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()): values = snapshot()
        if verify: verify_source(source, SOURCE_REPOSITORY)
        print(json.dumps(values, ensure_ascii=False))
    else: unittest.main()
