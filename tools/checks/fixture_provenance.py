#!/usr/bin/env python3
"""Check that reference generators and fixture directories record their origin.

Each directory identifies the pinned source and the engine used, or documents
that the generator is independent of ephemeris data. Large fixture sets carry
a justification. This check reads source and fixture metadata without running
the generators.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

PIN = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"
WORKSPACE = Path(__file__).resolve().parents[2]
TOOLS_DIR = WORKSPACE / "tools" / "reference"
VALIDATION_DIR = WORKSPACE / "validation" / "references"

# Reference dirs over 512000 bytes: one-line distinct-behavior justification.
LARGE_JUST: dict[str, str] = {
    "reference-ephemeris-series-transits": "11 files: DST-safe ephemeris grids + 57 refined transit events across polar/BCE/DST cases.",
    "reference-side-grids-i18n": "2 files: 10-language side-grid + house-comparison matrices, byte-exact i18n.",
    "reference-report": "39 files: 19 report/section types incl. techniques, bounded gallery not a sweep.",
    "reference-astro-cartography": "7 files: full planet/latitude sampling grids, tropical + sidereal geometry.",
    "reference-dual": "2 files: dual-wheel geometry + aspects for one input pair over two render paths.",
    "reference-cli-call-annotations": "2 files: 592-parameter live annotation tables, static registry not an engine sweep.",
}

SIZE_LIMIT = 512_000

failures: list[str] = []


def check(label: str, ok: bool, detail: str = "") -> None:
    print(f"{'PASS' if ok else 'FAIL'}  {label}" + (f"  ({detail})" if detail else ""))
    if not ok:
        failures.append(label)


def out_dir_of(script: Path) -> str | None:
    """Return the ``reference-*`` directory a dump script writes to.

    Matches the ``reference-...`` string literal on the ``OUT_DIR`` line,
    which covers both the plain-string and the ``ROOT / "validation" / ...``
    assignment shapes used across all recorded generators.
    """
    txt = script.read_text(encoding="utf-8")
    m = re.search(r'(?:(?:OUT_DIR|OUT|directory)\s*=|default\s*=\s*Path\()\s*.*?["\'](?:validation/references/)?(reference-[^"\']+)["\']', txt)
    return m.group(1) if m else None


def main() -> int:
    dumps = sorted(TOOLS_DIR.glob("dump_*_reference.py"))
    refs = sorted(p for p in VALIDATION_DIR.glob("reference-*") if p.is_dir())
    check("reference generators present", bool(dumps))
    check("reference directories present", bool(refs))

    mapping: dict[str, str] = {}
    for script in dumps:
        target = out_dir_of(script)
        check(f"generator maps {script.name}", target is not None)
        if target is not None:
            mapping[script.name] = target
    mapped_dirs = set(mapping.values())
    for ref in refs:
        check(f"reference dir covered {ref.name}", ref.name in mapped_dirs)
    # dump_cli_subject_sampling intentionally feeds reference-cli-series.
    check(
        "sampling feeds series",
        mapping.get("dump_cli_subject_sampling_reference.py") == "reference-cli-series",
    )

    n_engine = 0
    n_pure = 0
    for script in dumps:
        txt = script.read_text(encoding="utf-8")
        target = mapping.get(script.name)
        if target is None:
            continue
        # ENGINE means the generator really runs the pinned stack
        # (``import libephemeris``); a prose mention of the sealed-network
        # build (e.g. dump_cli_call_targets_reference.py) stays PURE.
        is_engine = "import libephemeris" in txt
        if is_engine:
            n_engine += 1
        else:
            n_pure += 1
        prov_json = VALIDATION_DIR / target / "provenance.json"
        prov_txt = VALIDATION_DIR / target / "provenance.txt"
        prov_manifest = VALIDATION_DIR / target / "manifest.json"
        # reference-context carries its pin/backend record inside
        # manifest.json ("provenance" key) instead of a provenance file.
        if prov_json.is_file():
            prov_path = prov_json
        elif prov_txt.is_file():
            prov_path = prov_txt
        elif target == "reference-context" and prov_manifest.is_file():
            prov_path = prov_manifest
        else:
            prov_path = prov_json
        check(f"provenance exists {target}", prov_path.is_file(), script.name)
        if not prov_path.is_file():
            continue
        prov = prov_path.read_text(encoding="utf-8")
        check(f"provenance pins {target}", PIN in prov, prov_path.name)
        lowered = prov.lower()
        if is_engine:
            check(
                f"engine identity {target}",
                "libephemeris" in lowered,
                prov_path.name,
            )
        else:
            check(
                f"pure no-engine record {target}",
                any(
                    tag in lowered
                    for tag in (
                        "none",
                        "no backend",
                        "no ephemeris",
                        "pure",
                        "synthetic",
                        "isolated exec",
                        "typing-only",
                        "string",
                        "no network",
                        "stub",
                        "raise if touched",
                        "no backend import",
                        "exec-ed",
                        "ast-extracted",
                        "ast-mirrored",
                        "git show",
                    )
                ),
                prov_path.name,
            )
        check(
            f"no swiss source engine {target}",
            not re.search(
                r'"(python_backend|engine|backend)"\s*:\s*"[^"]*swiss',
                prov,
                re.IGNORECASE,
            ),
            prov_path.name,
        )
        # Generators dump from the pin either via the installed pinned stack
        # ("6.0.3") or by reading the read-only checkout ("git show <pin>").
        check(
            f"generator names pin {script.name}",
            ("6.0.3" in txt or PIN in txt or "git show" in txt)
            and "kerykeion" in txt.lower(),
        )
    print(f"--- classes: {n_engine} engine + {n_pure} pure ---")

    for ref in refs:
        total = sum(f.stat().st_size for f in ref.rglob("*") if f.is_file())
        if total > SIZE_LIMIT:
            check(
                f"large fixture justified {ref.name}",
                ref.name in LARGE_JUST,
                f"{total} bytes",
            )
    check(
        "large-justification table covers all oversize dirs",
        all((VALIDATION_DIR / d).is_dir() for d in LARGE_JUST),
        f"{len(LARGE_JUST)} entries",
    )

    print(f"--- {len(failures)} failure(s) ---")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
