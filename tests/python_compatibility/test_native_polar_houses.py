"""Essential public polar-wrapper routes with one identical synthetic provider.

The same public provider runs both wrappers. Geometry uses the real typed
utility kernels; no private namespace or calculation helper is replaced.
"""
from __future__ import annotations

import ast
import builtins
import dataclasses
import hashlib
import math
import logging
import subprocess
import unittest
from types import SimpleNamespace
from typing import Optional, Sequence
from unittest.mock import patch

from compatibility_paths import SOURCE_REPOSITORY
from kerykeion import _native
from kerykeion.ephemeris_backend import backend
from kerykeion.utilities import core

PIN = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"
SOURCE = subprocess.check_output(
    ["git", "-C", str(SOURCE_REPOSITORY), "show", f"{PIN}:kerykeion/ephemeris_backend/backend.py"],
    text=True,
)
SOURCE_UTILITIES = subprocess.check_output(
    ["git", "-C", str(SOURCE_REPOSITORY), "show", f"{PIN}:kerykeion/utilities/core.py"],
    text=True,
)
NAMES = {
    "_resolve_polar_houses_error_types", "_house_system_name", "_clamp_inside_polar_limit",
    "houses_ex2_with_polar_fallback", "houses_ex2_with_polar_fallback_ex", "HouseRing", "houses_ring_with_polar_fallback",
}


class PolarError(Exception):
    threshold = 65.5
    obliquity = 24.5


class Provider:
    PolarCircleError = PolarError
    Error = RuntimeError

    def __init__(self, events, mode):
        self.events, self.mode, self.count = events, mode, 0
        self.arrays = ([float(value) for value in range(0, 360, 30)], [0.0, 270.0, 11.0, 19.0, 23.0, 41.0, 73.0, 89.0], [float(value) for value in range(12)], [float(value) for value in range(8)])
        self.original, self.retry = PolarError("original"), ValueError("retry")

    def houses_ex2(self, *args):
        self.events.append(("houses", args))
        self.count += 1
        if self.mode != "success" and self.count == 1:
            raise self.original
        if self.mode == "retry_error":
            raise self.retry
        return self.arrays

    def house_name(self, value):
        self.events.append(("name", value))
        return {b"P": "Placidus", b"O": "Porphyry", b"G": "Gauquelin"}[value]


def source_namespace(provider, logger):
    nodes = [n for n in ast.parse(SOURCE).body if isinstance(n, (ast.FunctionDef, ast.ClassDef)) and n.name in NAMES]
    assert len(nodes) == 7
    namespace = dict(
        __name__=__name__, dataclass=dataclasses.dataclass, field=dataclasses.field,
        Optional=Optional, Sequence=Sequence, math=math, ephe=provider,
        _backend_module=provider, logger=logger, _POLAR_FALLBACK_HSYS=b"O",
        _NON_QUADRANT_HOUSE_SYSTEMS=frozenset({b"G"}),
        _POLAR_STRATEGIES=("substitute_system", "clamp_latitude"),
    )
    # The original wrapper imports a private latitude constant that is no
    # longer present in the candidate's minimal facade. Reference execution
    # must use the pinned helper and constant, not a guessed constant or the
    # candidate implementation. Keep the original wrapper AST unchanged and
    # redirect only its local utility import; never patch candidate modules.
    utilities = []
    for node in ast.parse(SOURCE_UTILITIES).body:
        if isinstance(node, ast.FunctionDef) and node.name in {
            "validate_latitude", "check_and_adjust_polar_latitude"
        }:
            utilities.append(node)
        elif isinstance(node, ast.Assign) and any(
            isinstance(target, ast.Name) and target.id == "_POLAR_LATITUDE_LIMIT"
            for target in node.targets
        ):
            utilities.append(node)
    assert len(utilities) == 3
    utility_namespace = {"logger": logging.getLogger("kerykeion.utilities"),
                         "KerykeionException": core.KerykeionException}
    exec(compile(ast.Module(body=utilities, type_ignores=[]), "<pinned-polar-utilities>", "exec"), utility_namespace)
    reference_utilities = SimpleNamespace(
        _POLAR_LATITUDE_LIMIT=utility_namespace["_POLAR_LATITUDE_LIMIT"],
        check_and_adjust_polar_latitude=utility_namespace["check_and_adjust_polar_latitude"],
        # Ring geometry intentionally shares the typed public utility kernels;
        # these tests isolate wrapper policy rather than act as their oracle.
        angle_house_identities=core.angle_house_identities,
        coincident_cusp_groups=core.coincident_cusp_groups,
    )

    def reference_import(name, globals=None, locals=None, fromlist=(), level=0):
        """Resolve only Source's utility import inside this reference namespace."""
        if name == "kerykeion.utilities.core" and level == 0:
            return reference_utilities
        return builtins.__import__(name, globals, locals, fromlist, level)

    namespace["__builtins__"] = dict(vars(builtins), __import__=reference_import)
    exec(compile(ast.Module(body=nodes, type_ignores=[]), "<pinned-polar-wrappers>", "exec"), namespace)
    namespace["POLAR_HOUSES_ERROR_TYPES"] = namespace["_resolve_polar_houses_error_types"]()
    return namespace


class PolarHousesEssentials(unittest.TestCase):
    def test_public_native_entry_and_exact_owned_declarations(self):
        for name in NAMES - {name for name in NAMES if name.startswith('_')}:
            self.assertTrue(hasattr(backend, name), name)
        import kerykeion.ephemeris_backend as package
        self.assertIs(package.HouseRing, backend.HouseRing)
        self.assertIs(package.houses_ex2_with_polar_fallback_ex, backend.houses_ex2_with_polar_fallback_ex)
        sentinel = RuntimeError("native-polar-entry")
        calls = [
            (backend.houses_ex2_with_polar_fallback, "ephe_polar_compatible"),
            (backend.houses_ex2_with_polar_fallback_ex, "ephe_polar_extended"),
            (backend.houses_ring_with_polar_fallback, "ephe_polar_ring"),
        ]
        for method, entry in calls:
            with patch.object(_native, entry, side_effect=sentinel):
                with self.assertRaises(RuntimeError) as caught:
                    method(1.0, 70.0, 0.0, b"P", 0)
                self.assertIs(caught.exception, sentinel)
        self.assertEqual([f.name for f in dataclasses.fields(backend.HouseRing)],
                         ["cusps", "ascmc", "cusps_speed", "ascmc_speed", "polar_fallback", "angle_houses", "coincident_cusps"])
        self.assertTrue(backend.HouseRing.__dataclass_params__.frozen)
        self.assertEqual(hashlib.sha256(SOURCE.encode()).hexdigest(),
                         "cf0526dccde5d382f764ac73dec0e12a3af4aca13c4b52d7fb14abd20e39f4e2")

    def run_case(self, native, mode, hsys=b"P", ring=False, compatible=False,
                 latitude=70.0, strategy="substitute_system", threshold=65.5,
                 configure=None):
        events = []
        provider = Provider(events, mode)
        provider.original.threshold = threshold
        if configure is not None:
            configure(provider)
        logger = logging.getLogger("kerykeion.ephemeris_backend.backend")
        namespace = vars(backend) if native else source_namespace(provider, logger)
        replacements = dict(ephe=provider, POLAR_HOUSES_ERROR_TYPES=(PolarError,))

        class Capture(logging.Handler):
            def emit(self, record):
                events.append(("log", record.name, record.levelno, record.getMessage()))

        handler = Capture()
        loggers = [logger, logging.getLogger("kerykeion.utilities")]
        levels = [item.level for item in loggers]
        for item in loggers:
            item.addHandler(handler)
            item.setLevel(logging.INFO)
        try:
            with patch.dict(namespace, replacements):
                name = ('houses_ex2_with_polar_fallback' if compatible else
                        'houses_ring_with_polar_fallback' if ring else 'houses_ex2_with_polar_fallback_ex')
                kwargs = {"context": "synthetic"}
                if not compatible:
                    kwargs["polar_strategy"] = strategy
                try:
                    answer = namespace[name](1.0, latitude, 2.0, hsys, 3, **kwargs)
                except BaseException as error:
                    if (mode != "retry_error" and strategy in ("substitute_system", "clamp_latitude")
                            and not (threshold is None and abs(latitude) <= 66.0)):
                        raise
                    if mode == "retry_error":
                        if isinstance(provider.retry, Exception):
                            self.assertIs(error, provider.original)
                            self.assertIs(error.__cause__, provider.retry)
                        else:
                            self.assertIs(error, provider.retry)
                    return (type(error).__name__, str(error),
                            None if error.__cause__ is None else type(error.__cause__).__name__,
                            None if error.__cause__ is None else str(error.__cause__)), events
        finally:
            for item, level in zip(loggers, levels):
                item.removeHandler(handler)
                item.setLevel(level)
        arrays = (answer.cusps, answer.ascmc, answer.cusps_speed, answer.ascmc_speed) if ring else answer[:4]
        for actual, expected in zip(arrays, provider.arrays):
            self.assertIs(actual, expected)
        fallback = None if compatible else answer.polar_fallback if ring else answer[4]
        result = [*arrays, fallback.model_dump() if fallback else None,
                  None if fallback is None else sorted(fallback.model_fields_set)]
        if ring:
            result.extend([answer.angle_houses, answer.coincident_cusps])
        return result, events

    def test_identical_source_provider_success_retry_clamp_and_original_cause(self):
        for mode, hsys in [("success", b"P"), ("polar", b"P"), ("polar", b"G"), ("retry_error", b"P")]:
            with self.subTest(mode=mode, hsys=hsys):
                self.assertEqual(self.run_case(False, mode, hsys), self.run_case(True, mode, hsys))

    def test_compatible_four_array_view_matches_source(self):
        for mode in ['success', 'polar', 'retry_error']:
            with self.subTest(mode=mode):
                self.assertEqual(self.run_case(False, mode, compatible=True),
                                 self.run_case(True, mode, compatible=True))

    def test_ring_geometry_and_nonpolar_failures_match_public_policy(self):
        self.assertEqual(self.run_case(False, "polar", ring=True), self.run_case(True, "polar", ring=True))
        for args in [(), ("backend_failure",), ("backend_failure", "within polar circle"),
                     ("backend_failure", 4, ()), ("invalid_configuration", "unrelated", ()),
                     ("backend_failure", "unrelated", ())]:
            original = _native.NativeCalculationError(*args)
            provider = SimpleNamespace(houses_ex2=lambda *values: (_ for _ in ()).throw(original))
            with patch.object(backend, "ephe", provider), patch.object(backend, "POLAR_HOUSES_ERROR_TYPES", ()):
                with self.assertRaises(_native.NativeCalculationError) as caught:
                    backend.houses_ex2_with_polar_fallback_ex(1.0, 70.0, 0.0, b"P", 0)
                self.assertIs(caught.exception, original)

    def test_strategy_threshold_and_optional_names_keep_source_errors_and_order(self):
        cases = [
            dict(mode="polar", strategy="clamp_latitude"),
            dict(mode="polar", strategy="clamp_latitude", latitude=-70.0),
            dict(mode="polar", threshold=None),
            dict(mode="polar", threshold=None, latitude=50.0),
            dict(mode="polar", threshold=64.0, latitude=65.0, strategy="clamp_latitude"),
            dict(mode="polar", strategy="unknown"),
            dict(mode="polar", configure=lambda provider: setattr(provider, "house_name", None)),
            dict(mode="polar", configure=lambda provider: setattr(provider, "house_name", lambda value: (_ for _ in ()).throw(ValueError("advisory")))),
        ]
        for index, options in enumerate(cases):
            with self.subTest(index=index):
                self.assertEqual(self.run_case(False, **options), self.run_case(True, **options))
        result, events = self.run_case(True, "polar", strategy="unknown")
        self.assertEqual(result[0], "ValueError")
        self.assertEqual(events, [])

    def test_cancellation_and_mutable_ring_settings_are_public_extensions(self):
        class Cancel(BaseException):
            pass
        def cancel_retry(provider):
            provider.retry = Cancel("owned cancellation")
        self.assertEqual(self.run_case(False, "retry_error", configure=cancel_retry),
                         self.run_case(True, "retry_error", configure=cancel_retry))
        indices = {"medium_coeli": 9, "ascendant": 0}
        def coincident(provider):
            provider.arrays[0][1] = 0.0
        with patch.object(core, "ANGLE_CUSP_INDEX", indices), patch.object(core, "ON_CUSP_TOLERANCE_DEGREES", 1e-7):
            self.assertEqual(self.run_case(False, "success", ring=True, configure=coincident),
                             self.run_case(True, "success", ring=True, configure=coincident))
        def sectors(provider):
            provider.arrays = ([float(value) for value in range(0, 360, 10)], *provider.arrays[1:])
        self.assertEqual(self.run_case(False, "polar", hsys=b"G", ring=True, configure=sectors),
                         self.run_case(True, "polar", hsys=b"G", ring=True, configure=sectors))

    def test_polar_declaration_prefers_specific_actual_exception_class(self):
        for provider, expected in [
            (SimpleNamespace(PolarCircleError=PolarError, Error=RuntimeError), (PolarError,)),
            (SimpleNamespace(PolarCircleError=4, Error=RuntimeError), (RuntimeError,)),
            (SimpleNamespace(PolarCircleError=object, Error=object), ()),
            (SimpleNamespace(), ()),
        ]:
            self.assertEqual(_native.ephe_polar_error_types(provider=provider), expected)


if __name__ == "__main__":
    unittest.main()
