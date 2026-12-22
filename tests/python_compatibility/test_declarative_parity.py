"""Meaningful declaration/alias/unknown regressions; no route auto-closure."""

import copy
import json
import sys
import tempfile
import textwrap
import types
import typing
import unittest
from pathlib import Path

from tools.rust_core import declarative_parity as parity

FIXTURE = """
from dataclasses import dataclass, field
from enum import Enum
from typing import Literal
from pydantic import BaseModel, ConfigDict, Field, AliasChoices
import warnings

VALUE = 3
ALIAS = VALUE
ORDERED = {"first": 1, "second": 2}
CHOICE = Literal["one", "two"]
__version__ = "6.0.3"
__all__ = ["VALUE", "ALIAS", "Model", "Record", "Color"]


def never_called():
    raise RuntimeError("default factory must not run")


class Model(BaseModel):
    model_config = ConfigDict(populate_by_name=True)
    first: int = Field(3, alias="legacy", validation_alias=AliasChoices("first", "old"))
    second: Literal["one", "two"] = "one"
    items: list[int] = Field(default_factory=never_called)


@dataclass(frozen=True)
class Record:
    first: int = 3
    items: list[int] = field(default_factory=never_called)


class Color(Enum):
    red = "red"
    scarlet = "red"
    blue = "blue"


warnings.warn("bounded import warning", UserWarning)
"""


class DeclarationParityTests(unittest.TestCase):
    def test_native_callable_without_module_does_not_abort_public_projection(self):
        def callback():
            pass

        callback.__module__ = None
        self.assertEqual(parity.qualified(callback), "builtins." + callback.__qualname__)
        self.assertEqual(parity.encode(callback)["kind"], "callable_dependency")

    def snapshot_pair(self, source=FIXTURE, candidate=None, extra=None, *, s1=False):
        candidate = source if candidate is None else candidate
        with tempfile.TemporaryDirectory(prefix="declaration-fixture-") as folder:
            roots = [Path(folder) / side for side in ("source", "candidate")]
            for root, content in zip(roots, (source, candidate), strict=True):
                root.mkdir()
                (root / "declaration_fixture.py").write_text(textwrap.dedent(content))
                if extra:
                    for name, text in extra.items():
                        (root / (name + ".py")).write_text(text)
            return [
                parity.run_snapshot(
                    sys.executable, ["declaration_fixture", *(extra or {})], root, s1=s1
                )
                for root in roots
            ]

    def test_s1_excludes_private_runtime_but_preserves_public_defaults(self):
        source = FIXTURE + '''
class Factory:
    _private = object()
    _UNSET = object()
    def execute(self, value: int = 3) -> int:
        return value
    def options(self, style=_UNSET):
        return style
'''
        candidate = source.replace('_private = object()', '_private = 7\n    _other = object()')
        pair = self.snapshot_pair(source, candidate, s1=True)
        output = parity.compare_snapshots(*pair, s1=True)
        self.assertEqual(self.verdict(output, '.Factory')['status'], 'pass')
        self.assertEqual(self.verdict(output, '.<module>')['status'], 'pass')
        pair = self.snapshot_pair(source, candidate.replace('value: int = 3', 'value: int = 4'), s1=True)
        output = parity.compare_snapshots(*pair, s1=True)
        self.assertEqual(self.verdict(output, '.Factory')['status'], 'different')
        self.assertEqual(self.verdict(output, '.<module>')['status'], 'unknown')

    def test_s1_unsupported_public_values_still_prevent_closure(self):
        pair = self.snapshot_pair(FIXTURE + '\nOPAQUE = object()\n', s1=True)
        output = parity.compare_snapshots(*pair, s1=True)
        self.assertEqual(self.verdict(output, '.OPAQUE')['status'], 'unknown')
        self.assertEqual(self.verdict(output, '.<module>')['status'], 'unknown')

    def verdict(self, output, suffix):
        return next(v for v in output["verdicts"] if v["path"].endswith(suffix))

    def test_source_snapshot_loads_separate_cli_package_from_owned_root(self):
        with tempfile.TemporaryDirectory(prefix="declarative-cli-root-") as folder:
            root = Path(folder)
            cli = root / "cli/kerykeion_cli"
            cli.mkdir(parents=True)
            (cli / "__init__.py").write_text("VALUE = 7\n")
            output = parity.run_snapshot(sys.executable, ["kerykeion_cli"], root)
            module = output["modules"]["kerykeion_cli"]
            self.assertNotIn("error", module)
            self.assertIn("VALUE", module["symbols"])
            self.assertEqual(module["source_path"], "cli/kerykeion_cli/__init__.py")

    def test_equal_independent_model_dataclass_enum_declarations(self):
        source, candidate = self.snapshot_pair()
        result = parity.compare_snapshots(source, candidate)
        self.assertEqual(self.verdict(result, ".Model")["status"], "pass")
        self.assertEqual(self.verdict(result, ".Record")["status"], "pass")
        self.assertEqual(self.verdict(result, ".Color")["status"], "pass")
        self.assertEqual(self.verdict(result, ".<import_effects>")["status"], "pass")
        self.assertEqual(self.verdict(result, ".never_called")["status"], "classified")
        self.assertIn(
            ["ALIAS", "VALUE"],
            source["modules"]["declaration_fixture"]["public_aliases"],
        )
        self.assertNotIn('"id":', json.dumps(source))

    def test_model_alias_config_schema_default_and_literal_order_are_live(self):
        mutations = (
            ('alias="legacy"', 'alias="changed"'),
            ("populate_by_name=True", "populate_by_name=False"),
            ("Field(3, alias=", "Field(4, alias="),
            ('Literal["one", "two"] = "one"', 'Literal["two", "one"] = "one"'),
            ('AliasChoices("first", "old")', 'AliasChoices("old", "first")'),
        )
        for before, after in mutations:
            with self.subTest(before=before):
                source, candidate = self.snapshot_pair(
                    candidate=FIXTURE.replace(before, after)
                )
                self.assertEqual(
                    self.verdict(parity.compare_snapshots(source, candidate), ".Model")[
                        "status"
                    ],
                    "different",
                )

    def test_ordered_constant_types_fields_exports_and_enum_aliases(self):
        mutations = (
            (
                'ORDERED = {"first": 1, "second": 2}',
                'ORDERED = {"second": 2, "first": 1}',
                ".ORDERED",
            ),
            (
                "items: list[int] = field(default_factory=never_called)",
                "items: list[int] = field(default_factory=list)",
                ".Record",
            ),
            ('scarlet = "red"', 'scarlet = "scarlet"', ".Color"),
            ('"VALUE", "ALIAS", "Model"', '"ALIAS", "VALUE", "Model"', ".__all__"),
        )
        for before, after, suffix in mutations:
            with self.subTest(suffix=suffix):
                source, candidate = self.snapshot_pair(
                    candidate=FIXTURE.replace(before, after)
                )
                self.assertEqual(
                    self.verdict(parity.compare_snapshots(source, candidate), suffix)[
                        "status"
                    ],
                    "different",
                )
        self.assertNotEqual(parity.encode([1]), parity.encode((1,)))
        self.assertNotEqual(parity.encode(0.0), parity.encode(-0.0))
        self.assertNotEqual(
            parity.encode(typing.Literal["a", "b"]),
            parity.encode(typing.Literal["b", "a"]),
        )

    def test_public_alias_identity_relations_include_cross_module_reexports(self):
        fixture = "VALUE = []\nALIAS = VALUE\n"
        source, candidate = self.snapshot_pair(
            fixture,
            fixture.replace("ALIAS = VALUE", "ALIAS = []"),
            {"declaration_reexport": "from declaration_fixture import VALUE\n"},
        )
        result = parity.compare_snapshots(source, candidate)
        self.assertEqual(self.verdict(result, ".VALUE")["status"], "pass")
        self.assertEqual(self.verdict(result, ".<aliases>")["status"], "different")
        self.assertEqual(
            self.verdict(result, "<public_aliases>")["status"], "different"
        )
        relations = self.verdict(result, "<public_aliases>")["alias_relations"]
        self.assertEqual(relations["source"], source["public_aliases"])
        self.assertEqual(relations["candidate"], candidate["public_aliases"])
        self.assertNotEqual(relations["source"], relations["candidate"])
        self.assertTrue(any(row["status"] in {"different", "missing", "unknown"}
                            for row in result["verdicts"]))
        self.assertIn(
            [
                "declaration_fixture.ALIAS",
                "declaration_fixture.VALUE",
                "declaration_reexport.VALUE",
            ],
            source["public_aliases"],
        )

    def test_imported_constants_are_compared_and_callables_remain_classified(self):
        source, candidate = self.snapshot_pair(
            "from declaration_dependency import VALUE\nfrom math import floor\n",
            (
                "from declaration_dependency import VALUE"
                "\nfrom math import ceil as floor\n"
            ),
            {"declaration_dependency": "VALUE = 3\n"},
        )
        result = parity.compare_snapshots(source, candidate)
        self.assertEqual(
            self.verdict(result, "declaration_fixture.VALUE")["status"], "pass"
        )
        self.assertEqual(
            self.verdict(result, ".floor")["category"], "imported_callable"
        )
        self.assertEqual(self.verdict(result, ".floor")["status"], "classified")
        self.assertEqual(
            self.verdict(result, ".<alias_targets>")["status"], "different"
        )
        targets = self.verdict(result, ".<alias_targets>")["alias_targets"]
        self.assertEqual(targets["source"], [{"name": "floor", "target": "math.floor",
                                            "identity": True, "status": "tested"}])
        self.assertEqual(targets["candidate"], [{"name": "floor", "target": "math.ceil",
                                               "identity": True, "status": "tested"}])
        self.assertTrue(any(row["status"] in {"different", "missing", "unknown"}
                            for row in result["verdicts"]))

    def test_same_target_name_does_not_hide_wrong_actual_alias_identity(self):
        fixture = "from math import floor\n"
        candidate_fixture = """
            import math
            def floor(value):
                raise RuntimeError("the callable body must never run")
            floor.__module__ = "math"
        """
        source, candidate = self.snapshot_pair(fixture, candidate_fixture)
        result = parity.compare_snapshots(source, candidate)
        row = self.verdict(result, ".<alias_targets>")
        self.assertEqual(row["status"], "different")
        self.assertEqual(row["alias_targets"], {
            "source": [{"name": "floor", "target": "math.floor",
                        "identity": True, "status": "tested"}],
            "candidate": [{"name": "floor", "target": "math.floor",
                           "identity": False, "status": "tested"}],
        })
        self.assertTrue(any(item["status"] in {"different", "missing", "unknown"}
                            for item in result["verdicts"]))

    def test_model_value_constants_keep_storage_types_and_explicit_fields(self):
        """Model-valued constants are data; serializers/repr are never invoked."""
        fixture = FIXTURE + "\nMODEL_VALUE = Model(items=[])\n"
        source, candidate = self.snapshot_pair(fixture)
        self.assertEqual(
            self.verdict(parity.compare_snapshots(source, candidate), ".MODEL_VALUE")[
                "status"
            ],
            "pass",
        )
        for replacement in (
            "Model(first=4, items=[])",
            "Model(first=3, items=[])",
            "Model(items=[1])",
        ):
            with self.subTest(replacement=replacement):
                source, candidate = self.snapshot_pair(
                    fixture, fixture.replace("Model(items=[])", replacement)
                )
                self.assertEqual(
                    self.verdict(
                        parity.compare_snapshots(source, candidate), ".MODEL_VALUE"
                    )["status"],
                    "different",
                )
        from pydantic import BaseModel, ConfigDict

        class Hooks(BaseModel):
            model_config = ConfigDict(extra="allow")
            number: int = 1

            def model_dump(self, *args, **kwargs):
                raise AssertionError("serializer must not run")

            def __repr__(self):
                raise AssertionError("repr must not run")

        original = Hooks(extra=2)
        encoded = parity.encode(original)
        self.assertEqual(encoded["kind"], "pydantic_model_value")
        self.assertNotEqual(encoded, parity.encode(Hooks(extra=3)))

    def test_unsupported_values_and_import_errors_cannot_pass(self):
        fixture = (
            "class Opaque:\n    def __repr__(self):\n  "
            '      raise RuntimeError("repr must not '
            'run")\nVALUE = Opaque()\n'
        )
        source, candidate = self.snapshot_pair(fixture)
        result = parity.compare_snapshots(source, candidate)
        self.assertEqual(self.verdict(result, ".VALUE")["status"], "unknown")
        source, candidate = self.snapshot_pair('raise RuntimeError("import stop")\n')
        self.assertEqual(
            parity.compare_snapshots(source, candidate)["verdicts"][-1]["status"],
            "unknown",
        )

    def test_bounded_import_io_is_owned_and_network_refusal_is_unknown(self):
        fixture = (
            "import os\nfrom pathlib import Path\nPath("
            'os.environ["HOME"],"marker").write_text('
            '"owned")\nVALUE = 1\n'
        )
        source, candidate = self.snapshot_pair(fixture)
        effects = source["modules"]["declaration_fixture"]["import_effects"]
        self.assertEqual(len(effects["operations"]), 1)
        event = effects["operations"][0]
        self.assertEqual(
            (event["operation"], event["path"], event["result"]),
            ("open", "marker", "allowed"),
        )
        self.assertTrue(event["caller_module"].startswith("pathlib"))
        self.assertEqual(
            self.verdict(
                parity.compare_snapshots(source, candidate), ".<import_effects>"
            )["status"],
            "pass",
        )
        source, candidate = self.snapshot_pair(
            'import socket\nsocket.socket().connect(("127.0.0.1",1))\n'
        )
        self.assertEqual(
            self.verdict(
                parity.compare_snapshots(source, candidate), "declaration_fixture"
            )["status"],
            "unknown",
        )

    def test_approved_changes_are_exact_pairs_and_remain_visible(self):
        source, candidate = self.snapshot_pair(
            '__version__ = "6.0.3"\n', '__version__ = "7.0.0"\n'
        )
        approval = {
            "path": "declaration_fixture.__version__",
            "source": parity.encode("6.0.3"),
            "candidate": parity.encode("7.0.0"),
        }
        result = parity.compare_snapshots(source, candidate, [approval])
        self.assertEqual(
            self.verdict(result, ".__version__")["status"], "approved_difference"
        )
        changed = copy.deepcopy(candidate)
        changed["modules"]["declaration_fixture"]["symbols"]["__version__"]["value"] = (
            parity.encode("8.0.0")
        )
        self.assertEqual(
            self.verdict(
                parity.compare_snapshots(source, changed, [approval]), ".__version__"
            )["status"],
            "different",
        )
        self.assertNotIn("closure", result)

    def test_exact_backend_noop_approval_rejects_creation_other_paths_and_origins(self):
        source, candidate = self.snapshot_pair("VALUE = 1")
        approvals = parity.approved_adaptations(
            ["declaration_fixture"], native_swiss=True
        )
        allowed = next(a for a in approvals if a["path"].endswith("<import_effects>"))
        source["modules"]["declaration_fixture"]["import_effects"] = copy.deepcopy(
            allowed["source"]
        )
        result = parity.compare_snapshots(source, candidate, approvals)
        self.assertEqual(
            self.verdict(result, ".<import_effects>")["status"], "approved_difference"
        )
        for field, value in (
            ("existing_directory", False),
            ("path", "newdir"),
            ("origin_module", "other"),
        ):
            changed = copy.deepcopy(source)
            changed["modules"]["declaration_fixture"]["import_effects"]["operations"][
                0
            ][field] = value
            self.assertEqual(
                self.verdict(
                    parity.compare_snapshots(changed, candidate, approvals),
                    ".<import_effects>",
                )["status"],
                "different",
            )

    def test_typed_dictionary_metadata_and_individual_fields_are_compared(self):
        fixture = (
            "from typing_extensions import TypedDict\n"
            "class Shape(TypedDict):\n first: int\n sec"
            "ond: str\n"
        )
        for s1 in (False, True):
            with self.subTest(s1=s1):
                source, candidate = self.snapshot_pair(fixture, s1=s1)
                verdict = parity.compare_snapshots(source, candidate, s1=s1)
                self.assertEqual(self.verdict(verdict, ".Shape")["status"], "pass")
                source, candidate = self.snapshot_pair(
                    fixture, fixture.replace("second: str", "second: int"), s1=s1
                )
                verdict = parity.compare_snapshots(source, candidate, s1=s1)
                self.assertEqual(self.verdict(verdict, ".Shape.second")["status"], "different")

    def test_pair_context_preserves_home_declarations_without_path_normalization(self):
        with tempfile.TemporaryDirectory(
            prefix="paired-declaration-fixture-"
        ) as folder:
            roots = [Path(folder) / side for side in ("source", "candidate")]
            for root in roots:
                root.mkdir()
                (root / "declaration_home.py").write_text(
                    "from __future__ import annotations\nimport os\nVALUE = os.environ['HOME'] + '/ephe'\n"
                )
            source, candidate = parity.run_pair(
                sys.executable, sys.executable, ["declaration_home"], *roots
            )
            result = parity.compare_snapshots(source, candidate)
            self.assertEqual(self.verdict(result, ".VALUE")["status"], "pass")
            self.assertEqual(self.verdict(result, ".annotations")["status"], "pass")
            value = source["modules"]["declaration_home"]["symbols"]["VALUE"]["value"][
                "value"
            ]
            self.assertTrue(
                value.startswith(
                    (tempfile.gettempdir(), "/private" + tempfile.gettempdir())
                )
            )
            self.assertTrue(value.endswith("/context/ephe"))

    def test_static_inventory_does_not_lump_imports_helpers_or_fields(self):
        inventory = parity.scan_declarations(
            "import math\nVALUE = 1\ndef helper():\n loc"
            "al = 2\nclass Model:\n field: int = 3\n def"
            " method(self):\n  nested = 4\n"
        )
        self.assertEqual(inventory["math"]["category"], "imported_binding")
        self.assertEqual(inventory["helper"]["category"], "local_callable")
        self.assertEqual(inventory["Model.field"]["category"], "field")
        self.assertNotIn("helper.local", inventory)
        self.assertNotIn("Model.method.nested", inventory)
        module = types.ModuleType("fixture")
        module.alias = lambda: None
        snapshot = parity.namespace_snapshot(
            module, parity.scan_declarations("alias = lambda: None")
        )
        self.assertEqual(snapshot["symbols"]["alias"]["category"], "local_callable")
        self.assertEqual(
            parity.scan_declarations("alias = lambda: None")["alias"]["category"],
            "local_callable",
        )


    def test_existing_bytecode_cannot_replace_checked_declaration_source(self):
        """A child's cache must not override identical admitted source bytes."""
        import os
        import subprocess
        from unittest.mock import patch

        fixture = textwrap.dedent("""\
            from typing import Final
            KNOWN_GLYPH_NAMES: Final[frozenset[str]] = frozenset({
                "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta",
            })
            CACHE_SOURCE_TOKEN = "checked source bytes"
        """)
        with tempfile.TemporaryDirectory(prefix="declaration-bytecode-fixture-") as folder:
            folder = Path(folder).resolve()
            roots = [folder / side for side in ("source", "candidate")]
            for root in roots:
                root.mkdir()
                (root / "declaration_cached_fixture.py").write_text(fixture)
            candidate = roots[1] / "declaration_cached_fixture.py"
            caller_cache = folder / "caller-cache"
            caller_cache.mkdir()
            (caller_cache / "caller-marker").write_bytes(b"retain caller cache")
            candidate.write_text(fixture.replace("checked source bytes", "unadmitted cached bytes"))
            compile_env = dict(
                os.environ,
                PYTHONHASHSEED="1",
                PYTHONDONTWRITEBYTECODE="1",
                PYTHONPYCACHEPREFIX=str(caller_cache),
            )
            compile_env.pop("PYTHONPATH", None)
            subprocess.run(
                [
                    sys.executable,
                    "-B",
                    "-c",
                    "import py_compile, sys; "
                    "py_compile.compile(sys.argv[1], doraise=True, "
                    "invalidation_mode=py_compile.PycInvalidationMode.UNCHECKED_HASH)",
                    str(candidate),
                ],
                env=compile_env, check=True, capture_output=True, text=True,
            )
            candidate.write_text(fixture)
            self.assertEqual(candidate.read_bytes(), (roots[0] / candidate.name).read_bytes())
            self.assertEqual(len(list(caller_cache.rglob("*.pyc"))), 1)
            cache_before = {
                str(path.relative_to(caller_cache)): path.read_bytes()
                for path in caller_cache.rglob("*") if path.is_file()
            }
            captured = []
            actual_run = subprocess.run

            def observe_child(command, **kwargs):
                result = actual_run(command, **kwargs)
                prefix = Path(kwargs["env"]["PYTHONPYCACHEPREFIX"])
                captured.append((
                    prefix, prefix.exists(), command,
                    kwargs["env"]["PYTHONDONTWRITEBYTECODE"],
                    kwargs["env"]["PYTHONHASHSEED"],
                ))
                return result

            with patch.dict(os.environ, {"PYTHONPYCACHEPREFIX": str(caller_cache)}):
                with patch.object(parity.subprocess, "run", side_effect=observe_child):
                    source, candidate_snapshot = [
                        parity.run_snapshot(sys.executable, ["declaration_cached_fixture"], root)
                        for root in roots
                    ]
                self.assertEqual(os.environ["PYTHONPYCACHEPREFIX"], str(caller_cache))
            values = [
                snapshot["modules"]["declaration_cached_fixture"]["symbols"]
                for snapshot in (source, candidate_snapshot)
            ]
            self.assertEqual(
                values[0]["CACHE_SOURCE_TOKEN"]["value"],
                values[1]["CACHE_SOURCE_TOKEN"]["value"],
            )
            self.assertEqual(
                values[0]["CACHE_SOURCE_TOKEN"]["value"],
                {"kind": "str", "value": "checked source bytes"},
            )
            self.assertEqual(
                values[0]["KNOWN_GLYPH_NAMES"]["value"],
                values[1]["KNOWN_GLYPH_NAMES"]["value"],
            )
            self.assertEqual(len({row[0] for row in captured}), 2)
            for prefix, existed, command, no_write, seed in captured:
                self.assertNotEqual(prefix, caller_cache)
                self.assertFalse(existed)
                self.assertFalse(prefix.exists())
                self.assertFalse(prefix.parent.exists())
                self.assertEqual(command[1], "-B")
                self.assertEqual((no_write, seed), ("1", "0"))
            self.assertEqual(cache_before, {
                str(path.relative_to(caller_cache)): path.read_bytes()
                for path in caller_cache.rglob("*") if path.is_file()
            })
            for root in roots:
                self.assertEqual([p.name for p in root.iterdir()], ["declaration_cached_fixture.py"])
            for snapshot in (source, candidate_snapshot):
                self.assertIsNone(snapshot["runtime"]["extension"])


class AliasTargetOrderTests(unittest.TestCase):
    """Only alias-target inventory order is irrelevant to target identity."""

    def targets(self):
        return [
            {"name": "floor", "target": "math.floor", "identity": True, "status": "tested"},
            {"name": "ceil", "target": "math.ceil", "identity": True, "status": "tested"},
        ]

    def snapshot(self, targets):
        return {
            "runtime": {}, "public_aliases": [],
            "modules": {"alias_fixture": {
                "source_path": "alias_fixture.py", "symbols": {},
                "all": parity.encode(None), "annotations": parity.encode({}),
                "public_aliases": [], "public_alias_targets": targets,
                "import_effects": {"operations": []},
            }},
        }

    def target_row(self, source, candidate):
        result = parity.compare_snapshots(source, candidate)
        return next(row for row in result["verdicts"]
                    if row["path"] == "alias_fixture.<alias_targets>")

    def test_reordered_unique_identities_pass_without_mutating_snapshots(self):
        source = self.snapshot(self.targets())
        candidate = self.snapshot(self.targets()[::-1])
        originals = copy.deepcopy((source, candidate))
        self.assertEqual(self.target_row(source, candidate)["status"], "pass")
        self.assertEqual((source, candidate), originals)

    def test_changed_false_extra_missing_and_duplicate_targets_fail_closed(self):
        original = self.targets()
        changed = copy.deepcopy(original[::-1])
        changed[0]["target"] = "math.trunc"
        false = copy.deepcopy(original)
        false[0]["identity"] = False
        cases = (
            (original, changed),
            (original, false),
            (false, false),
            (original, original + [{"name": "trunc", "target": "math.trunc",
                                    "identity": True, "status": "tested"}]),
            (original, original[:1]),
            (original, original + [original[0]]),
            (original + [original[0]], original + [original[0]]),
        )
        for left, right in cases:
            with self.subTest(left=left, right=right):
                source, candidate = self.snapshot(left), self.snapshot(right)
                originals = copy.deepcopy((source, candidate))
                row = self.target_row(source, candidate)
                self.assertEqual(row["status"], "different")
                self.assertEqual(row["alias_targets"], {"source": left, "candidate": right})
                self.assertEqual((source, candidate), originals)

    def test_unknown_and_other_ordered_metadata_keep_original_verdicts(self):
        unknown = [{"name": "nested", "target": "fixture.Outer.method", "status": "unknown"}]
        self.assertEqual(self.target_row(self.snapshot(unknown), self.snapshot(unknown))["status"],
                         "unknown")
        for field, left, right, suffix in (
            ("all", parity.encode(["floor", "ceil"]),
             parity.encode(["ceil", "floor"]), ".__all__"),
            ("import_effects", {"operations": [{"kind": "first"}, {"kind": "second"}]},
             {"operations": [{"kind": "second"}, {"kind": "first"}]}, ".<import_effects>"),
            ("public_aliases", [["a", "b"]], [], ".<aliases>"),
        ):
            with self.subTest(field=field):
                source, candidate = self.snapshot(self.targets()), self.snapshot(self.targets()[::-1])
                source["modules"]["alias_fixture"][field] = left
                candidate["modules"]["alias_fixture"][field] = right
                result = parity.compare_snapshots(source, candidate)
                row = next(row for row in result["verdicts"] if row["path"].endswith(suffix))
                self.assertEqual(row["status"], "different")
                self.assertEqual(self.target_row(source, candidate)["status"], "pass")


if __name__ == "__main__":
    unittest.main()
