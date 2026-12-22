"""Resolve a finite Rustdoc API candidate graph without treating visibility as behavior.

Compiler JSON includes private implementation items. Start from the public crate
namespace, retain re-export/glob edges separately and follow callable/data type
references so unnameable returned types are not lost. Associated implementations
remain explicit, including generated/blanket members. No test or crate is loaded.
"""
from __future__ import annotations

import argparse
from collections import deque
import hashlib
import json
from pathlib import Path
from typing import Any


def public_surface(document: dict[str, Any]) -> dict[str, Any]:
    """Return reachable metadata and unresolved edges for Rustdoc format 60.

    Canonical item IDs are counted once. Namespace and associated-member edges
    retain aliases and implementation ownership instead of expanding cyclic
    re-exports into an infinite set of qualified spellings. Every item remains
    unqualified behavior until a separate assertion/receipt map supplies proof.
    """
    if document.get("format_version") != 60:
        raise ValueError("unsupported Rustdoc JSON format; review its schema first")
    index = {str(key): value for key, value in document["index"].items()}
    paths = {str(key): value for key, value in document.get("paths", {}).items()}
    root = str(document["root"])
    if root not in index or "module" not in index[root]["inner"]:
        raise ValueError("Rustdoc root must identify an indexed crate module")
    crate_id = index[root]["crate_id"]
    pending = deque([(root, "public_namespace")])
    items = {}
    expanded = set()
    bindings = []
    namespaces = []
    associated = []
    unresolved = []

    def enqueue(identity: Any, exposure: str):
        if identity is not None:
            pending.append((str(identity), exposure))

    def references(value: Any):
        """Follow type/trait path identities, never documentation links."""
        if isinstance(value, dict):
            if "id" in value and "path" in value:
                enqueue(value["id"], "signature_type")
            for child in value.values():
                references(child)
        elif isinstance(value, list):
            for child in value:
                references(child)

    def member(owner: str, identity: Any, relation: str, implementation=None):
        identity = str(identity)
        associated.append({"owner": owner, "target": identity, "relation": relation,
                           "implementation": implementation})
        enqueue(identity, relation)

    while pending:
        identity, exposure = pending.popleft()
        item = index.get(identity)
        if item is None:
            external = paths.get(identity)
            if external is None:
                unresolved.append({"target": identity, "exposure": exposure,
                                   "reason": "target is absent from both compiler index and paths"})
                continue
            items.setdefault(identity, {
                "id": identity, "name": external["path"][-1], "kind": external["kind"],
                "crate_id": external["crate_id"], "ownership": "external_declaration",
                "compiler_path": external["path"], "exposures": [], "behavioral_coverage": False,
            })["exposures"].append(exposure)
            continue
        kind, payload = next(iter(item["inner"].items()))
        record = items.setdefault(identity, {
            "id": identity, "name": item["name"], "kind": kind, "crate_id": item["crate_id"],
            "ownership": "owned" if item["crate_id"] == crate_id else "external_declaration",
            "visibility": item["visibility"], "span": item.get("span"),
            "compiler_path": paths.get(identity, {}).get("path"),
            "exposures": [], "behavioral_coverage": False,
        })
        record["exposures"].append(exposure)
        if identity in expanded or item["crate_id"] != crate_id:
            continue
        expanded.add(identity)

        if kind == "module":
            for child_id in payload["items"]:
                child_id = str(child_id)
                child = index.get(child_id)
                if child is None:
                    unresolved.append({"owner": identity, "target": child_id,
                                       "reason": "module child is not indexed"})
                    continue
                if child["visibility"] != "public":
                    continue
                if "use" in child["inner"]:
                    imported = child["inner"]["use"]
                    target = imported["id"]
                    edge = {"owner": identity, "binding": child_id,
                            "name": imported["name"], "target": str(target) if target is not None else None,
                            "source": imported["source"], "glob": imported["is_glob"]}
                    if target is None:
                        unresolved.append(edge | {"reason": "public re-export target is unresolved"})
                    elif imported["is_glob"]:
                        namespaces.append(edge)
                        enqueue(target, "glob_namespace_container")
                    else:
                        bindings.append(edge)
                        enqueue(target, "public_reexport")
                else:
                    bindings.append({"owner": identity, "binding": child_id, "name": child["name"],
                                     "target": child_id, "source": None, "glob": False})
                    enqueue(child_id, "public_namespace")
            continue

        if kind in ("struct", "union"):
            shape = payload.get("kind", {})
            fields = payload.get("fields", [])
            if isinstance(shape, dict):
                fields = shape.get("plain", {}).get("fields", shape.get("tuple", fields))
            for field in fields:
                if field is None:
                    continue
                definition = index.get(str(field))
                if definition is None:
                    unresolved.append({"owner": identity, "target": str(field),
                                       "reason": "field declaration/visibility is not indexed"})
                elif definition["visibility"] == "public":
                    member(identity, field, "public_field")
        elif kind == "enum":
            for variant in payload["variants"]:
                member(identity, variant, "public_variant")
        elif kind == "variant":
            shape = payload["kind"]
            fields = shape.get("tuple", []) if isinstance(shape, dict) else []
            if isinstance(shape, dict) and "struct" in shape:
                fields = shape["struct"]["fields"]
            for field in fields:
                if field is not None:
                    member(identity, field, "variant_field")
        elif kind == "trait":
            for child in payload["items"]:
                member(identity, child, "trait_member")

        # Public/unnameable types both expose their public inherent methods and
        # trait implementations. Do not traverse every private implementer of a
        # public trait: only implementations attached to a reachable owner count.
        implementations = payload.get("impls", []) if isinstance(payload, dict) else []
        for implementation_id in implementations:
            implementation_id = str(implementation_id)
            implementation = index.get(implementation_id)
            if implementation is None or "impl" not in implementation["inner"]:
                unresolved.append({"owner": identity, "target": implementation_id,
                                   "reason": "attached implementation is not indexed"})
                continue
            data = implementation["inner"]["impl"]
            trait = data.get("trait")
            associated.append({"owner": identity, "target": implementation_id,
                               "relation": "trait_implementation" if trait else "inherent_implementation",
                               "trait": trait, "synthetic": data.get("is_synthetic", False),
                               "blanket": data.get("blanket_impl") is not None,
                               "behavioral_coverage": False})
            if trait:
                references(trait)
            for child in data["items"]:
                definition = index.get(str(child))
                if definition is None:
                    unresolved.append({"owner": identity, "target": str(child),
                                       "implementation": implementation_id,
                                       "reason": "implementation member/visibility is not indexed"})
                elif trait or definition["visibility"] == "public":
                    member(identity, child, "implementation_member", implementation_id)
        references(payload)

    for item in items.values():
        item["exposures"] = sorted(set(item["exposures"]))
    owned = [item for item in items.values() if item["ownership"] == "owned"]
    return {
        "format_version": 1, "compiler_format": 60, "root": root,
        "items": sorted(items.values(), key=lambda item: int(item["id"])),
        "public_bindings": bindings, "glob_namespace_edges": namespaces,
        "associated_edges": associated, "unresolved": unresolved,
        "summary": {"canonical_items": len(items), "owned_reachable_items": len(owned),
                    "public_bindings": len(bindings), "glob_edges": len(namespaces),
                    "associated_edges": len(associated), "unresolved_edges": len(unresolved)},
        "behavioral_coverage": False,
        "limits": [
            "A compiler reachability graph is not assertion, execution, API acceptance or scientific evidence.",
            "Compiler paths are definition paths, not necessarily publicly nameable import spellings.",
            "Glob/re-export cycles remain finite edges; aliases are not independent behavior implementations.",
            "Generated/blanket/external traits and public data/model contracts require individual ownership/assertion dispositions.",
            "Private-trait accessibility and generic availability need source/contract review; connectivity alone does not prove a nameable public callable.",
            "Feature-dependent surfaces need matching compiler configuration and final-source refresh.",
        ],
    }


def main() -> None:
    """Read one identified compiler document and create a new metadata graph."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    data = args.input.read_bytes()
    result = public_surface(json.loads(data))
    result["input"] = {"path": str(args.input.resolve()), "sha256": hashlib.sha256(data).hexdigest()}
    with args.output.open("x") as stream:
        json.dump(result, stream, indent=2)
        stream.write("\n")
    print(json.dumps(result["summary"], sort_keys=True))


if __name__ == "__main__":
    main()
