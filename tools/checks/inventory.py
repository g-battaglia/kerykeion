#!/usr/bin/env python3
"""Generate static metadata from the pinned Kerykeion Git objects, without imports.

Never reads installed backends or fixture values. Does not execute reference
code or write to its repository. Generated files contain no human progress state.
The backend scan is syntactic: aliases and dynamically constructed names still
require the manual capability review described in docs/backend-contract.md.
"""
from __future__ import annotations

import argparse
import ast
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2]
PREFIXES = ("kerykeion/", "cli/kerykeion_cli/")
BACKEND_NAMES = {"ephe", "_backend_module"}


def build(repository: str, pin: str) -> dict[str, object]:
    """Read immutable Git blobs and produce stable, sorted metadata."""
    def git(*args: str) -> str:
        return subprocess.check_output(
            ["git", "-C", repository, *args], text=True, encoding="utf-8"
        )

    paths = git("ls-tree", "-r", "--name-only", pin).splitlines()
    modules = []
    calls: dict[str, list[dict[str, object]]] = {}
    dynamic = []
    exports = []
    assets = []
    for path in paths:
        if not path.startswith(PREFIXES):
            continue
        blob = git("rev-parse", f"{pin}:{path}").strip()
        if not path.endswith(".py"):
            assets.append({"path": path, "blob": blob})
            continue
        tree = ast.parse(git("show", f"{pin}:{path}"))
        entries = []
        for node in tree.body:
            if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
                entries.append({"name": node.name, "line": node.lineno,
                                "kind": type(node).__name__})
                if isinstance(node, ast.ClassDef):
                    for child in node.body:
                        if isinstance(child, (ast.FunctionDef, ast.AsyncFunctionDef)):
                            entries.append({"name": f"{node.name}.{child.name}",
                                            "line": child.lineno, "kind": "method"})
            if isinstance(node, ast.Assign) and any(
                isinstance(t, ast.Name) and t.id == "__all__" for t in node.targets
            ):
                try:
                    names = ast.literal_eval(node.value)
                except (ValueError, TypeError):
                    names = None
                exports.append({"path": path, "line": node.lineno,
                                "names": names, "expression": ast.unparse(node.value)})
        modules.append({"path": path, "blob": blob, "symbols": entries})
        for node in ast.walk(tree):
            if not isinstance(node, ast.Call):
                continue
            func = node.func
            if (isinstance(func, ast.Attribute) and isinstance(func.value, ast.Name)
                    and func.value.id in BACKEND_NAMES):
                calls.setdefault(func.attr, []).append({"path": path, "line": node.lineno})
            elif (isinstance(func, ast.Name) and func.id in {"getattr", "hasattr"}
                  and len(node.args) >= 2 and isinstance(node.args[0], ast.Name)
                  and node.args[0].id in BACKEND_NAMES):
                dynamic.append({"path": path, "line": node.lineno,
                                "lookup": func.id, "name": ast.unparse(node.args[1])})
    return {
        "source-inventory.json": modules,
        "backend-usage.json": {
            "commit": pin,
            "scope": "Syntactic ephe/_backend_module calls and getattr/hasattr only; not exhaustive",
            "direct_calls": {name: sorted(sites, key=lambda x: (x["path"], x["line"]))
                             for name, sites in sorted(calls.items())},
            "dynamic_lookups": sorted(dynamic, key=lambda x: (x["path"], x["line"], x["name"])),
        },
        "exports-and-assets.json": {
            "commit": pin, "static_all_assignments": exports,
            "package_non_python_files": assets,
            "limitations": "No re-export resolution, schema/default extraction, root notices or CLI option census",
        },
    }


def main() -> int:
    """Write generated metadata, or check committed metadata without mutation."""
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--write", action="store_true")
    group.add_argument("--check", action="store_true")
    parser.add_argument("--source-repo", help="Override local source location, not its pin")
    args = parser.parse_args()
    pin = json.loads((ROOT / "validation/source/source-pin.json").read_text())
    generated = build(args.source_repo or pin["local_read_only_repository"], pin["commit"])
    mismatches = []
    for filename, data in generated.items():
        path = ROOT / "validation" / "source" / filename
        expected = json.dumps(data, indent=2, ensure_ascii=True) + "\n"
        if args.write:
            path.write_text(expected, encoding="utf-8")
        elif not path.exists() or path.read_text(encoding="utf-8") != expected:
            mismatches.append(filename)
    if mismatches:
        print("Inventory differs: " + ", ".join(mismatches))
        return 1
    print(f"{'Wrote' if args.write else 'Verified'} {len(generated)} inventories at {pin['commit']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
