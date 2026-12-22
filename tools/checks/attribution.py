#!/usr/bin/env python3
"""Verify shipped source grants, license compatibility and asset notices.

Compare required grant and notice bytes with the reviewed digests. Check
source attribution and resolve the frozen dependency graph offline.
"""

from __future__ import annotations

import hashlib
import json
import re
import subprocess
import sys
import tomllib
from pathlib import Path

WORKSPACE = Path(__file__).resolve().parents[2]

MANIFESTS = (
    "Cargo.toml", "crates/backend-libephemeris/Cargo.toml",
    "crates/cli/Cargo.toml", "crates/python/Cargo.toml",
    "crates/cli-accelerate-loader/Cargo.toml",
)

AGPL_MARKERS = (
    "GNU AFFERO GENERAL PUBLIC LICENSE",
    "Version 3, 19 November 2007",
    "TERMS AND CONDITIONS",
    "END OF TERMS AND CONDITIONS",
    "How to Apply These Terms",
)

OFL_SECTIONS = ("PREAMBLE", "DEFINITIONS", "PERMISSION", "CONDITIONS",
                "TERMINATION", "DISCLAIMER")

# SPDX expressions that may appear on non-workspace packages. Any new
# expression fails loudly so the record is updated deliberately.
from dependency_policy import APPROVED_COPYLEFT, PERMISSIVE_LICENSES

# Exact reviewed attribution, prompts and resource assertions with their
# original grant texts. A filename never exempts other claims in that file.
REVIEWED_LICENSE_SITES = {
    'src/backend/data_setup/vendor_dotenv.rs': ('application', (
        '// SPDX-License-Identifier: AGPL-3.0-only',
        '// Copyright (c) 2025-2026 Giacomo Battaglia',
        '// 37ffb0555b7a9f5083b4f1b6dc1a0f10feeb85fa (AGPL-3.0-only).',
    )),
    'src/platform/ffi/local_time.rs': ('local-time', (
        '// PSF/historical grants in assets/licenses/CPython-3.14.7-LICENSE.txt.',
    )),
    'src/backend/data_setup.rs': ('download', (
        '//! created by Astrodienst AG and distributed under AGPL-3.0, so they must be',
        '/// data files are AGPL-3.0 (Astrodienst AG); the notice applies to those',
        '║  the AGPL-3.0 license.                                              ║\\n\\',
        '║  By downloading these files, you accept the terms of the AGPL-3.0   ║\\n\\',
        '║  License:   https://www.gnu.org/licenses/agpl-3.0.html              ║\\n\\',
        '/// Whether a licence-prompt answer accepts the AGPL-3.0 terms.',
        'pub const LICENSE_PROMPT: &str = "Do you accept the AGPL-3.0 license terms? [y/N] ";',
        'assert!(LICENSE_WARNING.contains("AGPL-3.0"));',
    )),
    'src/backend/data_setup_live.rs': ('download', (
        '&[p.literal("Do you accept the AGPL-3.0 license terms? [y/N] ")],',
    )),
    'src/rendering/chart_assets.rs': ('fonts', (
        '//! files (`NOTICE`, `licenses/NotoSans-OFL.txt`,',
        '//! `licenses/NotoSansSymbols2-OFL.txt`). The files live in `assets/` and are',
        '//! (SIL OFL 1.1) and Noto Sans (SIL OFL 1.1), plus clean-room Kerykeion',
        '/// Symbols 2 and Noto Sans (both SIL OFL 1.1, license texts served by',
        '/// templates must keep this attribution available alongside the OFL texts.',
        '/// upstream `licenses/NotoSans-OFL.txt`.',
        '"/assets/licenses/NotoSans-OFL.txt"',
        '/// the upstream `licenses/NotoSansSymbols2-OFL.txt`.',
        '"/assets/licenses/NotoSansSymbols2-OFL.txt"',
        'local_path: "assets/licenses/NotoSans-OFL.txt",',
        'source_path: "licenses/NotoSans-OFL.txt",',
        'local_path: "assets/licenses/NotoSansSymbols2-OFL.txt",',
        'source_path: "licenses/NotoSansSymbols2-OFL.txt",',
        '"Noto Sans OFL text must carry the license header"',
        '"Noto Sans Symbols 2 OFL text must carry the license header"',
        '"the two OFL texts cover different font projects"',
        '("assets/licenses/NotoSans-OFL.txt", NOTO_SANS_OFL_TEXT.len()),',
        '"assets/licenses/NotoSansSymbols2-OFL.txt",',
    )),
    'tests/api/renderer_detail_contracts.rs': ('fonts', (
        '"licenses/NotoSans-OFL.txt",',
        '"licenses/NotoSansSymbols2-OFL.txt",',
    )),
    'src/rendering/svg_minify.rs': ('svg', (
        '//! Algorithms adapted from svg_polish/Scour, Copyright 2025–present Giacomo',
        '//! Battaglia, Copyright 2010 Jeff Schiller,',
        '//! Copyright 2010 Louis Simard, Copyright 2013–2014 Tavendo GmbH.',
        '//! Licensed under the Apache License, Version 2.0 (the "License"); you may not',
        '//! at <https://www.apache.org/licenses/LICENSE-2.0>. Unless required by law or',
        "/// by the live admission policy. Names follow svg_polish's Apache-2.0 options",
    )),
    'src/rendering/svg_minify/document.rs': ('svg', (
        "//! These passes follow svg_polish/Scour's Apache-2.0 document/default/raster",
    )),
    'src/rendering/svg_minify/dom.rs': ('svg', (
        "//! module's Apache-2.0 attribution. This module uses that optimizer's XML tree,",
    )),
    'src/rendering/svg_minify/gradients.rs': ('svg', (
        "//! Adapted from svg_polish/Scour's Apache-2.0 gradient passes; the parent module",
        "//! retains the copyright and licence notice. Stop offsets use the dependency's",
    )),
    'src/rendering/svg_minify/number.rs': ('svg', (
        "//! The parent's Apache-2.0 attribution covers the shared pass policies.",
    )),
    'src/rendering/svg_minify/rasters.rs': ('svg', (
        "//! Adapted from svg_polish/Scour's Apache-2.0 raster pass; attribution is retained",
    )),
}

# These original bytes are shared with the existing distribution notices; this
# table adds no grant or dependency and makes each admitted site actionable.
REVIEWED_SOURCE_GRANTS = {
    'application': {
        'LICENSE': '5132c7f0475b02c8107a2e0f0363e70423c62d2664ab927e76193226e5e05905',
    },
    'float-power': {
        'assets/licenses/CPython-3.12.13-LICENSE.txt': '3b2f81fe21d181c499c59a256c8e1968455d6689d269aa85373bfb6af41da3bf',
    },
    'local-time': {
        'assets/licenses/CPython-3.14.7-LICENSE.txt': 'b0e25a78cffb43f4d92de8b61ccfa1f1f98ecbc22330b54b5251e7b6ba010231',
    },
    'download': {
        'LICENSE': '5132c7f0475b02c8107a2e0f0363e70423c62d2664ab927e76193226e5e05905',
        'assets/licenses/SwissEphemeris-LICENSE.txt': 'b6345743292c516d07799dfad46f1a641e5270da2160cc4d6bd54594d6faa991',
    },
    'fonts': {
        'assets/licenses/NotoSans-OFL.txt': '4bcd2048d7290dab388dae758e5b2f9a1cc66822e619257d4372ad9e5087ef70',
        'assets/licenses/NotoSansSymbols2-OFL.txt': '5e04a224d33901175b4efa8b8276b2b87830939f46697b51efea416cab2268ae',
    },
    'svg': {
        'assets/licenses/SvgPolish-LICENSE.txt': 'c71d239df91726fc519c6eb72d318ec65820627232b2f796219e87dcf35d0ab4',
        'assets/licenses/SvgPolish-NOTICE.txt': '336e6d85f6cb00e10bfd7c8af2f6df3efc1764cf7985c1be1319ab48f037fe55',
    },
    'cache': {
        'assets/licenses/requests-cache-1.3.3-LICENSE': '1aedf075663a232d425816b8b6c6c852e7e7976b5f98b968643162ec593d0b69',
        'assets/licenses/url-normalize-3.0.1-LICENSE': 'c7cbebc0c12ff2344959f1f5e39b17becd155388cfada571dbb1d0cd29fbc23e',
    },
    'urllib3': {
        'assets/licenses/urllib3-2.8.0-LICENSE.txt': '130e3a64d5fdd5d096a752694634a7d9df284469de86e5732100268041e3d686',
    },
    'requests': {
        'assets/licenses/requests-2.34.2-LICENSE': '09e8a9bcec8067104652c168685ab0931e7868f9c8284b66f5ae6edae5f1130b',
        'assets/licenses/requests-2.34.2-NOTICE': 'f5110972dedad2b4e9d314518daf3b7d72d6e02e499acd802181de6f74571dcc',
    },
}
LICENSE_WORD = re.compile(
    r"\b(MIT|Apache|GPL|LGPL|AGPL|OFL|BSD|ISC|MPL|PSF|Unlicense|"
    r"copyright|\(c\))\b",
    re.IGNORECASE,
)
SPDX_RE = re.compile(r"SPDX-License-Identifier:\s*(\S+)")

failures: list[str] = []


def check(label: str, ok: bool, detail: str = "") -> None:
    """Print one PASS/FAIL line and collect the label on failure."""
    print(f"{'PASS' if ok else 'FAIL'}  {label}" + (f"  ({detail})" if detail else ""))
    if not ok:
        failures.append(label)


def unreviewed_license_mentions(relative: str, source: str) -> list[int]:
    """Return only unreviewed literal sites, including inside attributed files.

    Exact stripped lines tolerate indentation changes, not grant edits or
    relocation to unrelated owners. This does not classify crate licensing;
    manifests, locked metadata and original legal files retain those checks.
    """
    reviewed = REVIEWED_LICENSE_SITES.get(relative)
    allowed = reviewed[1] if reviewed else ()
    return [number for number, line in enumerate(source.splitlines(), 1)
            if LICENSE_WORD.search(line) and line.strip() not in allowed]


def source_grant_failures(root: Path) -> list[str]:
    """Check the complete original legal bytes supporting each admitted site.

    Missing or changed grant/notice text fails; no source, asset or dependency
    hash is regenerated and no legal certification is inferred from this gate.
    """
    failed = []
    for group, files in REVIEWED_SOURCE_GRANTS.items():
        for relative, expected in files.items():
            path = root / relative
            if not path.is_file() or hashlib.sha256(path.read_bytes()).hexdigest() != expected:
                failed.append(f"{group}:{relative}")
    return failed


def main() -> int:
    lic = (WORKSPACE / "LICENSE").read_text(encoding="utf-8")
    check("LICENSE is a full text, not a stub", len(lic) > 30_000,
          f"bytes={len(lic)}")
    for marker in AGPL_MARKERS:
        check(f"LICENSE carries [{marker}]", marker in lic, "LICENSE")

    for rel in MANIFESTS:
        with open(WORKSPACE / rel, "rb") as fh:
            manifest = tomllib.load(fh)
        pkg = manifest.get("package", {})
        check(f"manifest license is AGPL-3.0-only [{rel}]",
              pkg.get("license") == "AGPL-3.0-only",
              str(pkg.get("license")))
        publication = ["crates-io"] if rel == "Cargo.toml" else False
        check(f"manifest has reviewed publication policy [{rel}]",
              pkg.get("publish") == publication, f"publish={pkg.get('publish')!r}")
        check(f"manifest has no license-file indirection [{rel}]",
              not any(k in pkg for k in ("license-file", "license-text")),
              rel)

    for name in ("CPython-3.12.13-LICENSE.txt", "CPython-3.14.7-LICENSE.txt"):
        original = WORKSPACE / "assets/licenses" / name
        packaged = WORKSPACE / "cli/licenses" / name
        check(f"CLI host-time grant retained [{name}]",
              packaged.is_file() and packaged.read_bytes() == original.read_bytes())
    notice = (WORKSPACE / "assets/NOTICE").read_text(encoding="utf-8")
    for name in ("Symbola", "Noto Sans Symbols 2", "Noto Sans", "Clean-room"):
        check(f"NOTICE names [{name}]", name in notice, "assets/NOTICE")
    for ref in ("licenses/NotoSans-OFL.txt", "licenses/NotoSansSymbols2-OFL.txt"):
        check(f"NOTICE points at [{Path(ref).name}]", ref in notice,
              "assets/NOTICE")

    ofl_a = (WORKSPACE / "assets/licenses/NotoSans-OFL.txt").read_text(
        encoding="utf-8")
    ofl_b = (WORKSPACE / "assets/licenses/NotoSansSymbols2-OFL.txt").read_text(
        encoding="utf-8")
    for label, text in (("NotoSans-OFL", ofl_a), ("NotoSansSymbols2-OFL", ofl_b)):
        check(f"OFL header [{label}]",
              "SIL Open Font License, Version 1.1" in text, label)
        for section in OFL_SECTIONS:
            check(f"OFL section {section} [{label}]", section in text, label)
        check(f"OFL copyright names Noto [{label}]",
              "Copyright" in text and "Noto Project Authors" in text, label)
    check("OFL texts cover distinct font projects", ofl_a != ofl_b)

    assets_src = (WORKSPACE / "src/rendering/chart_assets.rs").read_text(encoding="utf-8")
    for const in ("NOTICE_TEXT", "NOTO_SANS_OFL_TEXT",
                  "NOTO_SANS_SYMBOLS2_OFL_TEXT"):
        check(f"OFL/NOTICE text ships embedded [{const}]", const in assets_src,
              "chart_assets.rs")

    roots = [WORKSPACE / d for d in ("src", "crates", "tests", "examples")]
    stray: list[str] = []
    bad_spdx: list[str] = []
    for root in roots:
        if not root.is_dir():
            continue
        for rs in sorted(root.rglob("*.rs")):
            rel = str(rs.relative_to(WORKSPACE))
            source = rs.read_text(encoding="utf-8")
            stray.extend(f"{rel}:{number}"
                         for number in unreviewed_license_mentions(rel, source))
            for i, line in enumerate(source.splitlines(), start=1):
                for ident in SPDX_RE.findall(line):
                    if ident != "AGPL-3.0-only":
                        bad_spdx.append(f"{rel}:{i}:{ident}")
    grant_failures = source_grant_failures(WORKSPACE)
    check("reviewed source attribution retains original grant/notice bytes",
          not grant_failures, str(grant_failures))
    check("no other Rust source claims a license", not stray, str(stray[:5]))
    check("every SPDX identifier is AGPL-3.0-only", not bad_spdx,
          str(bad_spdx[:5]))

    readme = (WORKSPACE / "README.md").read_text(encoding="utf-8")
    check("README carries the license section",
          "## License" in readme and "AGPL" in readme and "LICENSE" in readme,
          "README.md")

    # The public repository already carries these documents. Preserve the
    # exact texts from the 6.1.2 parent alongside the distribution's AGPL grant.
    public_documents = {
        "LICENSING.md": "6f456773a73cabdfcc9a9a4c2d588d5e7130df31102d612cff6885e115984368",
        "COMMERCIAL-LICENSE.md": "556cef51f12de0696dbc8ca770accd37ad326a1cd1dffebed8049736dde45367",
    }
    for name, expected in public_documents.items():
        path = WORKSPACE / name
        check(f"original public licensing document [{name}]",
              path.is_file() and hashlib.sha256(path.read_bytes()).hexdigest() == expected, name)

    proc = subprocess.run(
        ["cargo", "metadata", "--offline", "--locked", "--format-version", "1"],
        capture_output=True, text=True, cwd=WORKSPACE, check=False)
    check("offline cargo metadata resolves", proc.returncode == 0,
          f"rc={proc.returncode}")
    if proc.returncode != 0:
        print(f"--- {len(failures)} failure(s) ---")
        return 1
    meta = json.loads(proc.stdout)
    members = set(meta["workspace_members"])
    by_id = {p["id"]: p for p in meta["packages"]}
    member_pkgs = [by_id[mid] for mid in members]
    check("workspace members all AGPL-3.0-only",
          all(p.get("license") == "AGPL-3.0-only" for p in member_pkgs),
          f"members={len(member_pkgs)}")
    undeclared = sorted(f"{p['name']} {p['version']}"
                        for p in meta["packages"] if not p.get("license"))
    check("every resolved package declares a license", not undeclared,
          str(undeclared[:5]))
    copyleft = {(p["name"], p["version"]): p["license"] for p in meta["packages"]
                if p["id"] not in members and p.get("license") not in PERMISSIVE_LICENSES}
    check("reviewed copyleft engines and permissive alternatives", copyleft == APPROVED_COPYLEFT,
          str(sorted(copyleft)))
    check("retired swisseph-rs is absent",
          not any(p["name"] == "swisseph-rs" for p in meta["packages"]),
          "swisseph-rs")

    print(f"--- {len(failures)} failure(s) ---")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
