"""Verify public orb adjustments in degrees, including one-shot aspect iterables."""

import ast
import hashlib
import inspect
import json
import logging
import math
import subprocess
import sys
import unittest
import warnings
from collections.abc import Mapping
from decimal import Decimal
from fractions import Fraction
from pathlib import Path
from types import SimpleNamespace
from typing import Literal, TypeAlias
from unittest.mock import patch

import numpy

from kerykeion import _native
from kerykeion.aspects import orb_utils as orb

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from tools.rust_core.architecture import inspect_native, inspect_python  # noqa: E402

PIN = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"
SOURCE_SHA = "77f2de676721bdf2811a38c8bf564f018298f1e2c740203512b53904fa27f8d8"
LITERALS_SHA = "986fbe8aa7c33e3b185ceb968ebadd2f8e81cd0a286a8c511f98a360656525ee"
HELPERS = (
    "_is_finite_real", "validate_point_orb_adjustments", "lookup_point_adjustment",
    "has_aspect_keyed_adjustments", "_validate_strategy",
    "resolve_pair_orb_adjustments_for_aspects", "resolve_pair_orb_adjustment",
)

# Replacement code reads this name in the original delegate's defining globals;
# each comparison installs a fresh trace there and restores it after the call.
_orb_mutation_trace = None


def declaration_digest(text):
    """Hash unchanged static AST values, excluding only new delegate tokens."""
    def canonical(value):
        if isinstance(value, ast.AST):
            return {"type": type(value).__name__, "fields": {
                field: canonical(child) for field, child in ast.iter_fields(value)
                if field != "type_params" or child
            }}
        if isinstance(value, list):
            return [canonical(child) for child in value]
        return value

    declarations = []
    for node in ast.parse(text).body:
        if isinstance(node, ast.Assign) and any(
            isinstance(target, ast.Name) and target.id == "_NATIVE_ORB_DELEGATES" for target in node.targets
        ):
            continue
        if isinstance(node, (ast.Assign, ast.AnnAssign, ast.ClassDef)):
            declarations.append(canonical(node))
    return hashlib.sha256(json.dumps(declarations, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


def value_envelope(value):
    """Record numeric type/bits and ordered output without normalizing policy."""
    if isinstance(value, float):
        return (type(value).__name__, value.hex())
    if isinstance(value, dict):
        return ("dict", [(value_envelope(key), value_envelope(item)) for key, item in value.items()])
    if isinstance(value, (tuple, list)):
        return (type(value).__name__, [value_envelope(item) for item in value])
    if isinstance(value, Fraction):
        return (type(value).__name__, value.numerator, value.denominator)
    return (type(value).__name__, value)


def error_envelope(error, seen=None):
    """Capture application exceptions, explicit cause, context and suppression."""
    if error is None:
        return None
    seen = set() if seen is None else seen
    if id(error) in seen:
        return ("cycle", type(error).__name__)
    seen.add(id(error))
    return (
        type(error).__module__, type(error).__qualname__, str(error),
        tuple(getattr(error, "__notes__", ())), error.__suppress_context__,
        error_envelope(error.__cause__, seen), error_envelope(error.__context__, seen),
    )


class ItemMapping(Mapping):
    """Supply raw items so unpacking failures are observable independently."""

    def __init__(self, entries):
        self.entries = entries

    def __getitem__(self, key):
        raise KeyError(key)

    def __len__(self):
        return 1

    def __iter__(self):
        return iter(())

    def items(self):
        return iter(self.entries)


class NativeRouteSignal(Exception):
    """A disabled native operation must prevent public execution."""


class PublicOrbPolicy(unittest.TestCase):
    def test_absent_point_does_not_cancel_a_negative_adjustment(self):
        table = {"Pluto": -2.0}
        self.assertFalse(orb.has_aspect_keyed_adjustments(table))
        for strategy in ("max_explicit", "min_explicit", "sum"):
            with self.subTest(strategy=strategy):
                self.assertEqual(orb.resolve_pair_orb_adjustment("Pluto", "Saturn", table, strategy), -2.0)
        self.assertEqual(orb.resolve_pair_orb_adjustment("Pluto", "Saturn", table, "none"), 0.0)

    def test_wildcard_is_distinct_from_zero_and_missing(self):
        adjustment = {"square": 0.0, "*": 1.5}
        self.assertTrue(orb.has_aspect_keyed_adjustments({"Moon": adjustment}))
        self.assertEqual(orb.lookup_point_adjustment(adjustment, "square"), 0.0)
        self.assertEqual(orb.lookup_point_adjustment(adjustment, "trine"), 1.5)
        self.assertEqual(orb.lookup_point_adjustment(adjustment), 1.5)
        self.assertIsNone(orb.lookup_point_adjustment({"square": 0.0}, "trine"))

    def test_iterable_names_keep_first_key_order_and_use_current_values(self):
        table = {"Sun": -1.5, "Moon": {"square": 0.0, "*": 1.0}}
        names = ("square", "trine", "square")
        for inputs in (list(names), names, iter(names), (name for name in names)):
            with self.subTest(container=type(inputs).__name__):
                result = orb.resolve_pair_orb_adjustments_for_aspects("Sun", "Moon", table, "sum", inputs)
                self.assertEqual(list(result.items()), [("square", -1.5), ("trine", -0.5)])

    def test_iteration_finishes_before_strategy_validation_or_table_reads(self):
        table = {"Sun": 1.0}
        failure = RuntimeError("aspect selection failed")

        def names():
            yield "trine"
            table["Sun"] = 2.0

        def broken():
            yield "trine"
            raise failure

        resolve = orb.resolve_pair_orb_adjustments_for_aspects
        self.assertEqual(resolve("Sun", "Moon", table, "sum", names()), {"trine": 2.0})
        with self.assertRaises(RuntimeError) as caught:
            resolve("Sun", "Moon", table, "invalid", broken())
        self.assertIs(caught.exception, failure)

    def test_empty_iterable_still_validates_strategy_and_wildcard_sum(self):
        resolve = orb.resolve_pair_orb_adjustments_for_aspects
        self.assertEqual(resolve("Sun", "Moon", None, "sum", iter(())), {})
        with self.assertRaises(ValueError):
            resolve("Sun", "Moon", None, "invalid", iter(()))
        with self.assertRaises(ValueError):
            resolve("Sun", "Moon", {"Sun": {"*": 1e308}, "Moon": 1e308}, "sum", iter(()))

    def test_invalid_leaf_and_unknown_aspect_diagnostics(self):
        for value in (True, float("inf"), float("nan")):
            with self.subTest(value=value), self.assertRaises(ValueError) as caught:
                orb.validate_point_orb_adjustments({"Moon": {"square": value}})
            self.assertIn("Moon", str(caught.exception))
            self.assertIn("square", str(caught.exception))
        with self.assertLogs("kerykeion.aspects.orb_utils", level="WARNING") as log:
            orb.validate_point_orb_adjustments({"Moon": {"*": 0.5, "typo": 1.0}})
        self.assertEqual(len(log.records), 1)
        self.assertIn("typo", log.records[0].getMessage())
