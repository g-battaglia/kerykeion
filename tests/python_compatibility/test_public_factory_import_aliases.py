"""Pinned public import identities; no ephemeris operation is evaluated."""

import __future__
import ast
import copy
import functools
import importlib
import inspect
import json
import subprocess
import typing
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PIN = json.loads((ROOT / "validation/source/source-pin.json").read_text())


@functools.lru_cache(maxsize=None)
def source_tree(path):
    """Read pinned declaration syntax without importing the original engines."""
    text = subprocess.check_output(
        ["git", "-C", PIN["local_read_only_repository"], "show", PIN["commit"] + ":" + path],
        text=True,
    )
    return ast.parse(text)


def source_imports(path):
    """Read only pinned import declarations, independently of current bodies."""
    return {
        alias.asname or alias.name: (node.module, alias.name)
        for node in source_tree(path).body
        if isinstance(node, ast.ImportFrom)
        for alias in node.names
    }


class PublicFactoryImportAliases(unittest.TestCase):
    def test_backend_public_stdlib_imports_keep_canonical_module_identity(self):
        module = importlib.import_module("kerykeion.ephemeris_backend.backend")
        original = {
            alias.asname or alias.name.split(".")[0]: alias.name
            for node in source_tree("kerykeion/ephemeris_backend/backend.py").body
            if isinstance(node, ast.Import)
            for alias in node.names
        }
        for name in ("importlib", "types"):
            with self.subTest(alias=name):
                self.assertEqual(original[name], name)
                self.assertIs(vars(module).get(name), importlib.import_module(name))

    def test_explicit_export_order_and_wildcard_aliases_match_pinned_source(self):
        for relative in (
            "ephemeris_backend/__init__.py",
            "ephemeris_backend/backend.py",
            "fixed_stars/__init__.py",
        ):
            dotted = "kerykeion." + relative.removesuffix(".py").replace("/", ".")
            dotted = dotted.removesuffix(".__init__")
            with self.subTest(module=dotted):
                original = next(
                    ast.literal_eval(node.value)
                    for node in source_tree("kerykeion/" + relative).body
                    if isinstance(node, ast.Assign)
                    and any(isinstance(target, ast.Name) and target.id == "__all__"
                            for target in node.targets)
                )
                module = importlib.import_module(dotted)
                self.assertEqual(module.__all__, original)
                imported = {}
                exec("from " + dotted + " import *", imported)
                self.assertEqual([name for name in imported if name != "__builtins__"], original)
                for name in original:
                    self.assertIs(imported[name], vars(module)[name])

    def test_implicit_exports_keep_original_public_helpers_visible(self):
        for relative, witness in (
            ("mundane_aspects/utils.py", "MundaneAspectEvent"),
            ("sun_times/utils.py", "compute_sun_rise_set_ephe"),
        ):
            dotted = "kerykeion." + relative.removesuffix(".py").replace("/", ".")
            with self.subTest(module=dotted):
                self.assertFalse(any(
                    isinstance(node, ast.Assign)
                    and any(isinstance(target, ast.Name) and target.id == "__all__"
                            for target in node.targets)
                    for node in source_tree("kerykeion/" + relative).body
                ))
                module = importlib.import_module(dotted)
                self.assertNotIn("__all__", vars(module))
                imported = {}
                exec("from " + dotted + " import *", imported)
                self.assertIs(imported[witness], vars(module)[witness])

    def test_birth_factory_aliases_are_the_pinned_canonical_objects(self):
        module = importlib.import_module("kerykeion.astrological_subject.factory")
        geonames = importlib.import_module("kerykeion.geonames.fetcher")
        schemas = importlib.import_module("kerykeion.schemas")
        original = source_imports("kerykeion/astrological_subject/factory.py")
        aliases = {
            "Callable": ("typing", "Callable", typing.Callable),
            "Iterator": ("typing", "Iterator", typing.Iterator),
            "partial": ("functools", "partial", functools.partial),
            "FetchGeonames": (
                "kerykeion.geonames.fetcher", "FetchGeonames", geonames.FetchGeonames
            ),
            "PointType": ("kerykeion.schemas", "PointType", schemas.PointType),
        }
        for name, (owner, target, value) in aliases.items():
            with self.subTest(alias=name):
                self.assertEqual(original[name], (owner, target))
                self.assertIs(vars(module).get(name), value)

    def test_star_factory_aliases_keep_the_selected_backend_and_catalog_identity(self):
        module = importlib.import_module("kerykeion.fixed_stars.factory")
        backend = importlib.import_module("kerykeion.ephemeris_backend.backend")
        catalog = importlib.import_module("kerykeion.fixed_stars.catalog")
        original = source_imports("kerykeion/fixed_stars/factory.py")
        self.assertEqual(
            original["BACKEND_NAME"],
            ("kerykeion.ephemeris_backend.backend", "BACKEND_NAME"),
        )
        self.assertEqual(
            original["FixedStarCatalog"],
            ("kerykeion.fixed_stars.catalog", "FixedStarCatalog"),
        )
        self.assertIs(vars(module).get("BACKEND_NAME"), backend.BACKEND_NAME)
        self.assertIs(vars(module).get("FixedStarCatalog"), catalog.FixedStarCatalog)

    def test_remaining_birth_factory_aliases_keep_original_canonical_targets(self):
        module = importlib.import_module("kerykeion.astrological_subject.factory")
        original = source_imports("kerykeion/astrological_subject/factory.py")
        for name, owner in (
            ("field", "dataclasses"),
            ("utc_to_local_with_longitude_lmt", "kerykeion.utilities.core"),
            ("normalize_longitude", "kerykeion.utilities.core"),
            ("validate_latitude", "kerykeion.utilities.core"),
            ("houses_ex2_with_polar_fallback_ex", "kerykeion.ephemeris_backend.backend"),
            ("houses_ring_with_polar_fallback", "kerykeion.ephemeris_backend.backend"),
        ):
            with self.subTest(alias=name):
                self.assertEqual(original[name], (owner, name))
                target = vars(importlib.import_module(owner))[name]
                self.assertIs(vars(module).get(name), target)

    def test_birth_native_closed_error_service_is_not_a_public_source_alias(self):
        module = importlib.import_module("kerykeion.astrological_subject.factory")
        original = source_imports("kerykeion/astrological_subject/factory.py")
        self.assertNotIn("EpheSessionClosedError", original)
        self.assertNotIn("EpheSessionClosedError", vars(module))

    def test_heliacal_validator_is_the_pinned_shared_helper_declaration(self):
        factory = importlib.import_module("kerykeion.heliacal.factory")
        predictive = importlib.import_module("kerykeion.predictive.utils")
        original = source_imports("kerykeion/heliacal/factory.py")
        self.assertEqual(original["validate_julian_day"],
                         ("kerykeion.predictive.utils", "validate_julian_day"))
        self.assertIs(factory.validate_julian_day, predictive.validate_julian_day)
        node = next(n for n in source_tree("kerykeion/predictive/utils.py").body
                    if isinstance(n, ast.FunctionDef) and n.name == "validate_julian_day")
        namespace = {}
        exec(compile(ast.Module(body=[copy.deepcopy(node)], type_ignores=[]),
                     "<pinned-finite-day-declaration>", "exec",
                     flags=__future__.annotations.compiler_flag, dont_inherit=True), namespace)
        expected = namespace["validate_julian_day"]
        self.assertEqual(inspect.signature(factory.validate_julian_day), inspect.signature(expected))
        self.assertEqual(factory.validate_julian_day.__doc__, expected.__doc__)
        self.assertEqual(factory.validate_julian_day.__defaults__, expected.__defaults__)
        self.assertEqual(factory.validate_julian_day.__kwdefaults__, expected.__kwdefaults__)

    def test_heliacal_import_observes_predictive_global_patch_before_local_helpers(self):
        factory = importlib.import_module("kerykeion.heliacal.factory")
        predictive = importlib.import_module("kerykeion.predictive.utils")
        self.assertIs(factory.validate_julian_day, predictive.validate_julian_day)
        self.assertIsNone(factory.validate_julian_day(2451545.0, name="owned"))
        for value in (float("nan"), float("inf"), object(), 10**500):
            with self.subTest(value_type=type(value).__name__):
                with self.assertRaisesRegex(ValueError, "^owned must be a finite number$"):
                    factory.validate_julian_day(value, name="owned")

    def test_heliacal_current_module_validator_patch_runs_first(self):
        factory = importlib.import_module("kerykeion.heliacal.factory").HeliacalFactory()
        for entry in (
            lambda: factory.next_heliacal_rising(float("nan"), "Venus", (0.0,)),
            lambda: factory.search_events(float("inf"), (0.0,), count=0),
        ):
            with self.assertRaisesRegex(ValueError, "^julian_day must be a finite number$"):
                entry()
