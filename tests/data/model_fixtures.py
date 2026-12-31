"""Select immutable fixture variants by the actual ephemeris model.

The legacy files remain authoritative for the legacy engine. Native v4 gets
explicit, hash-listed overlays; a missing variant fails instead of quietly
comparing incompatible scientific models or weakening a tolerance.
"""

from __future__ import annotations

from copy import deepcopy
from functools import lru_cache
import hashlib
import json
import tarfile
import tempfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
MODEL = "libephemeris-4.0.0b1"
ROTATION_MODEL = "libephemeris-4.2.0"
ROTATION_QUALIFICATION_SHA256 = "7492b60dd0e1fc16292ee76f4296d73d76974ae5c67f669795eb582523cb0880"
QUALIFIED_VERSIONS = frozenset({"4.0.0b2", "4.0.0b3", "4.0.0b4", "4.0.0", "4.1.0"})
MODEL_ROOT = ROOT / "tests/data/model_baselines" / MODEL


def active_model(backend: str | None = None, version: str | None = None) -> str | None:
    """Select the explicitly qualified model for the current backend."""
    if backend is None:
        from kerykeion.ephemeris_backend import BACKEND_NAME

        backend = BACKEND_NAME
    if backend != "libephemeris":
        return None
    if version is None:
        from kerykeion.ephemeris_backend import ephe

        version = str(ephe.__version__)
    if version.startswith("3."):
        return None
    if version == "4.0.0b1":
        return MODEL
    # Exact versions only. Both must reproduce the archived model via the
    # check-only generator; the original producer and its digests stay frozen.
    if version in {"4.2.0", "5.1.0"}:
        rotation_root()
        return ROTATION_MODEL
    if version in QUALIFIED_VERSIONS:
        return patch_qualification(version)["model"]
    raise AssertionError(
        f"No qualified model fixtures for libephemeris {version}; do not reuse another model's references"
    )


def file_sha256(path: Path) -> str:
    """Fingerprint a reference file without materializing its complete contents."""
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


@lru_cache(maxsize=1024)
def _verified_digest(path: Path, expected: str, size: int, modified_ns: int) -> None:
    # Stat fields invalidate memoization when a file changes during a test run.
    """Check a file digest before allowing cached reference reuse."""
    assert file_sha256(path) == expected, f"Frozen model reference changed: {path}"


def verify_file(path: Path, expected: str) -> Path:
    """Reject a reference whose bytes differ from the frozen manifest."""
    assert path.is_file(), f"Missing model reference: {path}"
    stat = path.stat()
    _verified_digest(path, expected, stat.st_size, stat.st_mtime_ns)
    return path


@lru_cache(maxsize=None)
def patch_qualification(version: str) -> dict:
    """Bind one explicitly reviewed distribution to an unchanged model.

    The source-identity record is separate from frozen producer references.
    This is never a wildcard for future native versions or new model outputs.
    """
    assert version in QUALIFIED_VERSIONS, f"No qualified patch identity for {version}"
    path = ROOT / "tests/data/model_qualifications" / f"libephemeris-{version}.json"
    assert path.is_file(), f"Missing patch-model qualification: {path}"
    data = json.loads(path.read_text())
    assert data["engine_version"] == version and data["model"] == MODEL
    source = data["numerical_source"]
    if version == "4.0.0":
        # Stable naming is not evidence of model equivalence. Authenticate the
        # previous qualification, then require its exact reviewed source lineage
        # and identical numerical/data trees. Producer references remain untouched.
        assert data["schema"] == 3 and source["review_kind"] == "stable-version-promotion"
        assert source["base_engine_version"] == "4.0.0b4"
        base_path = ROOT / "tests/data/model_qualifications/libephemeris-4.0.0b4.json"
        verify_file(base_path, data["base_qualification_sha256"])
        previous = patch_qualification("4.0.0b4")
        assert source["base_commit"] == previous["numerical_source"]["candidate_commit"]
        assert data["baseline_manifest_sha256"] == previous["baseline_manifest_sha256"]
        assert len(source["candidate_commit"]) == 40
        for name in ("core_rust", "bundled_leb2", "python_runtime", "data_crate_rust"):
            tree = source["trees"][name]
            assert tree["base"] == tree["candidate"] and len(tree["base"]) == 40, (
                f"Stable promotion changed {name}"
            )
        assert source["reviewed_binding_paths"] == ["python/src/identity.rs"]
        assert source["binding_runtime_unchanged"] is True, "Stable promotion changed binding runtime"
        assert len(source["binding_runtime_prefix_sha256"]) == 64
        assert len(source["reviewed_binding_diff_sha256"]) == 64
    elif version == "4.0.0b2":
        assert data["schema"] == 1
        assert source["base_core_tree"] == source["candidate_core_tree"] and source["base_core_tree"]
        assert source["runtime_python_source_changed"] is False
    else:
        # Resource/path patches change the core, so whole-core identity is false.
        # Its explicit source audit and reproduced references form a separate
        # qualification; never extend this branch to an unreviewed version.
        assert data["schema"] == 2 and source["review_kind"] == "runtime-resource-patch"
        assert source["base_data_tree"] == source["candidate_data_tree"] and source["base_data_tree"]
        assert len(source["candidate_commit"]) == 40 and len(source["reviewed_diff_sha256"]) == 64
        assert source["reviewed_paths"] and data["qualification_artifacts_sha256"]
        evidence = data["reference_verification"]
        for field in ("reference_bytes_identical", "scientific_manifest_identical", "legacy_files_unchanged"):
            assert evidence[field] is True
        assert evidence["baseline_producer"] == "4.0.0b1"
        if version == "4.1.0":
            # The core changed. Chain the byte-for-byte fixture replay to the
            # reviewed 4.0.0 build and the coefficient tree it qualified.
            previous_path = path.with_name("libephemeris-4.0.0.json")
            verify_file(previous_path, data["base_qualification_sha256"])
            previous = patch_qualification("4.0.0")
            assert source["base_commit"] == previous["numerical_source"]["candidate_commit"], "Expected qualified 4.0.0 source"
            assert source["base_data_tree"] == previous["numerical_source"]["trees"]["bundled_leb2"]["candidate"]
            assert data["baseline_manifest_sha256"] == previous["baseline_manifest_sha256"]
    verify_file(MODEL_ROOT / "manifest.json", data["baseline_manifest_sha256"])
    return data


@lru_cache(maxsize=1)
def _rotation_snapshot() -> tempfile.TemporaryDirectory:
    """Open the independently qualified model without changing the historical files."""
    if not __debug__:
        raise RuntimeError("Model verification requires Python assertions")
    path = ROOT / "tests/data/model_qualifications/libephemeris-4.2.0.json"
    record = json.loads(verify_file(path, ROTATION_QUALIFICATION_SHA256).read_text())
    verify_file(MODEL_ROOT / "manifest.json", record["base_manifest_sha256"])
    archive = verify_file(MODEL_ROOT.with_name(ROTATION_MODEL + ".tar.xz"), record["archive_sha256"])
    snapshot = tempfile.TemporaryDirectory(prefix="kerykeion-4.2.0-")
    with tarfile.open(archive, "r:xz") as tar:
        tar.extractall(snapshot.name, filter="data")
    path = verify_file(Path(snapshot.name) / "manifest.json", record["manifest_sha256"])
    data = json.loads(path.read_text())
    assert data["model"] == ROTATION_MODEL and data["engine_version"] == "4.2.0"
    assert data["producer_version"] == record["producer_version"]
    assert data["independent_qualification"] == record["independent_qualification"]
    for field in ("legacy_files", "inputs", "recipe_modules"):
        assert data[field] == manifest()[field], f"Changed model inputs: {field}"
    for collection in ("svg", "reports"):
        assert data[collection].keys() == manifest()[collection].keys()
    return snapshot


def rotation_root() -> Path:
    """Return the process-local reference location."""
    return Path(_rotation_snapshot().name)


@lru_cache(maxsize=2)
def manifest(model: str = MODEL) -> dict:
    """Load and validate the selected immutable producer manifest."""
    if model == ROTATION_MODEL:
        return json.loads((rotation_root() / "manifest.json").read_text())
    assert model == MODEL
    data = json.loads((MODEL_ROOT / "manifest.json").read_text())
    assert data["schema"] == 1 and data["model"] == MODEL and data["engine_version"] == "4.0.0b1"
    return data


def require_temporal_snapshot_inputs(subject_id: str, *, producer_inputs: dict[str, str] | None = None) -> None:
    """Check the known coefficient contract of the two DE440 lunar snapshots.

    The qualified automatic inventory serves these dates with medium/DE440
    coefficients, even under the extended date profile. Forcing the extended
    core changes the lunar model. Reject that configuration explicitly instead
    of diagnosing a changed render as a numerical regression. No backend state
    is changed, and the original producer manifest remains immutable.
    """
    if subject_id not in {"galileo_1564", "newton_1643"} or active_model() is None:
        return
    # Read the defining module's binding so native test doubles and the helper
    # share one owner; patching a package re-export can leave other aliases stale.
    from kerykeion.ephemeris_backend.backend import ephe

    reader = ephe.get_leb_reader()
    assert reader is not None, "Historical SVG references require the qualified local LEB inventory"
    path = Path(reader.path)
    assert path.name in {"base_core.leb2", "medium_core.leb2"}, (
        f"{subject_id}: snapshot requires medium/DE440 coefficients at this date; "
        f"the selected primary core is {path.name}. Use the qualified automatic "
        "inventory (unset LIBEPHEMERIS_LEB), or medium_core.leb2. An explicit "
        "extended core is a different model, not a failure of numerical precision."
    )
    if producer_inputs is not None and not (MODEL_ROOT / "manifest.json").is_file():
        assert ephe.__version__ == "4.0.0b1", "Only the original producer can create new reference inputs"
        inputs = producer_inputs
    else:
        # A producer hint can never override an existing immutable manifest.
        inputs = {item["name"]: item["sha256"] for item in manifest()["inputs"]}
    verify_file(path, inputs[path.name])
    if path.name == "base_core.leb2":
        medium = [Path(item["path"]) for item in ephe.get_leb_inventory()["files"]
                  if Path(item["path"]).name == "medium_core.leb2"]
        assert len(medium) == 1, "Historical SVG references require the qualified medium core in the inventory"
        verify_file(medium[0], inputs["medium_core.leb2"])


@lru_cache(maxsize=2)
def numeric(model: str = MODEL) -> dict:
    """Load the verified numeric fixture for the active model."""
    root = rotation_root() if model == ROTATION_MODEL else MODEL_ROOT
    path = verify_file(root / "positions.json", manifest(model)["numeric_sha256"])
    return json.loads(path.read_text(encoding="utf-8"))


def positions_for_model(legacy: dict) -> dict:
    """Return position references for the explicitly selected model."""
    model = active_model()
    if model is None:
        return legacy
    data = manifest(model)
    path = ROOT / "tests/data/expected_positions.py"
    verify_file(path, data["legacy_files"][path.relative_to(ROOT).as_posix()])
    overlay = numeric(model)["positions"]
    assert set(overlay) == set(legacy), "a subject disappeared from the v4 position reference"
    selected = deepcopy(legacy)
    for identifier, groups in overlay.items():
        assert set(groups) == {"angles", "houses"}
        for group, points in groups.items():
            assert set(points) == set(legacy[identifier][group]), f"point inventory changed for {identifier}/{group}"
            selected[identifier][group] = deepcopy(points)
    return selected


def arabic_parts_for_model(legacy: dict) -> dict:
    """Return Arabic-part references from the verified model fixtures."""
    model = active_model()
    if model is None:
        return legacy
    data = manifest(model)
    path = ROOT / "tests/data/expected_arabic_parts.py"
    verify_file(path, data["legacy_files"][path.relative_to(ROOT).as_posix()])
    overlay = numeric(model)["arabic_parts"]
    assert set(overlay) == set(legacy), "a subject disappeared from the v4 Arabic Parts reference"
    for identifier in legacy:
        assert set(overlay[identifier]["arabic_parts"]) == set(legacy[identifier]["arabic_parts"])
    return deepcopy(overlay)


def fixture_path(path: Path, backend: str | None = None, version: str | None = None) -> Path:
    """Resolve a registered SVG/report, leaving synthetic comparator tests alone."""
    path = Path(path)
    parent = path.parent.resolve()
    svg_root = ROOT / "tests/data/svg"
    report_root = ROOT / "tests/fixtures"
    if parent not in (svg_root, report_root):
        return path
    model = active_model(backend=backend, version=version)
    if model is None:
        return path
    data = manifest(model)
    collection = "svg" if parent == svg_root else "reports"
    assert path.name in data[collection], f"No {model} reference registered for {path.name}"
    entry = data[collection][path.name]
    if entry["storage"] == "legacy":
        relative = path.resolve().relative_to(ROOT).as_posix()
        assert data["legacy_files"][relative] == entry["sha256"]
        return verify_file(path, entry["sha256"])
    assert entry["storage"] == "v4", "unknown model-reference storage"
    root = rotation_root() if model == ROTATION_MODEL else MODEL_ROOT
    return verify_file(root / collection / path.name, entry["sha256"])
