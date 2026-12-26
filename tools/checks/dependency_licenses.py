#!/usr/bin/env python3
"""Verify locked dependency licenses and distribution metadata offline.

Review actual resolved crate licenses and source identities, civil-time
configuration, package metadata and required notice files.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
import tomllib
from pathlib import Path

WORKSPACE = Path(__file__).resolve().parents[2]

# (manifest relpath, crate name, requirement fragment, locked version,
#  declared license, role). Fragments are matched verbatim in the manifest.
DIRECT_DEPS: list[tuple[str, str, str, str, str, str]] = [
    ("Cargo.toml", "chrono", 'chrono = { version = "0.4"', "0.4.42",
     "MIT OR Apache-2.0", "civil time + serde timestamps (core)"),
    ("Cargo.toml", "chrono-tz", 'chrono-tz = "=0.10.4"', "0.10.4",
     "MIT OR Apache-2.0", "IANA civil-time database (core)"),
    ("Cargo.toml", "log", 'log = "0.4.34"', "0.4.34",
     "MIT OR Apache-2.0", "diagnostic logging facade (core)"),
    ("Cargo.toml", "serde", 'serde = { version = "1.0.229"', "1.0.229",
     "MIT OR Apache-2.0", "model (de)serialization (core)"),
    ("Cargo.toml", "serde_json", 'serde_json = { version = "1.0.151"', "1.0.151",
     "MIT OR Apache-2.0", "JSON parsing/emission (core)"),
    ("Cargo.toml", "speedate", 'speedate = "=0.17.0"', "0.17.0",
     "MIT", "non-strict canonical datetime input (core)"),
    ("Cargo.toml", "unicode-width", 'unicode-width = "0.2.2"', "0.2.2",
     "MIT OR Apache-2.0", "report table widths (core)"),
    ("Cargo.toml", "libephemeris-core",
     'version = "=2.0.0"', "2.0.0", "AGPL-3.0", "default LibEphemeris primary API"),
    ("crates/cli/Cargo.toml", "chrono",
     'chrono = { version = "0.4", default-features = false, features = ["std", "now"] }',
     "0.4.42", "MIT OR Apache-2.0", "UTC clock + civil fields (CLI)"),
    ("crates/cli/Cargo.toml", "serde", 'serde = { version = "1.0.229"', "1.0.229",
     "MIT OR Apache-2.0", "model documents (CLI)"),
    ("crates/cli/Cargo.toml", "serde_json", 'serde_json = "1.0.151"', "1.0.151",
     "MIT OR Apache-2.0", "JSON parsing/emission (CLI)"),
]

# Exact non-workspace versions, licenses and immutable sources are reviewed
# together; generated metadata is separate from the human policy.
from dependency_policy import (
    APPROVED_COPYLEFT,
    ENGINE_REVISION,
    LICENSES,
    LOCKED,
    PERMISSIVE_LICENSES,
    SOURCES,
    license_file_failures,
)

# (manifest relpath, field fragment) — package metadata that describes what
# actually ships. Only Core is prepared for
# crates.io; adapters and frontend Rust composition crates remain private.
PACKAGE_META: list[tuple[str, str, str]] = [
    ("Cargo.toml", 'name = "kerykeion-core"', "root crate name"),
    ("Cargo.toml", 'version = "7.0.0-beta.1"', "root crate version"),
    ("Cargo.toml", 'license = "AGPL-3.0-only"', "root crate license"),
    ("Cargo.toml", 'publish = ["crates-io"]', "root crate registry restriction"),
    ("Cargo.toml", 'repository = "https://github.com/g-battaglia/kerykeion"',
     "root repository pointer"),
    ("Cargo.toml", 'readme = "README.md"', "root readme pointer"),
    ("Cargo.toml", 'description = "Astrology library for Rust',
     "root description"),
    ("crates/cli/Cargo.toml", 'name = "kerykeion-cli"', "CLI crate name"),
    ("crates/cli/Cargo.toml", 'license = "AGPL-3.0-only"', "CLI crate license"),
    ("crates/cli/Cargo.toml", "publish = false", "CLI crate not publishable"),
    ("crates/cli/Cargo.toml", 'description = "Kerykeion command-line interface with native LibEphemeris default',
     "CLI description"),
]

# License/notice files that must ship with the package.
NOTICE_FILES = [
    "LICENSE",
    "assets/NOTICE",
    "assets/licenses/NotoSans-OFL.txt",
    "assets/licenses/NotoSansSymbols2-OFL.txt",
]

# Ephemeris reference-data suffixes that must not be vendored in the repo.
DATA_SUFFIXES = (".se1", ".se2", ".bsp")

# Crates that must appear in neither the manifests nor the lockfile: the
# network lives behind the injectable HTTP adapter or explicit producer setup;
# ureq is reviewed. The native SVG optimizer has an attributed Apache grant.
FORBIDDEN_DEPS = ["reqwest", "hyper", "cached", "scour"]


failures: list[str] = []


def check(label: str, ok: bool, detail: str = "") -> None:
    """Print one PASS/FAIL line and collect the label on failure."""
    print(f"{'PASS' if ok else 'FAIL'}  {label}" + (f"  ({detail})" if detail else ""))
    if not ok:
        failures.append(label)


def lock_packages(lock_text: str) -> list[tuple[str, str]]:
    """Parse ``(name, version)`` pairs from every ``[[package]]`` stanza."""
    return re.findall(r'\[\[package\]\]\nname = "([^"]+)"\nversion = "([^"]+)"', lock_text)


def civil_time_dependency_errors(root: Path = WORKSPACE) -> list[str]:
    """Require the reviewed production clock and checked host-service owners.

    Inspect normal dependency tables so a matching development or target-only
    declaration cannot replace the shipping edge. Chrono supplies UTC clocks;
    Core owns the native local-wall ABI through its libc edge.
    """
    expected = (
        ("Cargo.toml", "chrono", {
            "version": "0.4", "default-features": False,
            "features": ["std", "now", "serde"],
        }),
        ("crates/cli/Cargo.toml", "chrono", {
            "version": "0.4", "default-features": False,
            "features": ["std", "now"],
        }),
        ("Cargo.toml", "libc", "0.2"),
    )
    manifests = {
        relative: tomllib.loads((root / relative).read_text())
        for relative, _name, _declaration in expected
    }
    return [
        f"civil-time production dependency differs: {relative}: {name}"
        for relative, name, declaration in expected
        if manifests[relative].get("dependencies", {}).get(name) != declaration
    ]


def main() -> int:
    notice_failures = license_file_failures()
    check("exact upstream license/notice identities", not notice_failures,
          "; ".join(notice_failures))
    lock_text = (WORKSPACE / "Cargo.lock").read_text(encoding="utf-8")
    locked = lock_packages(lock_text)
    locked_map: dict[str, str] = {}
    for name, version in locked:
        locked_map.setdefault(name, version)

    for rel, name, fragment, version, _license, role in DIRECT_DEPS:
        text = (WORKSPACE / rel).read_text(encoding="utf-8")
        check(f"manifest declares [{role}]", fragment in text, f"{rel}: {name}")
        check(
            f"lock pins {name}=={version}",
            locked_map.get(name) == version,
            locked_map.get(name, "missing"),
        )

    civil_time_errors = civil_time_dependency_errors()
    check("civil-time production dependency ownership", not civil_time_errors,
          "; ".join(civil_time_errors))

    check("no Swiss packages in lock", not any("swiss" in name.lower() for name, _ in locked), "Cargo.lock")
    recorded = sorted(LOCKED)
    # `syn` intentionally appears twice (2.0.119 + 3.0.6); keep duplicates.
    actual_multiset = sorted(
        (n, v) for n, v in locked if not n.startswith("kerykeion")
    )
    check(
        "locked inventory matches the recorded set exactly",
        actual_multiset == recorded,
        f"lock={len(actual_multiset)} recorded={len(recorded)}; "
        f"extra={sorted(set(actual_multiset) - set(recorded))[:5]} "
        f"missing={sorted(set(recorded) - set(actual_multiset))[:5]}; "
        "review active dependency policy explicitly; retain original notices",
    )

    try:
        meta_raw = subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--offline", "--locked"],
            check=True,
            capture_output=True,
            cwd=WORKSPACE,
        ).stdout
    except (subprocess.CalledProcessError, FileNotFoundError) as exc:
        check("cargo metadata --offline readable", False, str(exc))
        print(f"--- {len(failures)} failure(s) ---")
        return 1
    meta = json.loads(meta_raw)
    live_licenses: dict[tuple[str, str], str | None] = {}
    for pkg in meta["packages"]:
        if pkg["name"].startswith("kerykeion"):
            continue
        live_licenses[(pkg["name"], pkg["version"])] = pkg.get("license")
    check(
        "metadata covers every locked package",
        set(live_licenses) == set(recorded),
        f"meta={len(live_licenses)} recorded={len(recorded)}",
    )
    for key in recorded:
        live = live_licenses.get(key)
        check(f"license declared for {key[0]}=={key[1]}", bool(live), str(live))
        if key in LICENSES:
            check(
                f"license recorded for {key[0]}=={key[1]}",
                live == LICENSES[key],
                f"live={live}",
            )
    actual_copyleft = {key: lic for key, lic in live_licenses.items() if lic not in PERMISSIVE_LICENSES}
    check("reviewed copyleft engines and permissive alternatives", actual_copyleft == APPROVED_COPYLEFT,
          str(sorted(actual_copyleft)))
    live_sources = {(pkg["name"], pkg["version"]): pkg["source"] for pkg in meta["packages"]
                    if (pkg["name"], pkg["version"]) in LICENSES}
    check("immutable dependency sources match the reviewed snapshot", live_sources == SOURCES)
    backend = (WORKSPACE / "src/backend/libephemeris/mod.rs").read_text(encoding="utf-8")
    check("engine identity names the reviewed revision",
          f'"libephemeris-core/{locked_map["libephemeris-core"]}@{ENGINE_REVISION}"' in backend,
          ENGINE_REVISION)

    for rel, fragment, role in PACKAGE_META:
        text = (WORKSPACE / rel).read_text(encoding="utf-8")
        check(f"package metadata [{role}]", fragment in text, rel)

    for rel in NOTICE_FILES:
        check(f"notice ships [{rel}]", (WORKSPACE / rel).is_file(), rel)

    vendored = sorted(
        str(p.relative_to(WORKSPACE))
        for p in WORKSPACE.rglob("*")
        if p.is_file()
        and p.suffix in DATA_SUFFIXES
        and "target" not in p.parts
    )
    check("no ephemeris data vendored in-repo", not vendored, str(vendored[:5]))

    manifests = [
        (WORKSPACE / rel).read_text(encoding="utf-8")
        for rel in (
            "Cargo.toml",
            "crates/cli/Cargo.toml",
        )
    ]
    for dep in FORBIDDEN_DEPS:
        in_manifest = any(f'"{dep}"' in text or f"{dep} =" in text for text in manifests)
        in_lock = dep in locked_map
        check(f"no {dep} in manifests+lock", not in_manifest and not in_lock, dep)

    print(f"--- {len(failures)} failure(s) ---")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
