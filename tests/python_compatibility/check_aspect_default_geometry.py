"""Finite default aspect geometry against an independently linked Swiss probe.

The probe reads two decimal-degree inputs per line and returns transient direct/
typed f64 bits plus an equality flag. Results stay in process memory; this
command emits scalar counts/identity only. Application-source proof uses a
separate synthetic provider and never enters this numerical check.
"""

import argparse
import json
import struct
import subprocess
from pathlib import Path
from unittest.mock import patch

from kerykeion import _native
from kerykeion.aspects import utils
from kerykeion.ephemeris_backend import backend


def fingerprint(value):
    """Preserve field order and f64 bits during an in-memory comparison."""
    if isinstance(value, float):
        return (float, struct.pack(">d", value))
    if isinstance(value, dict):
        return [(key, fingerprint(item)) for key, item in value.items()]
    return (type(value), value)


def main():
    """Check finite default routes using the consumed immutable Swiss C library."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--probe", type=Path, required=True)
    parser.add_argument("--inputs", type=Path, required=True)
    args = parser.parse_args()
    inputs = json.loads(args.inputs.read_text())
    assert inputs["swiss_revision"] == "b7584496f08839df38e59b36dd83b0907170ebed"
    process = subprocess.Popen([str(args.probe.resolve())], stdin=subprocess.PIPE,
                               stdout=subprocess.PIPE, text=True)
    calls = 0
    typed_geometry_agreements = 0
    typed_maximum_residual = 0.0
    typed_failing_input_ids = set()
    typed_categories = {}
    input_id = ""
    bound_geometry = utils.difdeg2n

    def direct(first, second):
        """Read one independent raw C result transiently, without a fixture file."""
        nonlocal calls, typed_geometry_agreements, typed_maximum_residual
        process.stdin.write(f"{first!r} {second!r}\n")
        process.stdin.flush()
        words = process.stdout.readline().split()
        assert len(words) == 3 and words[2] in {"true", "false"}, "malformed direct geometry reply"
        direct_value = struct.unpack(">d", bytes.fromhex(words[0]))[0]
        typed_value = struct.unpack(">d", bytes.fromhex(words[1]))[0]
        assert fingerprint(bound_geometry(first, second)) == fingerprint(direct_value), "default bound/direct C bits mismatch"
        calls += 1
        typed_geometry_agreements += words[2] == "true"
        if words[2] == "false":
            typed_failing_input_ids.add(input_id)
            residual = abs(direct_value - typed_value)
            typed_maximum_residual = max(typed_maximum_residual, residual)
            category = "zero-sign" if residual == 0.0 else "finite-rounding"
            typed_categories[category] = typed_categories.get(category, 0) + 1
        return direct_value

    checks = 0
    try:
        backend.ephe.select_swiss()
        for index, (first, second) in enumerate(inputs["pairs"]):
            input_id = f"pair-{index}"
            assert fingerprint(utils.difdeg2n(first, second)) == fingerprint(direct(first, second))
            checks += 1
            for extra in inputs["extra_orbs"]:
                actual = utils.get_aspect_from_two_points(inputs["settings"], first, second, extra)
                with patch.object(utils, "difdeg2n", direct):
                    expected = utils.get_aspect_from_two_points(inputs["settings"], first, second, extra)
                assert fingerprint(actual) == fingerprint(expected), "default verdict geometry mismatch"
                checks += 1
        for index, movement in enumerate(inputs["movements"]):
            input_id = f"movement-{index}"
            actual = utils.calculate_aspect_movement(*movement)
            with patch.object(utils, "difdeg2n", direct):
                expected = utils.calculate_aspect_movement(*movement)
            assert actual == expected, "default movement geometry mismatch"
            checks += 1
    finally:
        process.stdin.close()
        returncode = process.wait(timeout=10)
        assert returncode == 0
    print(json.dumps({"passed": checks, "failed": 0, "direct_geometry_calls": calls,
                      "typed_geometry_agreements": typed_geometry_agreements,
                      "default_bound_direct_bit_agreements": calls,
                      "typed_failing_input_ids": sorted(typed_failing_input_ids),
                      "typed_maximum_absolute_residual_degrees": typed_maximum_residual,
                      "typed_mismatch_categories": typed_categories,
                      "typed_geometry_distinction_unresolved": typed_geometry_agreements != calls,
                      "swiss_revision": inputs["swiss_revision"],
                      "native_engine_version": _native.native_swiss_version(),
                      "astronomical_vectors_retained": False}))


if __name__ == "__main__":
    main()
