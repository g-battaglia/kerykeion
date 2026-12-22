"""Reject Swiss dependencies before compilation and in distribution archives.

License files and historical API spellings remain valid. Check dependency
declarations, resolved packages, SBOM identities and executable payloads.
"""
from __future__ import annotations

import argparse
import json
import re
import subprocess
import tarfile
import tomllib
import zipfile
from email.parser import BytesParser
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
FORBIDDEN = re.compile(r"swiss|(?<![a-z0-9])(?:sweph|libswe)(?![a-z0-9])", re.I)
ENGINE_DATA = {"sefstars.txt", "fixstars.cat", "seorbel.txt", "seleapsec.txt", "seasnam.txt"}
ENGINE_CODE = re.compile(r"^swe(?:ph(?:lib)?|date|house|jpl|cl|hel|mmoon|mplan|nut2000a|phexp|odef)\.", re.I)


def check_name(name: str, origin: str) -> None:
    if FORBIDDEN.search(name):
        raise ValueError(f"{origin}: forbidden engine dependency {name!r}")


def check_requirements(path: Path) -> None:
    """Inspect the flat constraints exported by the pinned oracle."""
    for line in path.read_text(encoding="utf-8").splitlines():
        entry = line.partition("#")[0].strip()
        if entry.startswith(("-r", "-c", "--requirement", "--constraint")):
            raise ValueError(f"{path}: expected a self-contained oracle export")
        check_name(entry, str(path))


def check_manifest(data: bytes, origin: str) -> None:
    document = tomllib.loads(data.decode())
    if "package" in document and isinstance(document["package"], list):
        for package in document["package"]:
            check_name(package["name"], origin)
        return
    if "package" in document:
        check_name(document["package"]["name"], origin)
    for name in document.get("features", {}):
        check_name(name, origin)
    for scope in (document, document.get("workspace", {}), *document.get("target", {}).values()):
        for section in ("dependencies", "dev-dependencies", "build-dependencies"):
            for alias, dep in scope.get(section, {}).items():
                check_name(alias, origin)
                if isinstance(dep, dict):
                    for field in ("package", "path", "git"):
                        check_name(dep.get(field, ""), origin)


def check_pyproject(data: bytes, origin: str) -> None:
    """Check build inputs and every install extra, including inactive groups."""
    document = tomllib.loads(data.decode())
    project = document.get("project", {})
    check_name(project.get("name", ""), origin)
    for requirements in (
        document.get("build-system", {}).get("requires", []),
        project.get("dependencies", []),
        *project.get("optional-dependencies", {}).values(),
        *document.get("dependency-groups", {}).values(),
    ):
        for requirement in requirements:
            if isinstance(requirement, str):
                check_name(requirement, origin)
    for feature in document.get("tool", {}).get("maturin", {}).get("features", []):
        check_name(feature, origin)


def check_graph(graph: dict) -> None:
    for package in graph["packages"]:
        origin = package["manifest_path"]
        check_name(package["name"], origin)
        for edge in package["dependencies"]:
            check_name(edge["name"], origin)
            check_name(edge.get("rename") or "", origin)


def check_path(name: str) -> None:
    path = Path(name.replace("\\", "/").lower())
    if (path.suffix in {".se1", ".se2"} or path.name in ENGINE_DATA
            or any(part in {"backend-swisseph-native", "native_swiss", "swiss"} for part in path.parts)
            or path.name in {"swisseph.py", "pyswisseph.py", "sweph.py"}
            or (set(path.suffixes) & {".rs", ".so", ".pyd", ".dll", ".dylib", ".a", ".c", ".h"}
                and (FORBIDDEN.search(path.stem) or ENGINE_CODE.match(path.name)))):
        raise ValueError(f"unexpected engine payload: {name}")


def check_wheel(path: Path) -> None:
    with zipfile.ZipFile(path) as archive:
        sboms = []
        metadata = []
        for name in archive.namelist():
            check_path(name)
            if ".dist-info/sboms/" in name and name.endswith(".json"):
                sboms.append(name)
            if name.endswith(".dist-info/METADATA"):
                metadata.append(name)
        if not sboms or len(metadata) != 1:
            raise ValueError(f"{path}: expected CycloneDX SBOM and unique wheel metadata")
        headers = BytesParser().parsebytes(archive.read(metadata[0]), headersonly=True)
        for dep in headers.get_all("Requires-Dist", []):
            check_name(dep, str(path))
        names = set()
        for name in sboms:
            bom = json.loads(archive.read(name))
            if bom.get("bomFormat") != "CycloneDX":
                raise ValueError(f"{path}: unexpected SBOM format")
            pending = list(bom["components"])
            while pending:
                component = pending.pop()
                check_name(component["name"], str(path))
                check_name(component.get("purl", ""), str(path))
                names.add(component["name"])
                pending.extend(component.get("components", []))
        if "libephemeris-core" not in names:
            raise ValueError(f"{path}: missing libephemeris-core in SBOM")


def check_source(path: Path) -> None:
    manifests = 0
    with tarfile.open(path) as archive:
        for member in archive:
            check_path(member.name)
            if Path(member.name).name in {"Cargo.toml", "Cargo.toml.orig", "Cargo.lock", "pyproject.toml"}:
                if not member.isfile():
                    raise ValueError(f"invalid manifest: {member.name}")
                data = archive.extractfile(member).read()
                if member.name.endswith("pyproject.toml"):
                    check_pyproject(data, member.name)
                else:
                    check_manifest(data, member.name)
                    manifests += member.name.endswith("Cargo.toml")
    if not manifests:
        raise ValueError(f"{path}: no Cargo manifest")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("artifacts", type=Path, nargs="*")
    args = parser.parse_args()
    if not args.artifacts:
        for path in [ROOT / "pyproject.toml", ROOT / "cli/pyproject.toml"]:
            check_pyproject(path.read_bytes(), str(path))
        for path in [ROOT / "Cargo.lock", ROOT / "Cargo.toml", *ROOT.glob("crates/*/Cargo.toml")]:
            check_manifest(path.read_bytes(), str(path))
        graph = json.loads(subprocess.check_output(
            ["cargo", "metadata", "--locked", "--all-features", "--format-version", "1"], cwd=ROOT
        ))
        check_graph(graph)
        print(f"Verified {len(graph['packages'])} locked packages including all workspace features")
    for path in args.artifacts:
        if path.suffix == ".whl":
            check_wheel(path)
        else:
            check_source(path)
        print("Verified engine policy:", path)


if __name__ == "__main__":
    try:
        main()
    except ValueError as error:
        raise SystemExit(str(error)) from error
