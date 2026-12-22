"""Inventory every test suite as REAL or
SYNTHETIC and verify each REAL suite's reference inputs resolve.

Kinds (reported separately, never conflated):
- REAL: the suite compares against pinned Kerykeion 6.0.3 behavior, either
  through a stored fixture under validation/references/reference-*/ (owned Python
  Kerykeion/LibEphemeris outputs with provenance) or through an ephemeral
  pin probe (``git archive``/``git show`` at the pin, expectations embedded
  in the test). Detected by pin-evidence markers in the suite source.
- SYNTHETIC: in-process contract/invariant checks (config lifecycle,
  warning shapes, CLI smoke over the local binary) with no pinned reference.
  These prove orchestration only, never numerical conformance.

Per referenced fixture directory the tool checks:
- the directory exists (absent -> MISSING, fails the run);
- provenance is present (provenance.json, provenance.txt or manifest.json
  with a provenance block) and names the pin (``f7608a1`` / v6.0.3);
  gaps are PENDING (fail only with --strict);
- no stored Swiss reference vectors: nothing under validation/references/reference-*/
  may mention the temporary backend (``swisseph-rs`` / ``.se1``). Swiss
  comparisons stay ephemeral: input manifests and pass/fail counts only.

Failures propagate to the process exit status: exit 1 on any MISSING item
or any REAL suite without pin evidence (0 with --strict also on PENDING).
``--self-test`` exercises the exit contract on synthetic overlay roots.

Usage:
    python3 tools/checks/check_conformance_inventory.py [--root DIR] [--strict]
    python3 tools/checks/check_conformance_inventory.py --self-test
"""

import argparse
import re
import sys
import tempfile
from pathlib import Path

from repository import integration_suites

PIN = "f7608a1"
PIN_TAG = "v6.0.3"

SUITE_DIRS = ("tests", "crates/cli/tests",
              "crates/backend-libephemeris/tests")

PIN_EVIDENCE = re.compile(r"reference-|manifest-|-manifest|f7608a1|git archive|git show|source_pin")
REF_DIR = re.compile(r"validation/((?:references/)?reference-[A-Za-z0-9_\-]+)")
REF_MANIFEST = re.compile(
    r"validation/(references/[A-Za-z0-9_-]+\.json"
    r"|(?:manifests/)?(?:manifest-[A-Za-z0-9_-]+|[A-Za-z0-9_-]+-manifest)\.json)"
)
SWISS_VECTOR = re.compile(r"swisseph-rs|\.se1")


def classify_suite(text):
    """Return 'REAL' when the suite carries pin evidence, else 'SYNTHETIC'."""
    return "REAL" if PIN_EVIDENCE.search(text) else "SYNTHETIC"


def provenance_status(d):
    """Check fixture provenance for a validation directory.

    Returns (state, detail) with state one of 'ok', 'pending'.
    """
    prov_json = d / "provenance.json"
    prov_txt = d / "provenance.txt"
    manifest = d / "manifest.json"
    blob = ""
    if prov_json.exists():
        blob = prov_json.read_text(errors="replace")
    elif prov_txt.exists():
        blob = prov_txt.read_text(errors="replace")
    elif manifest.exists():
        blob = manifest.read_text(errors="replace")
    else:
        return ("pending", "no provenance.json/txt or manifest.json")
    if PIN in blob or PIN_TAG in blob:
        return ("ok", prov_json.name if prov_json.exists() else (
            prov_txt.name if prov_txt.exists() else manifest.name))
    return ("pending", "provenance present but names neither the pin nor v6.0.3")


def check_root(root):
    """Inventory suites under root. Returns (rows, summary).

    The Swiss-ephemeral guard below covers stored fixtures only
    (``validation/references/reference-*/``); docs, manifests and provenance records
    may name the temporary backend without failing the run.
    """
    root = Path(root).resolve()
    rows = []
    missing = []
    pending = []
    for suite in integration_suites(root):
        if not suite.is_file():
            rel = str(suite.relative_to(root))
            missing.append(f"{rel}: declared suite absent")
            rows.append((rel, "SYNTHETIC", [], "MISSING"))
            continue
        text = suite.read_text(errors="replace")
        kind = classify_suite(text)
        refs = sorted(set(REF_DIR.findall(text)) | set(REF_MANIFEST.findall(text)))
        if kind == "REAL" and not refs and "manifest-" not in text and "-manifest" not in text and "git archive" not in text and "git show" not in text:
            # REAL requires a traceable pin input: stored fixture, input
            # manifest or ephemeral probe. A REAL suite with none of
            # these is a classification defect.
            rel = str(suite.relative_to(root))
            missing.append(f"{rel}: REAL without traceable pin input")
            rows.append((rel, kind, [], "MISSING"))
            continue
        states = []
        for include in re.findall(r'include_(?:str|bytes)!\(\s*"([^"]+)"', text):
            target = (suite.parent / include).resolve()
            if not target.is_file():
                missing.append(f"{suite.name}: included {include} absent")
                states.append(f"{include}=MISSING")
        for ref in refs:
            target = root / "validation" / ref
            if not target.exists():
                missing.append(f"{suite.name}: referenced {ref} absent")
                states.append(f"{ref}=MISSING")
                continue
            if target.is_dir():
                state, detail = provenance_status(target)
                states.append(f"{ref}={state}({detail})")
                if state == "pending":
                    pending.append(f"{suite.name}: {ref} {detail}")
            else:
                try:
                    blob = target.read_text(errors="replace")
                except OSError:
                    blob = ""
                if PIN in blob or PIN_TAG in blob:
                    states.append(f"{ref}=ok(manifest)")
                else:
                    states.append(f"{ref}=pending(manifest without pin)")
                    pending.append(f"{suite.name}: {ref} manifest names neither the pin nor v6.0.3")
        if kind == "REAL" and not refs:
            states.append("ephemeral-pin-probe")
        rel = str(suite.relative_to(root))
        verdict = "MISSING" if any(s.endswith("=MISSING") for s in states) else "PASS"
        rows.append((rel, kind, refs, verdict))
    # Swiss-ephemeral guard over stored fixtures (not over docs/manifests).
    swiss_hits = []
    ref_roots = sorted(set((root / "validation" / "references").glob("reference-*"))
                       | set((root / "validation").glob("reference-*")))
    for ref in ref_roots:
        if not ref.is_dir():
            continue
        for path in sorted(ref.rglob("*")):
            if path.is_file():
                try:
                    blob = path.read_text(errors="replace")
                except OSError:
                    continue
                if SWISS_VECTOR.search(blob):
                    swiss_hits.append(str(path.relative_to(root)))
    summary = {
        "suites": len(rows),
        "real": sum(1 for r in rows if r[1] == "REAL"),
        "synthetic": sum(1 for r in rows if r[1] == "SYNTHETIC"),
        "pass": sum(1 for r in rows if r[3] == "PASS"),
        "suite_missing": sum(1 for r in rows if r[3] == "MISSING"),
        "missing": missing,
        "pending": pending,
        "swiss_hits": swiss_hits,
    }
    return rows, summary


def report(rows, summary, out):
    """Print one line per suite plus the summary line and every MISSING, PENDING and SWISS-VECTOR item."""
    for rel, kind, refs, verdict in rows:
        ref_list = ",".join(refs) if refs else "-"
        out(f"{verdict:7} {kind:9} {rel} [{ref_list}]")
    out(f"suites={summary['suites']} real={summary['real']} "
        f"synthetic={summary['synthetic']} pass={summary['pass']} "
        f"suite_missing={summary['suite_missing']} "
        f"missing_items={len(summary['missing'])} "
        f"pending={len(summary['pending'])} "
        f"swiss_vectors={len(summary['swiss_hits'])}")
    for item in summary["missing"]:
        out(f"MISSING: {item}")
    for item in summary["pending"]:
        out(f"PENDING: {item}")
    for item in summary["swiss_hits"]:
        out(f"SWISS-VECTOR: {item}")


def run_check(root, strict):
    """Run the inventory over root. Returns (failed, text).

    Fails on MISSING items, REAL suites without traceable pin input and
    stored Swiss vectors; with strict also on PENDING provenance gaps.
    """
    rows, summary = check_root(root)
    lines = []
    report(rows, summary, lines.append)
    failed = bool(summary["missing"] or summary["swiss_hits"]
                  or rows and summary["suite_missing"])
    if strict and summary["pending"]:
        failed = True
    return failed, "\n".join(lines)


def self_test():
    """Prove the exit contract on synthetic overlay roots. Returns exit code."""
    failures = []

    def make_overlay(suites, fixtures):
        tmp = Path(tempfile.mkdtemp(prefix="core06-selftest-"))
        for suite_dir in SUITE_DIRS:
            (tmp / suite_dir).mkdir(parents=True, exist_ok=True)
        (tmp / "validation").mkdir(exist_ok=True)
        for name, text in suites.items():
            (tmp / name).parent.mkdir(parents=True, exist_ok=True)
            (tmp / name).write_text(text)
        for name, files in fixtures.items():
            d = tmp / "validation" / "references" / name
            d.mkdir(parents=True, exist_ok=True)
            for fname, blob in files.items():
                (d / fname).write_text(blob)
        return tmp

    real_suite = "//! probe f7608a1\nlet x = include_str!(\"../validation/references/reference-demo/cases.json\");"
    # 1. Green overlay: REAL suite + pinned provenance.
    green = make_overlay(
        {"tests/a_conformance.rs": real_suite},
        {"reference-demo": {
            "cases.json": "{}",
            "provenance.json": '{"commit": "f7608a1dee404afc16a440e4bf565eeeec46bcbd"}'}})
    failed_green, _ = run_check(green, strict=False)
    if failed_green:
        failures.append("green overlay should pass")
    flat = make_overlay(
        {"tests/compare_backends.rs":
         '//! probe f7608a1\nconst INPUTS: &str = include_str!("../validation/references/backend-inputs.json");'},
        {},
    )
    inputs = flat / "validation/references/backend-inputs.json"
    inputs.parent.mkdir()
    inputs.write_text('{"commit": "f7608a1dee404afc16a440e4bf565eeeec46bcbd"}')
    failed_flat, _ = run_check(flat, strict=True)
    if failed_flat:
        failures.append("a flat reference file with pinned provenance should pass")
    inputs.unlink()
    failed_flat_missing, _ = run_check(flat, strict=True)
    if not failed_flat_missing:
        failures.append("a missing flat reference file should fail")
    # 2. Missing fixture directory fails.
    missing = make_overlay(
        {"tests/a_conformance.rs": real_suite}, {})
    failed_missing, _ = run_check(missing, strict=False)
    if not failed_missing:
        failures.append("missing fixture should fail")
    # 3. REAL suite without traceable pin input fails.
    no_evidence = make_overlay(
        {"tests/a_conformance.rs": "//! parity with f7608a1\n#[test] fn t() {}"}, {})
    failed_evidence, _ = run_check(no_evidence, strict=False)
    if not failed_evidence:
        failures.append("REAL-without-traceable-input should fail")
    # 4. Provenance gap: default passes as PENDING, strict fails.
    gap = make_overlay(
        {"tests/a_conformance.rs": real_suite},
        {"reference-demo": {"cases.json": "{}"}})
    failed_gap, _ = run_check(gap, strict=False)
    failed_gap_strict, _ = run_check(gap, strict=True)
    if failed_gap:
        failures.append("provenance gap should be PENDING (pass) by default")
    if not failed_gap_strict:
        failures.append("provenance gap should fail with --strict")
    # 5. Stored Swiss vector fails.
    swiss = make_overlay(
        {"tests/a_conformance.rs": real_suite},
        {"reference-demo": {
            "cases.json": "{}",
            "provenance.json": '{"commit": "f7608a1", "engine": "swisseph-rs .se1"}'}})
    failed_swiss, _ = run_check(swiss, strict=False)
    if not failed_swiss:
        failures.append("stored Swiss vector should fail")
    # 6. A missing file fails even when its directory/provenance still exist.
    absent_file = make_overlay(
        {"tests/a_conformance.rs": real_suite},
        {"reference-demo": {"provenance.json": '{"commit":"f7608a1"}'}})
    if not run_check(absent_file, strict=False)[0]:
        failures.append("missing included fixture file should fail")
    # 7. A declared suite cannot disappear from a successful inventory.
    from unittest.mock import patch
    with patch.dict(globals(), {
            "integration_suites": lambda root: [root / "tests/missing.rs"]}):
        if not run_check(green, strict=False)[0]:
            failures.append("missing declared suite should fail")
    # 8. Grouped suites remain discoverable in isolated overlays.
    nested = make_overlay(
        {"tests/api/a_conformance.rs": real_suite.replace("../validation", "../../validation")},
        {"reference-demo": {"cases.json": "{}", "provenance.json": '{"commit":"f7608a1"}'}})
    rows, summary = check_root(nested)
    if len(rows) != 1 or summary["missing"] or summary["pending"]:
        failures.append("nested suite should be discovered with its pinned input")
    if failures:
        print("SELF-TEST FAIL:")
        for item in failures:
            print(f"  - {item}")
        return 1
    print("SELF-TEST OK: 8/8 exit-contract cases")
    return 0


def main(argv=None):
    """CLI entry: ``--root``/``--strict`` run the inventory, ``--self-test`` proves the exit contract. Exit 0 on pass, 1 on failure."""
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", default=".",
                        help="workspace root (default: current directory)")
    parser.add_argument("--strict", action="store_true",
                        help="PENDING provenance gaps also fail")
    parser.add_argument("--self-test", action="store_true",
                        help="prove the exit contract on overlays")
    args = parser.parse_args(argv)
    if args.self_test:
        return self_test()
    failed, text = run_check(Path(args.root), args.strict)
    print(text)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
