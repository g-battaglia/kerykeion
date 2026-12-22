"""Installed full settings surface checks, not full Python 1:1 acceptance.

Exercises the public ``kerykeion.settings`` boundary through the installed
wheel: source-exact ``__all__`` (13 names), exact translation values,
byte-identical ``__init__``, and unchanged chart data declarations at the immutable
pin, plus native settings routes and behavior for chart defaults, glyph
helpers, language loading/merging, translation lookup and the deprecated
settings-mapping loader. No Python astronomy engine is imported; these tests
do not establish backend, chart or release parity.
"""

import ast
import hashlib
import importlib.abc
import json
import subprocess
import sys
import unittest
import warnings
from pathlib import Path

from compatibility_paths import SOURCE_REPOSITORY


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())

import kerykeion.settings as settings  # noqa: E402
import kerykeion.settings.chart_defaults as chart_defaults  # noqa: E402
import kerykeion.settings.loader as loader  # noqa: E402
import kerykeion.settings.translations as translations  # noqa: E402
import kerykeion.settings.translation_strings as translation_strings  # noqa: E402

# sha256 of the byte-identical exports at the immutable source pin
# f7608a1dee404afc16a440e4bf565eeeec46bcbd. Keys name files within the
# installed package directory.
_EXPECTED_SHA256 = {
    "__init__.py":
        "bd88c90b50f71d8d86c53fa9efeada13bbc23b837481c3e32d9be9a2330e30b6",
    "translation_strings.py":
        "8fbf28762396a7f79dcb4581ff7aad516ead5454d3e509d1de656a2409852792",
}


def chart_declaration_digest(text):
    """Canonicalize static AST fields across supported Python AST dump versions."""
    def canonical(value):
        if isinstance(value, ast.AST):
            return {
                "type": type(value).__name__,
                "fields": {
                    field: canonical(child)
                    for field, child in ast.iter_fields(value)
                    if field != "type_params" or child
                },
            }
        if isinstance(value, list):
            return [canonical(child) for child in value]
        if value is Ellipsis:
            return {"constant": "Ellipsis"}
        return value

    declarations = [
        canonical(node)
        for node in ast.parse(text).body
        if isinstance(node, (ast.Assign, ast.AnnAssign, ast.ClassDef))
    ]
    payload = json.dumps(declarations, sort_keys=True, separators=(",", ":")).encode()
    return hashlib.sha256(payload).hexdigest()


class PublicSettingsTests(unittest.TestCase):
    """Full settings surface over the installed wheel."""

    def test_all_matches_source_surface(self):
        self.assertEqual(
            list(settings.__all__),
            [
                "KerykeionSettingsModel",
                "DEFAULT_CHART_COLORS",
                "DEFAULT_CELESTIAL_POINTS_SETTINGS",
                "DEFAULT_CHART_ASPECTS_SETTINGS",
                "DEFAULT_ACTIVE_POINTS",
                "DEFAULT_ACTIVE_ASPECTS",
                "ALL_ACTIVE_POINTS",
                "V5_DEFAULT_ACTIVE_POINTS",
                "LANGUAGE_SETTINGS",
                "load_language_pair",
                "load_language_settings",
                "get_translations",
                "SettingsSource",
            ],
        )

    def test_static_files_match_pin_bytes(self):
        package_dir = Path(translation_strings.__file__).parent
        for name, digest in _EXPECTED_SHA256.items():
            source = subprocess.check_output([
                "git", "-C", str(SOURCE_REPOSITORY), "show",
                f"f7608a1dee404afc16a440e4bf565eeeec46bcbd:kerykeion/settings/{name}",
            ])
            self.assertEqual(hashlib.sha256(source).hexdigest(), digest, name)
            if name == "translation_strings.py":
                tree = ast.parse(source)
                values = next(node.value for node in tree.body if isinstance(node, ast.Assign)
                              and any(ast.unparse(target) == "LANGUAGE_SETTINGS" for target in node.targets))
                self.assertEqual(
                    json.dumps(translation_strings.LANGUAGE_SETTINGS, ensure_ascii=False),
                    json.dumps(ast.literal_eval(values), ensure_ascii=False),
                )
            else:
                self.assertEqual((package_dir / name).read_bytes(), source, name)

    def test_settings_implementation_routes_are_native(self):
        """Implementation-byte lineage: public algorithms must reach Rust."""
        from unittest.mock import patch
        from kerykeion import _native

        for route, helper, args in (
            ("settings_load_language_settings", settings.load_language_settings, ()),
            ("settings_load_language_pair", settings.load_language_pair, ("EN",)),
            ("settings_get_translations", settings.get_translations, ("info", "?")),
            ("settings_load_settings_mapping", loader.load_settings_mapping, ()),
            ("settings_resolve_glyph_id", chart_defaults.resolve_glyph_id, ("Sun",)),
            ("settings_dynamic_fixed_stars", chart_defaults.build_dynamic_fixed_star_settings, (["Sirius"], [])),
            ("settings_dynamic_midpoints", chart_defaults.build_dynamic_midpoint_settings, (["Sun_Moon_Midpoint"], [])),
        ):
            with self.subTest(route=route), patch.object(
                _native, route, side_effect=RuntimeError("native route proof")
            ), self.assertRaisesRegex(RuntimeError, "native route proof"):
                helper(*args)

    def test_chart_declarations_match_pin(self):
        """Keep every table, TypedDict, annotation and export in canonical AST form."""
        self.assertEqual(
            chart_declaration_digest(Path(chart_defaults.__file__).read_text()),
            "0c1b1702921132ecd3d57772b8c729626cfc10edf60005128bd59b1bd80ad87e",
        )

    def test_chart_defaults_shape(self):
        self.assertIn("paper_0", settings.DEFAULT_CHART_COLORS)
        self.assertTrue(settings.DEFAULT_CELESTIAL_POINTS_SETTINGS)
        first = settings.DEFAULT_CELESTIAL_POINTS_SETTINGS[0]
        for key in ("id", "name", "color", "element_points", "label"):
            self.assertIn(key, first)
        self.assertTrue(settings.DEFAULT_CHART_ASPECTS_SETTINGS)
        aspect = settings.DEFAULT_CHART_ASPECTS_SETTINGS[0]
        for key in ("degree", "name", "is_major", "color"):
            self.assertIn(key, aspect)

    def test_glyph_and_dynamic_settings(self):
        self.assertEqual(chart_defaults.resolve_glyph_id("Sun"), "Sun")
        self.assertEqual(chart_defaults.resolve_glyph_id("Foo_Midpoint"), "Midpoint")
        self.assertEqual(chart_defaults.resolve_glyph_id("NoSuchStar"), "FixedStar")
        existing = settings.DEFAULT_CELESTIAL_POINTS_SETTINGS
        extras = chart_defaults.build_dynamic_fixed_star_settings(["Sirius"], existing)
        self.assertEqual(len(extras), 1)
        self.assertEqual(extras[0]["name"], "Sirius")
        self.assertEqual(extras[0]["glyph_id"], "FixedStar")
        self.assertEqual(
            chart_defaults.build_dynamic_fixed_star_settings(
                [existing[0]["name"]], existing
            ),
            [],
        )
        mid = chart_defaults.build_dynamic_midpoint_settings(
            ["Sun_Moon_Midpoint"], existing
        )
        self.assertEqual(len(mid), 1)
        self.assertEqual(mid[0]["label"], "Sun/Moon")
        self.assertEqual(mid[0]["glyph_id"], "Midpoint")
        self.assertTrue(settings.DEFAULT_CHART_COLORS is chart_defaults.DEFAULT_CHART_COLORS)

    def test_language_settings_are_independent_copies(self):
        first = settings.load_language_settings()
        first["EN"]["info"] = "MUTATED"
        second = settings.load_language_settings()
        self.assertEqual(second["EN"]["info"], "Info")
        # The package re-exports the module-global table itself (source-exact);
        # independence comes from the loader functions deep-copying on return.
        self.assertIs(
            translation_strings.LANGUAGE_SETTINGS, settings.LANGUAGE_SETTINGS
        )
        self.assertEqual(
            settings.LANGUAGE_SETTINGS["EN"]["info"],
            translation_strings.LANGUAGE_SETTINGS["EN"]["info"],
        )

    def test_language_pair_returns_fresh_copies(self):
        selected, fallback = settings.load_language_pair("FR")
        self.assertEqual(selected["info"], "Informations")
        self.assertEqual(fallback["info"], "Info")
        selected["info"] = "MUTATED"
        reselected, _ = settings.load_language_pair("FR")
        self.assertEqual(reselected["info"], "Informations")
        unknown_selected, unknown_fallback = settings.load_language_pair("XX")
        self.assertEqual(unknown_selected, unknown_fallback)
        self.assertEqual(unknown_fallback["info"], "Info")

    def test_get_translations_lookup_and_fallback(self):
        self.assertEqual(
            settings.get_translations("celestial_points.Sun", "?", language="EN"),
            "Sun",
        )
        self.assertEqual(
            settings.get_translations("celestial_points.Sun", "?", language="XX"),
            "Sun",
        )
        self.assertEqual(
            settings.get_translations("missing.key.path", "fallback-value"),
            "fallback-value",
        )
        self.assertEqual(
            translations.get_translations(
                "info", "?", language_dict={"info": None}
            ),
            "Info",
        )

    def test_overrides_merge_without_poisoning_defaults(self):
        merged = settings.load_language_settings(
            {"language_settings": {"EN": {"info": "Overridden"}}}
        )
        self.assertEqual(merged["EN"]["info"], "Overridden")
        self.assertEqual(
            translation_strings.LANGUAGE_SETTINGS["EN"]["info"], "Info"
        )
        selected, _ = settings.load_language_pair(
            "EN", {"EN": {"info": "PairOverride"}}
        )
        self.assertEqual(selected["info"], "PairOverride")

    def test_deprecated_loader_mapping(self):
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            mapping = loader.load_settings_mapping()
        self.assertTrue(
            any(
                issubclass(w.category, DeprecationWarning) for w in caught
            )
        )
        self.assertEqual(mapping["language_settings"]["EN"]["info"], "Info")
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            overridden = loader.load_settings_mapping(
                {"language_settings": {"EN": {"info": "LoaderOverride"}}}
            )
        self.assertEqual(
            overridden["language_settings"]["EN"]["info"], "LoaderOverride"
        )
        # Born-deprecated compatibility import stays out of the public surface.
        self.assertNotIn("load_settings_mapping", settings.__all__)
        self.assertIs(loader.load_settings_mapping, settings.load_settings_mapping)

    def test_constants_reexport_identity(self):
        from kerykeion.settings import config_constants as constants  # noqa: E402

        self.assertIs(settings.DEFAULT_ACTIVE_POINTS, constants.DEFAULT_ACTIVE_POINTS)
        self.assertIs(settings.ALL_ACTIVE_POINTS, constants.ALL_ACTIVE_POINTS)
        self.assertEqual(settings.SettingsSource, loader.SettingsSource)


if __name__ == "__main__":
    unittest.main()
