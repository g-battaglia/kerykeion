#!/usr/bin/env python3
"""Build coordinated local release artifacts; never upload or create tags.

Run from an identified immutable source copy. The output must be outside that
copy. Build one LibEphemeris wheel per product.
"""
from __future__ import annotations

import argparse
from collections import Counter
from email import policy
from email.parser import BytesParser
import glob
import hashlib
import io
import json
import os
from pathlib import Path, PurePosixPath
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import tomllib


SOURCE = Path(__file__).resolve().parents[2]
CRATES_IO_MAX_UPLOAD_BYTES = 10 * 2**20


def verify_cargo_archive_size(path: Path, size: int) -> None:
    """Check the registry upload limit before building the wheels."""
    if size > CRATES_IO_MAX_UPLOAD_BYTES:
        raise ValueError(f"{path.name} is {size} bytes, above the crates.io limit of "
                         f"{CRATES_IO_MAX_UPLOAD_BYTES} bytes")


def python_version(cargo_version: str) -> str:
    """Spell a Cargo beta as a PEP 440 beta, leaving stable versions intact."""
    return cargo_version.replace("-beta.", "b")


def release_artifacts(
    output: Path, core_version: str, frontend_version: str, *, pypi_only: bool = False
) -> list[dict]:
    """Validate the independent Core archive and the coordinated Python and CLI files."""
    version = python_version(frontend_version)
    layouts = {
        "cargo": {f"kerykeion-core-{core_version}.crate"},
        "python-sdist": {f"kerykeion-{version}.tar.gz"},
        "cli-sdist": {f"kerykeion_cli-{version}.tar.gz"},
        "python-default": None,
        "cli-default": None,
    }
    if pypi_only:
        del layouts["cargo"]
    for wheel in output.glob("*/*.whl"):
        if wheel.parent.name not in {"python-default", "cli-default"}:
            raise ValueError(f"unexpected wheel composition: {wheel}")
    artifacts = []
    for folder, names in layouts.items():
        paths = sorted((output / folder).iterdir())
        if any(path.is_symlink() or not path.is_file() for path in paths):
            raise ValueError(f"unexpected release entry in {folder}")
        if names is None:
            kind, _ = folder.split("-", 1)
            distribution = "kerykeion" if kind == "python" else "kerykeion_cli"
            if (len(paths) != 1 or not paths[0].name.startswith(f"{distribution}-{version}-")
                    or paths[0].suffix != ".whl"):
                raise ValueError(f"expected one {distribution} wheel in {folder}")
        elif {path.name for path in paths} != names:
            raise ValueError(f"unexpected release filenames in {folder}")
        for path in paths:
            size = path.stat().st_size
            if folder == "cargo":
                verify_cargo_archive_size(path, size)
            with path.open("rb") as stream:
                digest = hashlib.file_digest(stream, "sha256").hexdigest()
            artifacts.append({"path": str(path.relative_to(output)), "bytes": size,
                              "sha256": digest, "upload_selected": True})
    return artifacts


def verify_sdist_sources(source: Path, archive: Path, kind: str) -> int:
    """Require every owned Rust source needed by the selected frontend.

    Cargo's package file selection can omit a shared source folder that has no
    Cargo manifest of its own. Check bytes at the archive boundary, before an
    expensive wheel build, rather than assuming dependency discovery includes it.
    """
    if kind not in {"python", "cli"}:
        raise ValueError("source archive kind must be python or cli")
    excluded = {"backend-libephemeris"} | (
        {"cli", "cli-accelerate-loader"} if kind == "python" else {"python"}
    )
    required = list((source / "src").rglob("*.rs"))
    required.extend((source / "examples").rglob("*.rs"))
    required.extend(path for path in (source / "crates").rglob("*.rs")
                    if path.relative_to(source / "crates").parts[0] not in excluded)
    if not required:
        raise ValueError("source closure must not be empty")
    with tarfile.open(archive) as package:
        members = package.getmembers()
        roots = {Path(member.name).parts[0] for member in members}
        if len(roots) != 1:
            raise ValueError("source archive must have one root")
        prefix = roots.pop()
        names = Counter(member.name for member in members)
        for path in required:
            name = prefix + "/" + path.relative_to(source).as_posix()
            try:
                member = package.getmember(name)
            except KeyError as error:
                raise ValueError("source archive omits " + path.relative_to(source).as_posix()) from error
            if names[name] != 1 or not member.isfile():
                raise ValueError(f"source archive must contain one regular file {name}")
            with package.extractfile(member) as stream:
                if stream.read() != path.read_bytes():
                    raise ValueError("source archive changes " + path.relative_to(source).as_posix())
    return len(required)


def require_published_dependencies(source_lock: bytes) -> None:
    """Refuse a release whose graph still names an unreleased Git revision."""
    unreleased = sorted(
        f"{row['name']} {row['version']} ({row['source']})"
        for row in tomllib.loads(source_lock.decode())["package"]
        if row.get("source", "registry+").partition("+")[0] != "registry"
    )
    if unreleased:
        raise ValueError("release requires published dependencies: " + ", ".join(unreleased))


def verify_cli_lock(source_lock: bytes, cli_lock: bytes) -> None:
    """Admit only the removal of package records from the frozen workspace lock."""
    source = tomllib.loads(source_lock.decode())
    cli = tomllib.loads(cli_lock.decode())
    frozen = source.pop("package")
    retained = cli.pop("package")
    if (source != cli or not retained
            or any(row not in frozen for row in retained)
            or len({(row["name"], row["version"], row.get("source")) for row in retained}) != len(retained)):
        raise ValueError("CLI source archive changes a frozen Cargo.lock record")


def close_cli_sdist_lock(archive: Path, source_lock: Path, run, *, offline: bool) -> None:
    """Let Cargo prune the removed workspace members and verify the locked graph."""
    with tempfile.TemporaryDirectory(prefix="cli-lock-", dir=archive.parent.parent) as scratch:
        temporary = Path(scratch)
        with tarfile.open(archive) as original:
            original.extractall(temporary, filter="data")
        root, = temporary.iterdir()
        lock = root / "Cargo.lock"
        frozen = source_lock.read_bytes()
        original_lock = lock.read_bytes()
        verify_cli_lock(frozen, original_lock)
        metadata = ["cargo", "metadata", "--all-features", "--format-version", "1"]
        if offline:
            metadata.append("--offline")
        run("sdist-cli-prune-lock", metadata, root)
        pruned = lock.read_bytes()
        verify_cli_lock(frozen, pruned)
        run("sdist-cli-verify-lock", metadata + ["--locked"], root)
        if lock.read_bytes() != pruned:
            raise ValueError("locked metadata changed the pruned CLI Cargo.lock")
        if pruned == original_lock:
            return
        replacement = temporary / archive.name
        with tarfile.open(archive) as original, tarfile.open(replacement, "w:gz") as updated:
            lock_name = f"{root.name}/Cargo.lock"
            for member in original.getmembers():
                if member.name == lock_name:
                    member.size = len(pruned)
                    with lock.open("rb") as data:
                        updated.addfile(member, data)
                else:
                    updated.addfile(member, original.extractfile(member))
        replacement.replace(archive)


def include_sdist_toolchain(archive: Path, toolchain: Path) -> None:
    """Carry the workspace's exact Rustup toolchain into the extracted source root."""
    pinned = toolchain.read_bytes()
    with tempfile.TemporaryDirectory(prefix="sdist-toolchain-", dir=archive.parent) as scratch:
        replacement = Path(scratch) / archive.name
        with tarfile.open(archive) as original:
            members = original.getmembers()
            prefix, = {PurePosixPath(member.name).parts[0] for member in members}
            name = f"{prefix}/rust-toolchain.toml"
            matches = [member for member in members if member.name == name]
            if matches:
                if len(matches) != 1 or not matches[0].isfile():
                    raise ValueError("invalid source archive toolchain entry")
                with original.extractfile(matches[0]) as data:
                    if data.read() != pinned:
                        raise ValueError("source archive changes the pinned toolchain")
                return
            with tarfile.open(replacement, "w:gz") as updated:
                for member in members:
                    updated.addfile(member, original.extractfile(member))
                member = tarfile.TarInfo(name)
                member.size = len(pinned)
                member.mode = 0o644
                updated.addfile(member, io.BytesIO(pinned))
        replacement.replace(archive)


def verify_sdist_build_inputs(source: Path, archive: Path, kind: str) -> int:
    """Check the packaged runtime inputs and the exact frontend manifest rewrites."""
    verify_sdist_sources(source, archive, kind)
    excluded = {"backend-libephemeris"} | (
        {"cli", "cli-accelerate-loader"} if kind == "python" else {"python"}
    )
    frontend = source if kind == "python" else source / "cli"
    with tarfile.open(archive) as package:
        members = package.getmembers()
        prefix = PurePosixPath(members[0].name).parts[0]
        names = Counter(member.name for member in members)

        for member in members:
            path = PurePosixPath(member.name)
            if (len(path.parts) < 2 or path.parts[0] != prefix
                    or path.as_posix() != member.name or ".." in path.parts
                    or not member.isfile() or names[member.name] != 1):
                raise ValueError(f"invalid or duplicate source archive member: {member.name}")

        def read(name: str) -> bytes:
            path = f"{prefix}/{name}"
            if names[path] != 1:
                raise ValueError(f"source archive must contain exactly one {name}")
            member = package.getmember(path)
            if not member.isfile():
                raise ValueError(f"source archive must contain regular file {name}")
            with package.extractfile(member) as stream:
                return stream.read()

        root_manifest = tomllib.loads((source / "Cargo.toml").read_text())
        workspace = root_manifest["workspace"]
        workspace["members"] = [member for member in workspace["members"]
                                if member.removeprefix("crates/") not in excluded]
        workspace.pop("default-members", None)
        if tomllib.loads(read("Cargo.toml").decode()) != root_manifest:
            raise ValueError("source archive changes root Cargo manifest beyond the frontend workspace")

        project = tomllib.loads((frontend / "pyproject.toml").read_text())
        if kind == "cli":
            project["tool"]["maturin"]["manifest-path"] = "crates/cli/Cargo.toml"
        if tomllib.loads(read("pyproject.toml").decode()) != project:
            raise ValueError("source archive changes frontend project metadata")

        files = {"rust-toolchain.toml": source / "rust-toolchain.toml",
                 "LICENSE": frontend / "LICENSE",
                 "docs/upstream-NOTICE.txt": source / "docs/upstream-NOTICE.txt"}
        if kind == "python":
            files["Cargo.lock"] = source / "Cargo.lock"
        else:
            verify_cli_lock((source / "Cargo.lock").read_bytes(), read("Cargo.lock"))
        readme = project["project"].get("readme")
        if readme is not None:
            name_of_readme = readme["file"] if isinstance(readme, dict) else readme
            files[name_of_readme] = frontend / name_of_readme
        core_readme = root_manifest.get("package", {}).get("readme")
        if isinstance(core_readme, str):
            files[core_readme] = source / core_readme
        for manifest in (source / "crates").glob("*/Cargo.toml"):
            if manifest.parent.name not in excluded:
                files[manifest.relative_to(source).as_posix()] = manifest
        trees = [("assets", "assets")]
        if kind == "python":
            trees.append(("python/kerykeion", "python/kerykeion"))
        else:
            trees.extend([("cli/licenses", "licenses"), ("cli/man", "man")])
        for directory, destination in trees:
            tree = source / directory
            inputs = [path for path in tree.rglob("*") if path.is_file()
                      and "__pycache__" not in path.parts and not path.name.startswith(".")
                      and path.suffix not in {".pyc", ".so"}]
            if not inputs:
                raise ValueError(f"source input directory is empty: {directory}")
            for path in inputs:
                files[(Path(destination) / path.relative_to(tree)).as_posix()] = path
        for name, path in files.items():
            if read(name) != path.read_bytes():
                raise ValueError(f"source archive changes {name}")

        metadata = BytesParser(policy=policy.default).parsebytes(read("PKG-INFO"))
        metadata_fields = project["project"]
        for header, key in (("Name", "name"), ("Version", "version"),
                            ("Summary", "description"), ("Requires-Python", "requires-python"),
                            ("License-Expression", "license")):
            expected = metadata_fields.get(key)
            if metadata.get_all(header, []) != ([] if expected is None else [expected]):
                raise ValueError(f"source archive changes PKG-INFO {header}")
        extras = metadata_fields.get("optional-dependencies", {})
        requirements = list(metadata_fields.get("dependencies", []))
        requirements.extend(
            f"{requirement} ; extra == '{extra}'"
            for extra, dependencies in extras.items() for requirement in dependencies
        )
        for header, values in (
            ("Requires-Dist", requirements),
            ("Provides-Extra", list(extras)),
            ("Classifier", metadata_fields.get("classifiers", [])),
            ("Project-URL", [f"{name}, {url}" for name, url in metadata_fields.get("urls", {}).items()]),
        ):
            if Counter(metadata.get_all(header, [])) != Counter(values):
                raise ValueError(f"source archive changes PKG-INFO {header}")
        license_files = {
            name for pattern in metadata_fields.get("license-files", [])
            for name in glob.glob(pattern, root_dir=frontend, recursive=True)
            if (frontend / name).is_file()
        }
        if sorted(metadata.get_all("License-File", [])) != sorted(license_files):
            raise ValueError("source archive changes PKG-INFO license files")
        for name in sorted(license_files):
            if read(name) != (frontend / name).read_bytes():
                raise ValueError(f"source archive changes {name}")
        if readme is not None:
            description = metadata.get_payload(decode=True)
            if (description is None
                    or description.rstrip(b"\n") != files[name_of_readme].read_bytes().rstrip(b"\n")):
                raise ValueError("source archive changes PKG-INFO description")

        known = files.keys() | license_files | {"Cargo.lock", "Cargo.toml", "pyproject.toml", "PKG-INFO"}
        for member in members:
            name = member.name.removeprefix(f"{prefix}/")
            if name in known:
                continue
            original = source / name
            if not original.is_file() and kind == "cli":
                original = frontend / name
            if not original.is_file():
                raise ValueError(f"source archive has no source input for {name}")
            with package.extractfile(member) as stream:
                if stream.read() != original.read_bytes():
                    raise ValueError(f"source archive changes {name}")
    return len(members)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--maturin", default="maturin")
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--offline", action="store_true")
    parser.add_argument("--pypi-only", action="store_true",
                        help="build only wheels and sdists")
    args = parser.parse_args()
    output = args.out.expanduser().resolve()
    if output.is_relative_to(SOURCE) or output.exists() or args.jobs < 1:
        parser.error("use a new external output directory and positive job count")
    if shutil.disk_usage(output.parent).free < 20 * 2**30:
        parser.error("release builds require at least 20 GiB free")
    core_version = tomllib.loads((SOURCE / "Cargo.toml").read_text())["package"]["version"]
    version = tomllib.loads((SOURCE / "crates/python/Cargo.toml").read_text())["package"]["version"]
    if tomllib.loads((SOURCE / "crates/cli/Cargo.toml").read_text())["package"]["version"] != version:
        parser.error(f"crates/cli/Cargo.toml must match the Python binding {version}")
    for path in ("pyproject.toml", "cli/pyproject.toml"):
        project = tomllib.loads((SOURCE / path).read_text())["project"]
        if project["version"] != python_version(version):
            parser.error(f"{path} must declare {python_version(version)}")
        if path == "pyproject.toml" and project["optional-dependencies"]["cli"] != [
            f"kerykeion-cli=={python_version(version)}"
        ]:
            parser.error("the Python cli extra must pin the corresponding CLI distribution")
    try:
        require_published_dependencies((SOURCE / "Cargo.lock").read_bytes())
    except ValueError as error:
        parser.error(str(error))
    output.mkdir()
    environment = os.environ | {
        "CARGO_BUILD_JOBS": str(args.jobs),
        "CARGO_TARGET_DIR": str(output / "cargo-target"),
        "PYTHONDONTWRITEBYTECODE": "1",
        "RUSTUP_TOOLCHAIN": tomllib.loads((SOURCE / "rust-toolchain.toml").read_text())["toolchain"]["channel"],
    }
    if sys.platform == "darwin":
        environment.setdefault("MACOSX_DEPLOYMENT_TARGET", "11.0")
    if args.offline:
        environment["CARGO_NET_OFFLINE"] = "true"
    network = ["--offline"] if args.offline else []
    receipts = []

    def run(label: str, command: list[str], cwd: Path = SOURCE) -> None:
        """Retain each complete build log and stop at the first failed step."""
        if shutil.disk_usage(output).free < 20 * 2**30:
            raise SystemExit(f"{label} requires at least 20 GiB free")
        print("START", label, flush=True)
        started = time.monotonic()
        with (output / (label + ".log")).open("w") as log:
            result = subprocess.run(command, cwd=cwd, env=environment,
                                    stdout=log, stderr=subprocess.STDOUT)
        receipts.append({"stage": label, "command": command, "cwd": str(cwd),
                         "exit": result.returncode,
                         "seconds": round(time.monotonic() - started, 3)})
        (output / "commands.json").write_text(json.dumps(receipts, indent=2) + "\n")
        if result.returncode:
            raise SystemExit(f"{label} failed; see {output / (label + '.log')}")
        print("PASS", label, flush=True)

    run("source-dependency-graph", ["cargo", "metadata", "--locked", *network, "--format-version", "1"])
    for check in ("engine_policy", "dependency_licenses", "attribution", "packaged_assets", "cli_package_contents"):
        run("source-" + check.replace("_", "-"), [sys.executable, str(SOURCE / "tools/checks" / (check + ".py"))])

    if not args.pypi_only:
        run("cargo-packages", ["cargo", "package", "--locked", *network,
                                "-p", "kerykeion-core"])
        cargo_output = output / "cargo"
        cargo_output.mkdir()
        for archive in (output / "cargo-target/package").glob("*.crate"):
            verify_cargo_archive_size(archive, archive.stat().st_size)
            shutil.copy2(archive, cargo_output / archive.name)

        # Cargo verified extracted crate sources. Invalidate every workspace package
        # before returning to the frozen workspace source, retaining dependencies.
        metadata = json.loads(subprocess.check_output(
            ["cargo", "metadata", "--no-deps", "--format-version", "1", "--locked", *network],
            cwd=SOURCE, env=environment))
        clean = ["cargo", "clean"]
        for package in metadata["packages"]:
            if package["id"] in metadata["workspace_members"]:
                clean.extend(["-p", package["name"]])
        run("invalidate-debug", clean)
        run("invalidate-release", clean + ["--release"])

    for kind, cwd in [("python", SOURCE), ("cli", SOURCE / "cli")]:
        run(f"sdist-{kind}", [args.maturin, "sdist", "--out", str(output / f"{kind}-sdist")], cwd)
        archive, = (output / f"{kind}-sdist").glob("*.tar.gz")
        if kind == "cli":
            close_cli_sdist_lock(archive, SOURCE / "Cargo.lock", run, offline=args.offline)
        include_sdist_toolchain(archive, SOURCE / "rust-toolchain.toml")
        count = verify_sdist_build_inputs(SOURCE, archive, kind)
        print("PASS", kind, "source closure:", count, "build and runtime inputs", flush=True)

    for kind, cwd in [("python", SOURCE), ("cli", SOURCE / "cli")]:
        destination = output / f"{kind}-default"
        run(f"wheel-{kind}-default", [args.maturin, "build", "--release", "--locked",
            *network, "--out", str(destination)], cwd)
        if kind == "cli":
            wheel, = destination.glob("*.whl")
            run("verify-wheel-cli-default",
                [sys.executable, str(SOURCE / "tools/checks/cli_package_contents.py"), "--wheel", str(wheel)])

    artifacts = release_artifacts(output, core_version, version, pypi_only=args.pypi_only)
    run("verify-artifact-engines", [sys.executable, str(SOURCE / "tools/checks/engine_policy.py"),
        *(str(output / entry["path"]) for entry in artifacts)])
    manifest = {"version": version, "core_version": core_version,
                "pypi_version": python_version(version),
                "source": str(SOURCE), "artifacts": artifacts,
                "published": False, "tag_created": False}
    (output / "artifacts.json").write_text(json.dumps(manifest, indent=2) + "\n")
    (output / "SHA256SUMS").write_text("".join(
        f"{entry['sha256']}  {entry['path']}\n" for entry in artifacts))
    print("Prepared", len(artifacts), "artifacts; no upload or tag created.", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
