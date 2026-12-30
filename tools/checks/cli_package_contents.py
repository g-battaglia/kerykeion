#!/usr/bin/env python3
"""Check the native CLI's manifests, Python independence and wheel contents.

This static, offline check builds or imports nothing. The optional wheel check
verifies the actual executable, metadata, manual, license and RECORD hashes.
Installed command behavior is checked separately by scripts/check_python_cli.py.
"""

from __future__ import annotations

import argparse
import base64
import csv
import hashlib
import io
import re
import tomllib
import zipfile
from email.parser import BytesParser
from pathlib import Path

WORKSPACE = Path(__file__).resolve().parents[2]
MANIFESTS = (
    "Cargo.toml", "crates/cli/Cargo.toml", "crates/python/Cargo.toml",
    "crates/backend-libephemeris/Cargo.toml",
    "crates/cli-accelerate-loader/Cargo.toml",
)


def cli_legal_sources(root: Path) -> dict[str, Path]:
    """Map portable CLI legal paths to the retained original source bytes.

    The independent executable consumes Core assets and dependencies without a
    Python-library dependency, so its wheel carries the complete existing grant
    set. This selection copies notices; it does not regenerate or approve grants.
    """
    originals = {
        "LICENSE": root / "LICENSE",
        "licenses/NOTICE": root / "assets/NOTICE",
        "licenses/LOCAL-NOTICE.txt": root / "assets/LOCAL-NOTICE.txt",
        "licenses/PLATFORM-TIME-NOTICE.txt": root / "assets/PLATFORM-TIME-NOTICE.txt",
        "licenses/upstream-NOTICE.txt": root / "docs/upstream-NOTICE.txt",
    }
    directory = root / "assets/licenses"
    for source in sorted(directory.rglob("*")):
        if source.is_file():
            originals["licenses/" + source.relative_to(directory).as_posix()] = source
    return originals


def check_tree(root: Path = WORKSPACE) -> list[str]:
    """Verify the current source package and local dependency graph without Cargo."""
    root = root.resolve()
    errors = []
    manifests = {path: tomllib.loads((root / path).read_text(encoding="utf-8")) for path in MANIFESTS}
    core, cli, python = (manifests[name] for name in MANIFESTS[:3])
    if core["package"]["name"] != "kerykeion-core":
        errors.append("core package must be kerykeion-core")
    if cli.get("bin") != [{"name": "kerykeion", "path": "src/main.rs", "doc": False}]:
        errors.append("CLI must declare the kerykeion executable")
    for path, manifest in manifests.items():
        package = manifest["package"]
        expected = {
            "Cargo.toml": "1.0.0",
            "crates/cli/Cargo.toml": "7.0.0",
            "crates/python/Cargo.toml": "7.0.0",
        }.get(path, "0.1.0")
        publication = ["crates-io"] if path == "Cargo.toml" else False
        if (package["version"], package["license"], package.get("publish")) != (
            expected, "AGPL-3.0-only", publication
        ):
            errors.append(f"product version/license/publication settings differ: {path}")
    # Cargo stores these paths with forward slashes even on Windows.
    expected_members = {Path(path).parent.as_posix() for path in MANIFESTS}
    members = core["workspace"]["members"]
    if set(members) != expected_members or len(members) != len(expected_members):
        errors.append("workspace must contain exactly the current five packages")
    if core["workspace"].get("default-members") != ["."]:
        errors.append("default workspace member must be Core only")
    if cli["dependencies"].get("kerykeion-core", {}).get("path") != "../..":
        errors.append("CLI must depend on the local Core library")
    for name, frontend in (("CLI", cli), ("Python", python)):
        if "native-swiss" in frontend.get("features", {}):
            errors.append(f"{name} must not expose a Swiss feature")
        if any(dependency.startswith("kerykeion-backend-")
               for dependency in frontend["dependencies"]):
            errors.append(f"{name} must consume adapters from Core")
    engine = (root / "crates/cli/src/engine_backend.rs").read_text(encoding="utf-8")
    for name, alias, prefix in (
        ("libephemeris", "LEB_BACKEND_ID", "libephemeris-core/"),
    ):
        source = (root / "src/backend" / name / "mod.rs").read_text(encoding="utf-8")
        identity = re.search(r'pub const BACKEND_ID:\s*&str\s*=\s*"([^";]+)"', source)
        if not identity or not identity[1].startswith(prefix) or f"BACKEND_ID as {alias}" not in engine:
            errors.append("explicit backend identity is missing: " + name)
    if "kerykeion-cli" in python["dependencies"]:
        errors.append("Python extension must not depend on the CLI")
    for name in core["dependencies"]:
        if any(token in name.lower() for token in ("pyo3", "python")):
            errors.append(f"Core must remain Python independent: {name}")

    pending, visited = [root / "Cargo.toml", root / "crates/cli/Cargo.toml"], set()
    while pending:
        path = pending.pop().resolve()
        if path in visited:
            continue
        visited.add(path)
        document = tomllib.loads(path.read_text(encoding="utf-8"))
        for name, specification in document.get("dependencies", {}).items():
            package = specification.get("package", name) if isinstance(specification, dict) else name
            if any(token in package.lower() for token in ("pyo3", "python", "pydantic")):
                errors.append(f"native dependency graph reaches Python: {package}")
            if isinstance(specification, dict) and "path" in specification:
                pending.append(path.parent / specification["path"] / "Cargo.toml")

    project = tomllib.loads((root / "cli/pyproject.toml").read_text(encoding="utf-8"))
    metadata, build = project["project"], project["tool"]["maturin"]
    if (metadata["name"], metadata["version"], metadata.get("dependencies", [])) != (
        "kerykeion-cli", "7.0.0", []
    ):
        errors.append("CLI wheel metadata must be independent version 7.0.0")
    if metadata.get("scripts") or build.get("bindings") != "bin":
        errors.append("CLI must ship binary bindings, not Python entry points")
    if (root / "cli" / build["manifest-path"]).resolve() != root / "crates/cli/Cargo.toml":
        errors.append("binary wheel must use the CLI Cargo manifest")
    if build.get("include") != [
        {"path": "LICENSE", "format": "sdist"},
        {"path": "licenses/**/*", "format": "sdist"},
        "man/man1/kerykeion.1",
    ]:
        errors.append("CLI must keep source grants and wheel manual without unowned wheel-root licenses")
    if not {"LICENSE", "licenses/**/*"}.issubset(metadata.get("license-files", [])):
        errors.append("binary wheel metadata must declare retained notices and grants")
    if build.get("exclude") != [{"path": "/LICENSE", "format": "sdist"}]:
        errors.append("CLI sdist must exclude only its duplicate workspace-root license source")
    cli_readme = root / "cli/CLI-README.md"
    if metadata.get("readme") != "CLI-README.md":
        errors.append("CLI metadata must select its distinct CLI-README.md long description")
    if not cli_readme.is_file() or cli_readme.read_bytes() != (root / "cli/README.md").read_bytes():
        errors.append("CLI package long description must retain the original README bytes")
    originals = cli_legal_sources(root)
    actual = {"LICENSE"} | {
        path.relative_to(root / "cli").as_posix()
        for path in (root / "cli/licenses").rglob("*") if path.is_file()
    }
    if actual != set(originals):
        errors.append("CLI legal payload differs from the retained source grant set")
    for relative, source in originals.items():
        payload = root / "cli" / relative
        if not payload.is_file() or payload.read_bytes() != source.read_bytes():
            errors.append("CLI legal payload differs from original bytes: " + relative)
    if not (root / "cli/man/man1/kerykeion.1").is_file():
        errors.append("native CLI manual is missing")
    for path in (root / "cli/kerykeion_cli", root / "python/kerykeion_cli"):
        if path.exists():
            errors.append("removed Python CLI package remains: " + str(path.relative_to(root)))
    if any((root / "crates").rglob("*.py")):
        errors.append("Rust crates must not contain a Python runtime payload")
    return errors


def wheel_errors(path: Path, root: Path = WORKSPACE) -> list[str]:
    """Check a supplied wheel's bytes without extraction, execution or installation."""
    version = tomllib.loads((root / "cli/pyproject.toml").read_text(encoding="utf-8"))["project"]["version"]
    info = f"kerykeion_cli-{version}.dist-info"
    executable = f"kerykeion_cli-{version}.data/scripts/kerykeion"
    errors = []
    with zipfile.ZipFile(path) as wheel:
        names = wheel.namelist()
        if len(set(names)) != len(names):
            errors.append("wheel contains duplicate paths")
        if "LICENSE" in names or any(name.startswith("licenses/") for name in names):
            errors.append("wheel legal files must stay in its distribution-owned license directory")
        required = {f"{info}/METADATA", f"{info}/WHEEL", f"{info}/RECORD",
                    f"{info}/licenses/LICENSE", "man/man1/kerykeion.1"}
        missing = required - set(names)
        if missing:
            return errors + [f"wheel is missing required package resources: {sorted(missing)}"]
        # Inspect the wheel target, not the host collecting the release artifacts.
        tags = BytesParser().parsebytes(wheel.read(f"{info}/WHEEL")).get_all("Tag", [])
        platforms = {tag.rsplit("-", 1)[-1] for tag in tags}
        if not platforms or "any" in platforms:
            errors.append("native executable wheel must have a platform tag")
        windows = bool(platforms) and all(platform.startswith("win") for platform in platforms)
        if windows:
            executable += ".exe"
        if executable not in names:
            return errors + [f"wheel is missing required command: {executable}"]
        originals = cli_legal_sources(root)
        legal_members = {f"{info}/licenses/{name}": source
                         for name, source in originals.items()}
        missing_legal = set(legal_members) - set(names)
        if missing_legal:
            return errors + ["wheel is missing reviewed license/notice resources"]
        metadata = BytesParser().parsebytes(wheel.read(f"{info}/METADATA"))
        if (metadata["Name"], metadata["Version"]) != ("kerykeion-cli", version):
            errors.append("wheel name/version differs from the CLI package")
        description = metadata.get_payload(decode=True)
        if description.rstrip(b"\n") != (root / "cli/CLI-README.md").read_bytes().rstrip(b"\n"):
            errors.append("wheel long description differs from the retained CLI README")
        declarations = metadata.get_all("License-File", [])
        if set(declarations) != set(originals) or len(declarations) != len(originals):
            errors.append("wheel metadata must declare every reviewed license/notice")
        for name, source in legal_members.items():
            if wheel.read(name) != source.read_bytes():
                errors.append("wheel legal resource differs from original bytes: " + name)
        if metadata.get_all("Requires-Dist", []):
            errors.append("CLI binary wheel must not require Python distributions")
        # Windows loaders use the executable header, not POSIX permission bits.
        command = wheel.getinfo(executable)
        if windows:
            with wheel.open(command) as stream:
                if stream.read(2) != b"MZ":
                    errors.append("wheel command lacks a Windows executable header")
        elif not command.file_size or not (command.external_attr >> 16) & 0o111:
            errors.append("wheel command is empty or lacks executable permissions")
        if any(name.endswith((".py", ".pyc", "/entry_points.txt")) for name in names):
            errors.append("binary wheel contains Python code or Python entry points")
        for name, source in (("man/man1/kerykeion.1", "cli/man/man1/kerykeion.1"),
                             (f"{info}/licenses/LICENSE", "LICENSE")):
            if wheel.read(name) != (root / source).read_bytes():
                errors.append("wheel resource differs from the source: " + name)
        rows = list(csv.reader(io.StringIO(wheel.read(f"{info}/RECORD").decode())))
        records = {row[0]: row[1:] for row in rows}
        if len(records) != len(rows) or set(records) != set(names):
            errors.append("wheel RECORD does not cover exactly the archive paths")
        for name in names:
            if name == f"{info}/RECORD":
                if records.get(name) != ["", ""]:
                    errors.append("RECORD must leave its own digest and length empty")
                continue
            data = wheel.read(name)
            digest = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=").decode()
            if records.get(name) != ["sha256=" + digest, str(len(data))]:
                errors.append("wheel RECORD digest/length mismatch: " + name)
    return errors


def main(argv=None) -> int:
    """Report source-package failures and optional actual-wheel failures."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--wheel", type=Path)
    args = parser.parse_args(argv)
    errors = check_tree()
    if args.wheel:
        errors += wheel_errors(args.wheel)
    for error in errors:
        print("FAIL:", error)
    print(f"native CLI packaging: {len(errors)} failures")
    return int(bool(errors))


if __name__ == "__main__":
    raise SystemExit(main())
