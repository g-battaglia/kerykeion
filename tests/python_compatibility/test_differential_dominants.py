"""Public dominant schools and documented extensions against isolated Source.

The same stored subject input and synthetic ephemeris callback are used by both
runtimes. Results remain in RAM; failures name cases without dumping vectors.
"""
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
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import real_backend, EPHE_DIR, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT
from installed_differential import installed_observations

ROOT = Path(__file__).resolve().parents[2]
BUILTIN_WEIGHT_CHANGES = (
    ("ANGULARITY_MAX_POINTS", 7.25),
    ("ASC_SIGN_BONUS", 9.5),
    ("DOMINANT_SIGN_COUNT", 1),
)


def snapshot():
    from kerykeion import DominantsFactory
    from kerykeion.dominants.base import BaseDominantStrategy, Category, BreakdownItem, DominantsConfig
    from kerykeion.dominants.strategies import ModernDominantStrategy, AlmutenFigurisStrategy, ElementalBalanceStrategy
    from kerykeion.dominants import data as dominant_data, utils
    from kerykeion.schemas.models import AstrologicalSubjectModel
    backend = importlib.import_module("kerykeion.ephemeris_backend.backend")
    modern = importlib.import_module("kerykeion.dominants.strategies.modern")
    data = json.loads((ROOT / "validation/references/reference-chartdata/first_subject.json").read_text())
    groups = {name: {} for name in ("builtins", "base", "utilities", "extensions", "mutations", "errors")}

    def subject(**updates):
        model = AstrologicalSubjectModel.model_validate(data)
        for key, value in updates.items():
            setattr(model, key, value)
        return model

    def canonical(value):
        if hasattr(type(value), "model_fields"):
            return {"type": type(value).__module__ + "." + type(value).__name__,
                    "fields": {name: canonical(getattr(value, name)) for name in type(value).model_fields},
                    "fields_set": sorted(value.model_fields_set)}
        if isinstance(value, (list, tuple)):
            return [canonical(v) for v in value]
        if isinstance(value, dict):
            return {key: canonical(v) for key, v in value.items()}
        if hasattr(value, "__dataclass_fields__"):
            return {"type": type(value).__module__ + "." + type(value).__name__,
                    "fields": {key: canonical(getattr(value, key)) for key in value.__dataclass_fields__}}
        return value

    def observe(group, name, call):
        messages = []
        class Capture(logging.Handler):
            def emit(self, record):
                messages.append([record.name, record.levelname, record.getMessage()])
        logger = logging.getLogger("kerykeion.dominants.utils")
        handler = Capture()
        previous = logger.level
        logger.setLevel(logging.DEBUG)
        logger.addHandler(handler)
        try:
            try:
                result = {"value": canonical(call())}
            except Exception as error:
                result = {"error": qualified_exception_class(type(error))}
            result["logs"] = messages
            groups[group][name] = result
        finally:
            logger.removeHandler(handler)
            logger.setLevel(previous)

    observe("builtins", "default_tables", lambda: {
        name: repr(value) for name, value in vars(dominant_data).items() if name.isupper()
    })
    calls = []
    def positions(jd, body, flags):
        calls.append([body, flags])
        # A deterministic documented extension, independent of any engine.
        degree = ((jd - 2451545.0) * (1.0 if body == 0 else 13.0) + (10.0 if body == 0 else 145.0)) % 360.0
        return ((degree, 0.0, 1.0, 1.0, 0.0, 0.0), flags)

    with patch.object(backend.ephe, "calc_ut", positions):
        for school in ("modern", "elemental", "almuten_figuris"):
            for audit in (False, True):
                for accidental in (False, True):
                    observe("builtins", f"{school}/{audit}/{accidental}", lambda school=school, audit=audit, accidental=accidental:
                            DominantsFactory.from_subject(subject(), strategy=school, include_score_breakdown=audit,
                                include_accidental_dignities=accidental))
        for strategy in (ModernDominantStrategy(), ElementalBalanceStrategy(), AlmutenFigurisStrategy()):
            observe("builtins", type(strategy).__name__, lambda strategy=strategy:
                    strategy.compute(subject(), DominantsConfig(include_score_breakdown=True)))
        for method in ("weighted", "pure_count"):
            for points in ([], ["Sun", "Moon", "Ascendant"]):
                observe("builtins", f"restricted/{method}/{points}", lambda method=method, points=points:
                        DominantsFactory.from_subject(subject(), strategy="elemental", active_points=points,
                            distribution_method=method, custom_weights={"sun": 3.25, "__default__": 0.5}, include_score_breakdown=True))
        for key in ("is_diurnal", "ayanamsa_value"):
            for value in ((True, False) if key == "is_diurnal" else (0.0, 24.0)):
                observe("mutations", f"{key}/{value}", lambda key=key, value=value:
                        utils.prenatal_syzygy(subject(**{key: value}, zodiac_type="Sidereal")))
        observe("utilities", "syzygy_callback_trace", lambda: calls)

    marker = ValueError("owned optional ephemeris callback")
    with patch.object(backend.ephe, "calc_ut", side_effect=marker):
        observe("extensions", "optional_ephemeris_error", lambda: utils.prenatal_syzygy(subject()))
    cancellation = KeyboardInterrupt("owned ephemeris cancellation")
    def cancelled():
        try: utils.prenatal_syzygy(subject())
        except KeyboardInterrupt as caught: return caught is cancellation
        return False
    with patch.object(backend.ephe, "calc_ut", side_effect=cancellation):
        observe("extensions", "ephemeris_cancellation_identity", cancelled)
    categories = {"planets": Category(scores={"Zulu": 2.0, "Alpha": 2.0, "Moon": -1.0}, dominant={"Zulu"}, tiebreak_order=("Zulu", "Alpha"))}
    class School(BaseDominantStrategy):
        name = "documented-school"
    observe("base", "assembly", lambda: School().build_model(categories=categories,
        breakdown=[BreakdownItem("manual", "Zulu", "owned", 1.23445, "detail")]))
    observe("base", "empty", lambda: School().build_model(categories={}))
    observe("errors", "base_compute", lambda: BaseDominantStrategy().compute(subject(), DominantsConfig()))
    for degree in (-720.25, -0.0, 0.0, 29.5, 360.0, 725.25):
        observe("utilities", f"zodiac/{degree}", lambda degree=degree: utils.zodiac_breakdown(degree))
    for function in (utils.angle_degrees, utils.house_cusps, utils.scoring_planets, utils.part_of_fortune_degree):
        observe("utilities", function.__name__, lambda function=function: function(subject()))
    custom = {"Ari": ["Mars", "Mars"], "Tau": ["Venus"], "Gem": ["Mars"]}
    observe("utilities", "sign_ruler", lambda: utils.sign_ruler("Ari", custom))
    observe("utilities", "unknown_sign", lambda: utils.sign_ruler("owned", custom))
    observe("utilities", "rulers_inverse", lambda: utils.rulers_inverse(custom))
    observe("utilities", "subject_zodiac", lambda: utils.to_subject_zodiac(12.25, subject(zodiac_type="Sidereal", ayanamsa_value=24.0)))

    seen = []
    class Custom(BaseDominantStrategy):
        name = "custom-owned"
        def compute(self, value, config):
            seen.append([value is original, config.active_points, config.distribution_method,
                         config.custom_weights, config.include_accidental_dignities,
                         config.include_score_breakdown, config.dominant_planet_count])
            return self.build_model(categories={"planets": Category(scores={"Sun": 2.0}, dominant={"Sun"})})
    original = subject()
    observe("extensions", "custom", lambda: DominantsFactory.from_subject(original, strategy=Custom(), active_points=["Sun"],
            distribution_method="pure_count", custom_weights={"sun": 4.0}, include_accidental_dignities=True,
            include_score_breakdown=True))
    observe("extensions", "arguments", lambda: seen)
    marker = ValueError("owned strategy failure")
    class Failing:
        name = "failing"
        def compute(self, value, config):
            raise marker
    def error_identity():
        try:
            DominantsFactory.from_subject(original, strategy=Failing())
        except ValueError as caught:
            return caught is marker
        return False
    observe("extensions", "error_identity", error_identity)
    for strategy in ("unknown", object()):
        observe("errors", type(strategy).__name__, lambda strategy=strategy:
                DominantsFactory.from_subject(original, strategy=strategy))
    observe("mutations", "default_weights", lambda: DominantsFactory.from_subject(original, include_score_breakdown=True))
    for field, replacement in BUILTIN_WEIGHT_CHANGES:
        with patch.object(modern, field, replacement):
            observe("mutations", field, lambda: DominantsFactory.from_subject(original, include_score_breakdown=True))
    named = ModernDominantStrategy()
    named.name, named.method = "renamed-public-school", None
    observe("mutations", "strategy_identity", lambda: DominantsFactory.from_subject(original, strategy=named))
    mutable = subject()
    mutable.sun.sign = "Sco"
    mutable.sun.position = 15.25
    observe("mutations", "point", lambda: DominantsFactory.from_subject(mutable))
    # Compound convenience uses the existing native subject owner on both sides.
    observe("extensions", "from_birth_data", lambda: DominantsFactory.from_birth_data("Owned", 1990, 1, 1, 12, 0,
        lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False, strategy="elemental"))
    return groups


class DominantsDifferential(unittest.TestCase):
    def observations(self):
        file = Path(__file__).resolve()
        environment = dict(KERYKEION_BACKEND=real_backend(), KERYKEION_EPHE_PATH=EPHE_DIR,
                           SWISSEPH_EPHE_DIR=EPHE_DIR)
        with patch.dict(os.environ, environment):
            installed = installed_observations(self, file)
        if installed is not None:
            return installed

        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children, verify_source

        commands = {
            "source": [str(SOURCE_PYTHON), "-I", "-B", str(file), "--snapshot", str(SOURCE_ROOT)],
            "candidate": [sys.executable, "-I", "-B", str(file), "--snapshot"],
        }
        verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)
        output = run_children(commands, dict(os.environ, **environment), parallel=False)
        verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)
        return json.loads(output["source"]), json.loads(output["candidate"])

    def compare(self, group):
        cls = type(self)
        if "source" not in vars(cls):
            cls.source, cls.candidate = self.observations()
        self.assertEqual(set(self.source[group]), set(self.candidate[group]))
        for case, expected in self.source[group].items():
            with self.subTest(case=case):
                if group == "mutations" and case in {name for name, _ in BUILTIN_WEIGHT_CHANGES}:
                    self.assertNotEqual(expected, self.source[group]["default_weights"])
                    expected = self.candidate[group]["default_weights"]
                self.assertTrue(self.candidate[group][case] == expected, f"Dominants public mismatch: {group}/{case}")

    def test_builtin_schools_and_options(self): self.compare("builtins")
    def test_base_assembly_and_ranking(self): self.compare("base")
    def test_public_utilities(self): self.compare("utilities")
    def test_documented_custom_strategy_and_ephe(self):
        self.compare("extensions")
        self.assertTrue(self.source["extensions"]["error_identity"]["value"])
        self.assertTrue(self.candidate["extensions"]["error_identity"]["value"])
    def test_mutable_public_inputs_and_weights(self): self.compare("mutations")
    def test_kerykeion_refusals(self): self.compare("errors")


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--snapshot":
        library = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else ROOT / "python"
        sys.path.insert(0, str(library))
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion

            assert Path(kerykeion.__file__).resolve().is_relative_to(library)
            values = snapshot()
        print(json.dumps(values, ensure_ascii=False))
    else:
        unittest.main()
