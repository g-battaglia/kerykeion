"""Counterfactual controls for compiler-derived Core API candidate reachability."""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from tools.checks.rust_public_reachability import public_surface


def item(identity, name, kind, payload, *, visibility="public", crate=0):
    """Minimal format-60 item; no compiler/test/application process is executed."""
    return {"id": identity, "name": name, "crate_id": crate, "visibility": visibility,
            "span": None, "inner": {kind: payload}}


def document(*items, paths=None):
    return {"format_version": 60, "root": 0,
            "index": {str(value["id"]): value for value in items}, "paths": paths or {}}


class RustPublicReachabilityTests(unittest.TestCase):
    def test_public_reexport_through_private_module_does_not_expose_private_sibling(self):
        data = document(
            item(0, "core", "module", {"items": [1, 2]}),
            item(1, "hidden", "module", {"items": [3, 4]}, visibility="default"),
            item(2, None, "use", {"id": 3, "name": "Alias", "source": "hidden::Public", "is_glob": False}),
            item(3, "Public", "struct", {"kind": "unit", "impls": []}),
            item(4, "PrivateSibling", "struct", {"kind": "unit", "impls": []}),
        )
        result = public_surface(data)
        self.assertEqual({value["id"] for value in result["items"]}, {"0", "3"})
        self.assertEqual(result["public_bindings"][0]["name"], "Alias")
        self.assertFalse(result["behavioral_coverage"])

    def test_returned_unnameable_type_exposes_public_methods_not_private_fields(self):
        data = document(
            item(0, "core", "module", {"items": [1]}),
            item(1, "create", "function", {"sig": {"output": {"resolved_path": {"id": 2, "path": "Hidden"}}}}),
            item(2, "Hidden", "struct", {"kind": {"plain": {"fields": [3]}}, "impls": [4]}),
            item(3, "secret", "struct_field", {"primitive": "f64"}, visibility="default"),
            item(4, None, "impl", {"items": [5, 6], "trait": None}, visibility="default"),
            item(5, "inspect", "function", {"sig": {"output": None}}),
            item(6, "internal", "function", {"sig": {"output": None}}, visibility="default"),
        )
        result = public_surface(data)
        records = {value["id"]: value for value in result["items"]}
        self.assertIn("signature_type", records["2"]["exposures"])
        self.assertIn("5", records)
        self.assertNotIn("3", records)
        self.assertNotIn("6", records)

    def test_glob_alias_cycle_is_finite_and_retains_both_edges(self):
        data = document(
            item(0, "core", "module", {"items": [1]}),
            item(1, None, "use", {"id": 2, "name": "*", "source": "hidden::*", "is_glob": True}),
            item(2, "hidden", "module", {"items": [3, 4]}, visibility="default"),
            item(3, None, "use", {"id": 0, "name": "*", "source": "crate::*", "is_glob": True}),
            item(4, "operation", "function", {"sig": {"output": None}}),
        )
        result = public_surface(data)
        self.assertEqual(len(result["glob_namespace_edges"]), 2)
        self.assertEqual(len(result["items"]), 3)
        self.assertFalse(result["unresolved"])

    def test_enum_fields_and_trait_implementation_ownership_are_explicit(self):
        data = document(
            item(0, "core", "module", {"items": [1, 4, 6]}),
            item(1, "Choice", "enum", {"variants": [2], "impls": [7]}),
            item(2, "Variant", "variant", {"kind": {"tuple": [3]}}, visibility="default"),
            item(3, None, "struct_field", {"primitive": "i32"}, visibility="default"),
            item(4, "Policy", "trait", {"items": [5]}),
            item(5, "run", "function", {"sig": {"output": None}}, visibility="default"),
            item(6, "macro_name", "macro", "macro_rules! macro_name { () => {}; }"),
            item(7, None, "impl", {"trait": {"path": "Policy", "id": 4}, "items": [8],
                                   "is_synthetic": False, "blanket_impl": None}, visibility="default"),
            item(8, "run", "function", {"sig": {"output": None}}, visibility="default"),
        )
        result = public_surface(data)
        self.assertTrue({"3", "5", "6", "8"} <= {value["id"] for value in result["items"]})
        self.assertTrue(any(edge.get("owner") == "1" and edge.get("implementation") == "7"
                            and edge.get("target") == "8" for edge in result["associated_edges"]))

    def test_external_reexport_and_missing_target_never_become_owned_behavior(self):
        data = document(
            item(0, "core", "module", {"items": [1, 2]}),
            item(1, None, "use", {"id": 90, "name": "External", "source": "vendor::External", "is_glob": False}),
            item(2, None, "use", {"id": None, "name": "Unknown", "source": "unknown", "is_glob": False}),
            paths={"90": {"crate_id": 1, "path": ["vendor", "External"], "kind": "struct"}},
        )
        result = public_surface(data)
        external, = [value for value in result["items"] if value["id"] == "90"]
        self.assertEqual(external["ownership"], "external_declaration")
        self.assertFalse(external["behavioral_coverage"])
        self.assertEqual(len(result["unresolved"]), 1)

    def test_missing_field_or_implementation_member_is_an_explicit_gap(self):
        # An absent declaration cannot establish either public visibility or
        # safe exclusion. Neither a lookup crash nor a silent skip is a graph.
        for kind in ("field", "implementation_member"):
            with self.subTest(kind=kind):
                shape = {"plain": {"fields": [90]}} if kind == "field" else "unit"
                data = document(
                    item(0, "core", "module", {"items": [1]}),
                    item(1, "Record", "struct", {"kind": shape, "impls": [2]}),
                    item(2, None, "impl", {"trait": None,
                         "items": [90] if kind == "implementation_member" else []}, visibility="default"),
                )
                result = public_surface(data)
                self.assertEqual(len(result["unresolved"]), 1)
                self.assertEqual(result["unresolved"][0]["target"], "90")
                self.assertFalse(result["behavioral_coverage"])

    def test_unknown_compiler_schema_or_missing_root_is_refused(self):
        with self.assertRaises(ValueError):
            public_surface({"format_version": 61})
        with self.assertRaises(ValueError):
            public_surface({"format_version": 60, "root": 0, "index": {}})


if __name__ == "__main__":
    unittest.main()
