"""Compare Rust model field order with pinned Python declarations.

Common fields must have the same serialization order. Rust-only extensions
follow them. A serde rename or flatten needs an explicit disposition before
declaration order alone can establish the serialized field order. The base
inventory is historical (6.0.3); the optional Discepolo V2 extension is checked
against its own declarations at the current validation pin (6.1.1).
"""

import argparse
import ast
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PIN = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"
DEFAULT_SOURCE = ROOT.parent / "kerykeion"

# Each entry pairs a pinned Python model with its Rust serialization owner.
MAPPING = {
    # Lunar / moon phase (slice 147 closed the three nested models).
    "LunarPhaseModel": ("src/foundation/models.rs", "LunarPhase"),
    "MoonPhaseSunPositionModel": ("src/sky/moon_phase.rs", "MoonPhaseSunPosition"),
    "MoonPhaseSolarEclipseModel": ("src/sky/moon_phase.rs", "MoonPhaseSolarEclipse"),
    "MoonPhaseSunInfoModel": ("src/sky/moon_phase.rs", "MoonPhaseSunInfo"),
    "MoonPhaseZodiacModel": ("src/sky/moon_phase.rs", "MoonPhaseZodiac"),
    "MoonPhaseMoonPositionModel": ("src/sky/moon_phase.rs", "MoonPhaseMoonPosition"),
    "MoonPhaseEventMomentModel": ("src/sky/moon_phase.rs", "MoonPhaseEventMoment"),
    "MoonPhaseMajorPhaseWindowModel": ("src/sky/moon_phase.rs", "MoonPhaseMajorPhaseWindow"),
    "MoonPhaseUpcomingPhasesModel": ("src/sky/moon_phase.rs", "MoonPhaseUpcomingPhases"),
    "MoonPhaseIlluminationDetailsModel": (
        "src/sky/moon_phase.rs",
        "MoonPhaseIlluminationDetails",
    ),
    "MoonPhaseMoonDetailedModel": ("src/sky/moon_phase.rs", "MoonPhaseMoonDetailed"),
    "MoonPhaseViewingEquipmentModel": ("src/sky/moon_phase.rs", "MoonPhaseViewingEquipment"),
    "MoonPhaseViewingConditionsModel": (
        "src/sky/moon_phase.rs",
        "MoonPhaseViewingConditions",
    ),
    "MoonPhaseVisibilityModel": ("src/sky/moon_phase.rs", "MoonPhaseVisibility"),
    "MoonPhaseOptimalViewingPeriodModel": (
        "src/sky/moon_phase.rs",
        "MoonPhaseOptimalViewingPeriod",
    ),
    "MoonPhaseEventsModel": ("src/sky/moon_phase.rs", "MoonPhaseEvents"),
    "MoonPhaseEclipseModel": ("src/sky/moon_phase.rs", "MoonPhaseLunarEclipse"),
    "MoonPhaseMoonSummaryModel": ("src/sky/moon_phase.rs", "MoonPhaseMoonSummary"),
    "MoonPhaseLocationModel": ("src/sky/moon_phase.rs", "MoonPhaseLocation"),
    "MoonPhaseOverviewModel": ("src/sky/moon_phase.rs", "MoonPhaseOverview"),
    # Sun / planetary hours / void of course.
    "SunTimesModel": ("src/sky/sun_times.rs", "SunTimes"),
    "PlanetaryHourModel": ("src/sky/planetary_hours.rs", "PlanetaryHour"),
    "PlanetaryHoursModel": ("src/sky/planetary_hours.rs", "PlanetaryHours"),
    "VoidOfCourseAspectModel": ("src/sky/void_of_course.rs", "VocAspectEvent"),
    "VoidOfCourseMoonModel": ("src/sky/void_of_course.rs", "VoidOfCourseState"),
    "VoidOfCourseWindowModel": ("src/sky/void_of_course.rs", "VoidWindow"),
    "VoidOfCourseWindowsCollectionModel": ("src/sky/void_of_course.rs", "VoidWindows"),
    # Aspects / signs.
    "AspectModel": ("src/analysis/aspects.rs", "Aspect"),
    "ZodiacSignModel": ("src/foundation/enums.rs", "ZodiacSign"),
    # Relationship scores.
    "RelationshipScoreAspectModel": ("src/analysis/relationship.rs", "RelationshipScoreAspect"),
    "ScoreBreakdownItemModel": ("src/analysis/relationship.rs", "ScoreBreakdownItem"),
    "RelationshipScoreModel": ("src/analysis/relationship.rs", "RelationshipScore"),
    # Transits.
    "TransitMomentModel": ("src/techniques/transits.rs", "TransitMoment"),
    "SingleChartAspectsModel": ("src/analysis/aspects.rs", "SingleChartAspects"),
    "DualChartAspectsModel": ("src/analysis/aspects.rs", "DualChartAspects"),
    "TransitsTimeRangeModel": ("src/techniques/transits.rs", "TransitsRange"),
    "TransitEventModel": ("src/techniques/transits.rs", "TransitEvent"),
    "TransitEventsTimeRangeModel": ("src/techniques/transits.rs", "TransitEventsRange"),
    # Chart data.
    "PointInHouseModel": ("src/analysis/house_comparison.rs", "PointInHouse"),
    "HouseComparisonModel": ("src/analysis/house_comparison.rs", "HouseComparison"),
    "ElementDistributionModel": ("src/subjects/chart_data.rs", "ElementDistribution"),
    "QualityDistributionModel": ("src/subjects/chart_data.rs", "QualityDistribution"),
    "AngularityModel": ("src/subjects/chart_data.rs", "Angularity"),
    "StelliumModel": ("src/subjects/chart_data.rs", "Stellium"),
    "SingleChartDataModel": ("src/subjects/chart_data.rs", "SingleChartData"),
    "DualChartDataModel": ("src/subjects/chart_data.rs", "DualChartData"),
    # Phenomena / dominants.
    "SolarPhaseThresholdsModel": ("src/sky/phenomena.rs", "SolarPhaseThresholds"),
    "PlanetaryPhenomenaModel": ("src/sky/phenomena.rs", "PlanetaryPhenomenon"),
    "PlanetaryPhenomenaCollectionModel": (
        "src/sky/phenomena.rs",
        "PlanetaryPhenomenaCollection",
    ),
    "DominantScoreModel": ("src/analysis/dominants.rs", "DominantScore"),
    "DominantBreakdownItemModel": ("src/analysis/dominants.rs", "DominantBreakdownItem"),
    "DominantsModel": ("src/analysis/dominants.rs", "Dominants"),
    # Techniques.
    "TriplicityLordsModel": ("src/analysis/dignities.rs", "TriplicityLords"),
    "ZRPeriodModel": ("src/techniques/zodiacal_releasing.rs", "ZodiacalPeriod"),
    "ZodiacalReleasingModel": ("src/techniques/zodiacal_releasing.rs", "ZodiacalReleasing"),
    "ProfectionYearModel": ("src/techniques/profections.rs", "ProfectionYear"),
    "ProfectionsModel": ("src/techniques/profections.rs", "Profections"),
    "FirdariaSubPeriodModel": ("src/techniques/firdaria.rs", "FirdariaSubPeriod"),
    "FirdariaPeriodModel": ("src/techniques/firdaria.rs", "FirdariaPeriod"),
    "FirdariaModel": ("src/techniques/firdaria.rs", "Firdaria"),
    "MutualReceptionModel": ("src/analysis/receptions.rs", "MutualReception"),
    "MutualReceptionsModel": ("src/analysis/receptions.rs", "MutualReceptions"),
    "HorarySignificatorModel": ("src/analysis/horary.rs", "HorarySignificator"),
    "HoraryConsiderationModel": ("src/analysis/horary.rs", "HoraryConsideration"),
    "HoraryIndicatorsModel": ("src/analysis/horary.rs", "HoraryIndicators"),
    # Settings / template.
    "KerykeionSettingsCelestialPointModel": (
        "src/configuration/chart_settings.rs",
        "CelestialPointSetting",
    ),
    "KerykeionLanguageCelestialPointModel": (
        "src/configuration/chart_settings.rs",
        "LanguageCelestialPoints",
    ),
    "KerykeionLanguageModel": ("src/configuration/chart_settings.rs", "KerykeionLanguage"),
    "KerykeionSettingsModel": ("src/configuration/chart_settings.rs", "KerykeionSettings"),
    "ChartTemplateModel": ("src/configuration/chart_settings.rs", "ChartTemplate"),
}

# Reviewed field renames: (rust file, rust struct, rust field) -> pin key.
# `type` is a Rust keyword, so the eclipse structs spell the field
# `eclipse_type` while serializing the pinned `type` key in place.
KNOWN_RENAMES = {
    ("src/sky/moon_phase.rs", "MoonPhaseSolarEclipse", "eclipse_type"): "type",
    ("src/sky/moon_phase.rs", "MoonPhaseLunarEclipse", "eclipse_type"): "type",
    ("src/configuration/chart_settings.rs", "KerykeionLanguage", "type_"): "type",
}

# Deliberately unmapped (documented adaptations, not gaps to fix here):
# - SubscriptableBaseModel: no Rust analogue (typed fields + serde_json::Value).
# - ActiveAspect (TypedDict): aspects::ActiveAspectConfig.
# - KerykeionPointModel / NutationObliquityModel / EphemerisWarningModel /
#   PolarHouseFallbackModel / AstrologicalSubjectModel / CompositeSubjectModel /
#   PlanetReturnModel: dedicated return model (plus AstrologicalBaseModel, which is
#   flattened into each subject struct).
# - EphemerisDictModel: ephemeris::EphemerisData shape adaptation (rows keyed
#   by instant, not the pydantic dict wrapper).


def pin_source(source: Path, relpath: str, *, commit: str = PIN) -> str:
    """Read a declaration from the named revision, never the working tree."""
    out = subprocess.run(
        ["git", "-C", source, "show", f"{commit}:kerykeion/{relpath}"],
        capture_output=True,
        text=True,
        check=True,
    )
    return out.stdout


def pin_fields(tree: ast.Module) -> dict[str, list[str]]:
    result: dict[str, list[str]] = {}
    for node in tree.body:
        if not isinstance(node, ast.ClassDef):
            continue
        fields: list[str] = []
        for stmt in node.body:
            if isinstance(stmt, ast.AnnAssign) and isinstance(stmt.target, ast.Name):
                fields.append(stmt.target.id)
        result[node.name] = fields
    return result


def struct_body(src: str, name: str) -> str:
    """Isolate the fields of one named declaration by matching braces."""
    m = re.search(r"pub struct " + re.escape(name) + r"\b[^{]*\{", src)
    if not m:
        raise KeyError(f"struct {name} not found")
    i = m.end() - 1
    depth = 0
    j = i
    while True:
        c = src[j]
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                break
        j += 1
    return src[i + 1 : j]


def rust_struct(src: str, name: str) -> tuple[list[str], list[str]]:
    """Return fields and serde attributes for one public Rust struct."""
    body = struct_body(src, name)
    fields: list[str] = []
    attrs: list[str] = []
    pending_attr: str | None = None
    for line in body.splitlines():
        s = line.strip()
        if s.startswith("#[serde("):
            pending_attr = s
            inner = s[len("#[serde(") : -len(")]")]
            attrs.append(inner)
        elif s.startswith("pub "):
            if pending_attr is not None and (
                "flatten" in pending_attr or re.search(r"(?<![\w_])rename(?![\w_])", pending_attr)
            ):
                fields.append("!!ATTR!!" + s.split(":")[0].replace("pub ", "").strip())
            else:
                fields.append(s.split(":")[0].replace("pub ", "").strip())
            pending_attr = None
        elif s.startswith("#["):
            pending_attr = None
    return fields, attrs


def score_fields(base: str, details: str, models: str) -> list[str]:
    """Expand the reviewed optional V2 tail, rejecting a nested or renamed payload."""
    fields, _ = rust_struct(base, "RelationshipScore")
    body = struct_body(base, "RelationshipScore")
    # Require the actual optional carrier, not just a field whose name is v2.
    # Other unreviewed attributes remain flagged for the common check below.
    carrier = (
        r'(?m)^[ \t]*#\[serde\(flatten,\s*deserialize_with\s*=\s*"v2::deserialize_details"\)\]'
        r"\s*pub v2:\s*Option<v2::ScoreV2Details>,"
    )
    if fields[-1:] != ["!!ATTR!!v2"] or not re.search(carrier, body):
        raise ValueError("expected an optional flattened ScoreV2Details after the V1 fields")

    # The Python subclass declares only the suffix. Validate its two nested
    # models independently; neither contributes keys to the outer object.
    tree = ast.parse(models)
    subclasses = [
        node
        for node in tree.body
        if isinstance(node, ast.ClassDef) and node.name == "RelationshipScoreV2Model"
    ]
    parents = [ast.unparse(parent) for node in subclasses for parent in node.bases]
    if len(subclasses) != 1 or parents != ["RelationshipScoreModel"]:
        raise ValueError("RelationshipScoreV2Model must inherit the V1 prefix")
    expected = pin_fields(tree)
    for rust, python in (
        ("ScoreContactV2", "ScoreContactV2Model"),
        ("ScoreMetadataV2", "ScoreMetadataV2Model"),
        ("ScoreV2Details", "RelationshipScoreV2Model"),
    ):
        actual, _ = rust_struct(details, rust)
        if not actual or actual != expected[python]:
            raise ValueError(f"{rust} field mismatch: expected {expected[python]}, got {actual}")
    return fields[:-1] + expected["RelationshipScoreV2Model"]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--source", type=Path, default=DEFAULT_SOURCE)
    args = ap.parse_args()

    pin_models = pin_fields(ast.parse(pin_source(args.source, "schemas/models.py")))
    pin_settings = pin_fields(ast.parse(pin_source(args.source, "schemas/settings_models.py")))
    pin_template = pin_fields(ast.parse(pin_source(args.source, "schemas/chart_template_model.py")))
    score_pin = json.loads((ROOT / "validation/source/source-pin.json").read_bytes())
    print(f"Base inventory: {PIN}; V2 extension: {score_pin['commit']}")
    score_models = pin_source(
        args.source, "relationship_score/v2/models.py", commit=score_pin["commit"]
    )
    pin_all = {**pin_models, **pin_settings, **pin_template}

    failures: list[str] = []
    checked = 0
    for pin_class, (rel, struct) in sorted(MAPPING.items()):
        if pin_class not in pin_all:
            failures.append(f"{pin_class}: not found at pin")
            continue
        want = pin_all[pin_class]
        try:
            src = (ROOT / rel).read_text()
            if struct == "RelationshipScore":
                details = (ROOT / "src/analysis/relationship/v2/models.rs").read_text()
                got = score_fields(src, details, score_models)
            else:
                got, _ = rust_struct(src, struct)
        except (KeyError, ValueError) as exc:
            failures.append(f"{pin_class}: {exc}")
            continue
        checked += 1
        flagged = [f for f in got if f.startswith("!!ATTR!!")]
        keys: list[str] = []
        for f in got:
            if f.startswith("!!ATTR!!"):
                field = f[len("!!ATTR!!") :]
                pin_key = KNOWN_RENAMES.get((rel, struct, field))
                if pin_key is None:
                    failures.append(
                        f"{pin_class} -> {struct}: unreviewed flatten/rename on "
                        f"{field}; add a disposition or fix"
                    )
                    keys = []
                    break
                keys.append(pin_key)
            else:
                keys.append(f)
        if not keys and flagged:
            continue
        shared = [f for f in keys if f in want]
        if shared != [f for f in want if f in shared]:
            failures.append(
                f"{pin_class} -> {struct}: ORDER MISMATCH\n"
                f"  pin:  {want}\n  rust: {got}"
            )
            continue
        missing = [f for f in want if f not in keys]
        extra = [f for f in keys if f not in want]
        if missing:
            failures.append(
                f"{pin_class} -> {struct}: missing fields {missing} (rust: {got})"
            )
            continue
        # Rust-only extensions must trail every pinned field.
        if extra and keys != want + extra:
            failures.append(
                f"{pin_class} -> {struct}: non-trailing extension {extra} (rust: {got})"
            )
            continue
        tail = f" + trailing {extra}" if extra else ""
        print(f"OK {pin_class} -> {struct} ({len(want)} fields{tail})")

    print(f"checked: {checked}/{len(MAPPING)}")
    if failures:
        print("FAILURES:")
        for f in failures:
            print("  " + f)
        return 1
    print("Model field order OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
