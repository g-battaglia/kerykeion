"""Public polar wrappers in isolated pinned Source and candidate processes.

Only a supplied public provider runs: synthetic arrays are application inputs,
not reference astronomy. Results and log/callback observations stay in RAM.
"""
from __future__ import annotations

import contextlib
import io
import json
import logging
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests/python_compatibility"))
from failures import qualified_exception_class
from installed_differential import differential


class PolarError(Exception):
    """Public provider failure with measured epoch metadata."""

    def __init__(self, threshold=65.5):
        super().__init__("owned polar refusal")
        self.threshold = threshold
        self.obliquity = 24.5


class Cancel(BaseException):
    """Documented provider cancellation, never an ordinary retry failure."""


class Provider:
    PolarCircleError = PolarError
    Error = RuntimeError

    def __init__(self, events, mode, threshold):
        self.events, self.mode, self.calls = events, mode, 0
        self.original = PolarError(threshold)
        self.retry = Cancel("owned cancellation") if mode == "cancel" else ValueError("owned retry refusal")
        self.arrays = ([float(value) for value in range(0, 360, 30)],
                       (0.0, 270.0, 11.0, 19.0, 23.0, 41.0, 73.0, 89.0),
                       [float(value) for value in range(12)], tuple(float(value) for value in range(8)))

    def houses_ex2(self, day, latitude, longitude, system, flags):
        self.events.append(["houses", day, latitude, longitude, system.decode("ascii"), flags])
        self.calls += 1
        if self.calls == 1 and self.mode != "success":
            raise self.original
        if self.mode in ("retry_error", "cancel"):
            raise self.retry
        return self.arrays

    def house_name(self, system):
        self.events.append(["name", system.decode("ascii")])
        if self.mode == "name_error":
            raise LookupError("owned advisory failure")
        return {b"P": "Placidus", b"O": "Porphyry", b"G": "Gauquelin"}[system]


def snapshot():
    from kerykeion.ephemeris_backend import backend
    from kerykeion.utilities import core
    results = {}
    cases = [
        ("success", "success", b"P", 70.0, "substitute_system", 65.5),
        ("substitute", "polar", b"P", 70.0, "substitute_system", 65.5),
        ("clamp", "polar", b"P", -70.0, "clamp_latitude", 65.5),
        ("sectors", "polar", b"G", 70.0, "substitute_system", 65.5),
        ("retry", "retry_error", b"P", 70.0, "substitute_system", 65.5),
        ("cancel", "cancel", b"P", 70.0, "substitute_system", 65.5),
        ("advisory", "name_error", b"P", 70.0, "substitute_system", 65.5),
        ("unrelated", "polar", b"P", 50.0, "substitute_system", None),
        ("strategy", "polar", b"P", 70.0, "unknown", 65.5),
    ]
    for operation in ("houses_ex2_with_polar_fallback_ex", "houses_ring_with_polar_fallback",
                      "houses_ex2_with_polar_fallback"):
        for label, mode, system, latitude, strategy, threshold in cases:
            if operation == "houses_ex2_with_polar_fallback" and label in ("clamp", "strategy"):
                continue
            events = []
            provider = Provider(events, mode, threshold)
            if system == b"G":
                provider.arrays = ([float(value) for value in range(0, 360, 10)], *provider.arrays[1:])

            class Capture(logging.Handler):
                def emit(self, record):
                    events.append(["log", record.name, record.levelname, record.getMessage()])

            handler = Capture()
            loggers = [logging.getLogger("kerykeion.ephemeris_backend.backend"),
                       logging.getLogger("kerykeion.utilities")]
            levels = [logger.level for logger in loggers]
            for logger in loggers:
                logger.setLevel(logging.INFO)
                logger.addHandler(handler)
            try:
                with patch.object(backend, "ephe", provider), patch.object(backend, "POLAR_HOUSES_ERROR_TYPES", (PolarError,)):
                    kwargs = {"context": "owned polar wrapper"}
                    if operation != "houses_ex2_with_polar_fallback":
                        kwargs["polar_strategy"] = strategy
                    try:
                        answer = getattr(backend, operation)(1.0, latitude, 2.0, system, 3, **kwargs)
                        ring = operation == "houses_ring_with_polar_fallback"
                        compatible = operation == "houses_ex2_with_polar_fallback"
                        arrays = (answer.cusps, answer.ascmc, answer.cusps_speed, answer.ascmc_speed) if ring else answer[:4]
                        fallback = None if compatible else answer.polar_fallback if ring else answer[4]
                        result = {"arrays": arrays, "types": [type(value).__name__ for value in arrays],
                                  "original_arrays": all(value is expected for value, expected in zip(arrays, provider.arrays)),
                                  "fallback": None if fallback is None else fallback.model_dump(mode="json"),
                                  "fields_set": None if fallback is None else sorted(fallback.model_fields_set)}
                        if ring:
                            result.update(angle_houses=answer.angle_houses, coincident_cusps=answer.coincident_cusps,
                                          ring_type=type(answer).__name__)
                    except BaseException as error:
                        result = {"error": qualified_exception_class(type(error)),
                                  "original_error": error is provider.original, "retry_error": error is provider.retry}
                expected_error = label in ("retry", "cancel", "unrelated", "strategy")
                assert ("error" in result) == expected_error, operation + "/" + label + ": unexpected outcome class"
                result["events"] = events
                results[operation + "/" + label] = result
            finally:
                for logger, level in zip(loggers, levels):
                    logger.removeHandler(handler)
                    logger.setLevel(level)
    # The public ring's two configuration leaves are captured once at entry.
    provider = Provider([], "success", 65.5)
    provider.arrays[0][1] = 0.0
    with patch.object(backend, "ephe", provider), patch.object(core, "ANGLE_CUSP_INDEX", {"medium_coeli": 9, "ascendant": 0}), patch.object(core, "ON_CUSP_TOLERANCE_DEGREES", 1e-7):
        ring = backend.houses_ring_with_polar_fallback(1.0, 70.0, 2.0, b"P", 3)
        results["settings/ring"] = {"angle_houses": ring.angle_houses, "order": list(ring.angle_houses),
                                    "coincident_cusps": ring.coincident_cusps, "events": provider.events}
    return results


class EphePolarDifferential(unittest.TestCase):
    def test_three_public_wrappers_match_source_with_identical_provider(self):
        differential(self, Path(__file__).resolve())


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--snapshot":
        sys.path.insert(0, sys.argv[2])
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            result = snapshot()
        print(json.dumps(result, ensure_ascii=False))
    else:
        unittest.main()
