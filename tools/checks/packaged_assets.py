#!/usr/bin/env python3
"""Check embedded rendering resources, notices and transport trust roots.

Verify embedded resources against their manifest, preserve license and trust
root provenance, and keep ephemeris data and development fixtures out of
production artifacts.
"""

from __future__ import annotations

import hashlib
import json
import re
import sys
import tomllib
from pathlib import Path

WORKSPACE = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(WORKSPACE))
from tools.rust_core.architecture import rust_production_text

# (asset relpath, include_str fragment in src/rendering/chart_assets.rs).
RESOURCES: list[tuple[str, str]] = [
    ("assets/templates/chart.xml", "/assets/templates/chart.xml"),
    ("assets/templates/modern_wheel.xml", "/assets/templates/modern_wheel.xml"),
    ("assets/templates/wheel_only.xml", "/assets/templates/wheel_only.xml"),
    ("assets/templates/aspect_grid_only.xml", "/assets/templates/aspect_grid_only.xml"),
    ("assets/themes/classic.css", "/assets/themes/classic.css"),
    ("assets/themes/dark.css", "/assets/themes/dark.css"),
    ("assets/themes/black-and-white.css", "/assets/themes/black-and-white.css"),
    ("assets/NOTICE", "/assets/NOTICE"),
    ("assets/licenses/NotoSans-OFL.txt", "/assets/licenses/NotoSans-OFL.txt"),
    ("assets/licenses/NotoSansSymbols2-OFL.txt",
     "/assets/licenses/NotoSansSymbols2-OFL.txt"),
]

TEMPLATE_PLACEHOLDERS = ("$stringTitle", "$stringDescription", "$color_style_tag")
GLYPH_COMMENT = "<!--- This file is part of Kerykeion. Chart glyphs:"

TRANSPORT_ROOT_LICENSE = "assets/licenses/rust/webpki-roots-1.0.9/LICENSE.txt"
TRANSPORT_ROOT_ARCHIVE_SHA256 = "7dcd9d09a39985f5344844e66b0c530a33843579125f23e21e9f0f220850f22a"
UREQ_ARCHIVE_SHA256 = "02d1a66277ed75f640d608235660df48c8e3c19f3b4edb6a263315626cc3c01d"
ROOT_COMPAT_ARCHIVE_SHA256 = "521bc38abb08001b01866da9f51eb7c5d647a19260e00054a8c7fd5f9e57f7a9"
TRANSPORT_ROOT_LICENSE_SHA256 = "e271993808fec50ab29350b39539cdec611a9103f827e0aa26d61da70e2d33f8"
SOURCE_NOTICE_SHA256 = "fc676f76db6891e5182c921332e30f041333eceaac32fb49e4a3550d9332f57a"

# (data_setup.rs fragment, role).
DATA_DECLS: list[tuple[str, str]] = [
    ('GITHUB_BASE: &str = "https://raw.githubusercontent.com/aloistr/swisseph/master/ephe"',
     "upstream mirror base"),
    ('"seas_18.se1", "semo_18.se1", "sepl_18.se1", "sefstars.txt"',
     "four main files"),
    ('("ast136", "s136108s.se1")', "asteroid/TNO manifest head"),
    ('("ast90", "se90482s.se1")', "asteroid/TNO manifest tail"),
    ('EPHE_PATH_ENV: &str = "KERYKEION_EPHE_PATH"', "ephemeris path override"),
    ('".kerykeion"', "default ~/.kerykeion target"),
]

failures: list[str] = []


def check(label: str, ok: bool, detail: str = "") -> None:
    """Print one PASS/FAIL line and collect the label on failure."""
    print(f"{'PASS' if ok else 'FAIL'}  {label}" + (f"  ({detail})" if detail else ""))
    if not ok:
        failures.append(label)


def asset_records(source: str) -> dict[str, tuple[int, str]]:
    """Read each resource path, length and digest from the Rust manifest."""
    entries = re.findall(
        r'local_path: "([^"]+)",\s+source_path: "[^"]+",\s+'
        r'byte_len: (\d+),\s+sha256: "([0-9a-f]{64})",',
        source,
    )
    records = {path: (int(size), digest) for path, size, digest in entries}
    if len(records) != len(entries):
        raise ValueError("duplicate paths in the embedded asset manifest")
    return records


def transport_root_asset_failures(root: Path) -> list[str]:
    """Check upstream HTTP/root identity and original notices without TLS execution.

    The library uses the registry client's public-root dependency directly.
    Require its reviewed source/archive, dependency chain and TLS feature; no
    generated PEM, copied engine or local certificate-loader policy is admitted.
    """
    failed: list[str] = []

    def read(relative: str) -> bytes:
        try:
            return (root / relative).read_bytes()
        except OSError:
            failed.append(f"missing transport-root input: {relative}")
            return b""

    try:
        manifest = tomllib.loads(read("Cargo.toml").decode("utf-8"))
        if manifest.get("dependencies", {}).get("ureq") != {
                "version": "2.12", "default-features": False, "features": ["tls"]}:
            failed.append("GeoNames must consume the reviewed upstream TLS client")
        if "ureq" in manifest.get("patch", {}).get("crates-io", {}):
            failed.append("local HTTP engine patch must remain absent")
        lock = tomllib.loads(read("Cargo.lock").decode("utf-8"))
        expected = {
            ("ureq", "2.12.1"): (UREQ_ARCHIVE_SHA256, "webpki-roots 0.26.11"),
            ("webpki-roots", "0.26.11"): (
                ROOT_COMPAT_ARCHIVE_SHA256, "webpki-roots 1.0.9"),
            ("webpki-roots", "1.0.9"): (
                TRANSPORT_ROOT_ARCHIVE_SHA256, "rustls-pki-types"),
        }
        for key, (checksum, dependency) in expected.items():
            packages = [row for row in lock.get("package", [])
                        if (row.get("name"), row.get("version")) == key]
            if (len(packages) != 1
                    or packages[0].get("source") != "registry+https://github.com/rust-lang/crates.io-index"
                    or packages[0].get("checksum") != checksum
                    or dependency not in packages[0].get("dependencies", [])):
                failed.append(f"upstream HTTP/root source or archive differs: {key}")
    except (UnicodeError, tomllib.TOMLDecodeError):
        failed.append("malformed HTTP/root manifest or lock input")

    try:
        inventory = json.loads(read("validation/dependencies/packaged-license-files.json"))
        licenses = [row for row in inventory.get("packages", [])
                    if (row.get("name"), row.get("version")) == ("webpki-roots", "1.0.9")]
        expected_file = {"upstream_file": "LICENSE", "file": TRANSPORT_ROOT_LICENSE,
                         "sha256": TRANSPORT_ROOT_LICENSE_SHA256}
        if (len(licenses) != 1 or licenses[0].get("declared_license") != "CDLA-Permissive-2.0"
                or licenses[0].get("source") != "registry+https://github.com/rust-lang/crates.io-index"
                or licenses[0].get("standalone_grant_present") is not True
                or licenses[0].get("files") != [expected_file]):
            failed.append("transport-root original license inventory differs")
    except (UnicodeError, json.JSONDecodeError):
        failed.append("malformed transport-root license inventory")
    if hashlib.sha256(read(TRANSPORT_ROOT_LICENSE)).hexdigest() != TRANSPORT_ROOT_LICENSE_SHA256:
        failed.append("transport-root original license bytes differ")

    notice = read("assets/NOTICE")
    if len(notice) != 4898 or hashlib.sha256(notice).hexdigest() != SOURCE_NOTICE_SHA256:
        failed.append("original Source NOTICE must remain byte-identical")
    local = read("assets/LOCAL-NOTICE.txt").decode("utf-8", errors="replace")
    if ("webpki-roots 1.0.9" not in local or "ureq 2.12.1" not in local
            or "CDLA-Permissive-2.0" not in local or TRANSPORT_ROOT_LICENSE not in local):
        failed.append("transport-root local attribution is incomplete")
    try:
        project = tomllib.loads(read("pyproject.toml").decode("utf-8"))
        includes = project.get("tool", {}).get("maturin", {}).get("include", [])
        for pattern in ("assets/LOCAL-NOTICE.txt", "assets/licenses/rust/**/*"):
            if (pattern not in includes
                    or pattern not in project.get("project", {}).get("license-files", [])):
                failed.append(f"transport-root notice/license packaging is missing: {pattern}")
    except (UnicodeError, tomllib.TOMLDecodeError):
        failed.append("malformed transport-root packaging configuration")
    return failed


EMBED = re.compile(
    r'include_(?:str|bytes)!\(\s*(?:"(?P<relative>[^"\n]+)"|'
    r'concat!\(\s*env!\("CARGO_MANIFEST_DIR"\)\s*,\s*"/(?P<manifest>[^"\n]+)"\s*,?\s*\))\s*\)'
)
TEST_MODULE = re.compile(
    r'(?m)((?:^[ \t]*#\[[^\n]*\]\s*\n)+)^[ \t]*(?:pub(?:\([^)]*\))? )?mod (\w+);'
)


def dev_fixture_failures(root: Path) -> list[str]:
    """Find direct or manifest-relative includes that escape package boundaries."""
    sources = {file: file.read_text(encoding="utf-8") for file in sorted((root / "src").rglob("*.rs"))}
    test_roots = set()
    for file, text in sources.items():
        for attrs, name in TEST_MODULE.findall(text):
            if "#[cfg(test)]" not in attrs:
                continue
            custom = re.search(r'#\[path = "([^"]+)"\]', attrs)
            if custom:
                candidates = [(file.parent / custom[1]).resolve()]
            else:
                parent = file.parent if file.name in {"lib.rs", "mod.rs"} else file.with_suffix("")
                candidates = [parent / (name + ".rs"), parent / name / "mod.rs"]
            for path in candidates:
                if path in sources:
                    test_roots.add(path)
                    test_roots.add(path.parent if path.name == "mod.rs" else path.with_suffix(""))

    resources = {(root / rel).resolve() for rel, _ in RESOURCES}
    fixtures = (root / "validation").resolve()
    asset_file = root / "src/rendering/chart_assets.rs"
    failures = []
    for file, text in sources.items():
        production = rust_production_text(text)
        test_file = any(file.is_relative_to(path) for path in test_roots)
        for match in EMBED.finditer(text):
            manifest, relative = match["manifest"], match["relative"]
            target = (root / manifest if manifest else file.parent / relative).resolve()
            if file == asset_file and target in resources:
                continue
            line_start = text.rfind("\n", 0, match.start()) + 1
            doc = text[line_start:match.start()].lstrip().startswith(("///", "//!"))
            inline_test = not production[match.start():match.end()].strip()
            if target.is_file() and target.is_relative_to(fixtures) and (test_file or doc or inline_test):
                continue
            line = text.count("\n", 0, match.start()) + 1
            failures.append(f"{file.relative_to(root)}:{line}:{manifest or relative}")
    return failures


def main() -> int:
    assets_src = (WORKSPACE / "src/rendering/chart_assets.rs").read_text(encoding="utf-8")

    for rel, fragment in RESOURCES:
        path = WORKSPACE / rel
        check(f"resource ships [{rel}]", path.is_file(), rel)
        check(f"resource embedded [{rel}]", fragment in assets_src, "chart_assets.rs")

    recorded = asset_records(assets_src)
    check("manifest covers every shipped resource",
          set(recorded) == {rel for rel, _ in RESOURCES},
          f"manifest={len(recorded)}")
    for rel, _ in RESOURCES:
        path = WORKSPACE / rel
        if path.is_file():
            contents = path.read_bytes()
            check(f"manifest length and digest match [{rel}]",
                  recorded.get(rel) == (len(contents), hashlib.sha256(contents).hexdigest()))

    for rel, _ in RESOURCES:
        if rel.startswith("assets/templates/"):
            text = (WORKSPACE / rel).read_text(encoding="utf-8")
            check(f"template provenance+placeholders [{Path(rel).name}]",
                  text.startswith(GLYPH_COMMENT)
                  and all(k in text for k in TEMPLATE_PLACEHOLDERS),
                  Path(rel).name)
    for rel, _ in RESOURCES:
        if rel.startswith("assets/themes/"):
            text = (WORKSPACE / rel).read_text(encoding="utf-8")
            check(f"theme variable sheet [{Path(rel).name}]",
                  text.startswith(":root {")
                  and "--kerykeion-chart-color-paper-0" in text,
                  Path(rel).name)

    ofl_a = (WORKSPACE / "assets/licenses/NotoSans-OFL.txt").read_text(encoding="utf-8")
    ofl_b = (WORKSPACE / "assets/licenses/NotoSansSymbols2-OFL.txt").read_text(
        encoding="utf-8")
    check("OFL texts carry the license header",
          "SIL Open Font License, Version 1.1" in ofl_a
          and "SIL Open Font License, Version 1.1" in ofl_b)
    check("OFL texts cover distinct font projects", ofl_a != ofl_b)
    notice = (WORKSPACE / "assets/NOTICE").read_text(encoding="utf-8")
    check("NOTICE records glyph provenance",
          "Symbola" in notice and "Noto Sans Symbols 2" in notice
          and "Noto Sans" in notice and "Clean-room" in notice)
    lic = (WORKSPACE / "LICENSE").read_text(encoding="utf-8")
    check("LICENSE carries the AGPL grant",
          "GNU AFFERO GENERAL PUBLIC LICENSE" in lic, "LICENSE")

    setup_src = (WORKSPACE / "src/backend/data_setup.rs").read_text(encoding="utf-8")
    for fragment, role in DATA_DECLS:
        check(f"data manifest declares [{role}]", fragment in setup_src,
              "data_setup.rs")

    vendored = sorted(
        str(p.relative_to(WORKSPACE))
        for p in WORKSPACE.rglob("*")
        if p.is_file()
        and (p.suffix in (".se1", ".se2", ".bsp") or p.name == "sefstars.txt")
        and "target" not in p.parts
    )
    check("no ephemeris/catalog data vendored in-repo", not vendored,
          str(vendored[:5]))

    bad = dev_fixture_failures(WORKSPACE)
    check("reference fixtures stay dev-only (cfg-test/doctest)", not bad, str(bad[:5]))

    root_failures = transport_root_asset_failures(WORKSPACE)
    check("upstream HTTP roots retain source/license/packaging integrity",
          not root_failures, "; ".join(root_failures))

    print(f"--- {len(failures)} failure(s) ---")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
