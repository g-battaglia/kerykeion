"""Check aspect geometry against an independent call to the selected native SDK.

The probe emits bits only into memory. This runner retains input IDs, counts and
scalar residuals; it never saves reference vectors or astronomical coordinates.
"""

import json
import math
import os
from pathlib import Path
import struct
import subprocess
import unittest
from unittest.mock import patch

from kerykeion.aspects import utils
from kerykeion.ephemeris_backend.backend import ephe

ROOT = Path(__file__).resolve().parents[2]
MANIFEST = ROOT / "validation/manifests/rust-core/aspect-geometry-inputs.json"


def selected_probe():
    """Select the probe for the live handle, not a historical Swiss-only target."""
    examples = ROOT / "target/debug/examples"
    name = {
        "leb": "aspect_geometry_lib",
        "analytical": "aspect_geometry_swiss",
        "swiss": "aspect_geometry_swiss",
    }[ephe.selected_backend]
    default = examples / (name + (".exe" if os.name == "nt" else ""))
    probe = Path(os.environ.get("KERYKEION_GEOMETRY_PROBE", default))
    if not probe.is_file():
        raise FileNotFoundError(f"Build the {name} Cargo example first (see docs/contributing.md): {probe}")
    return probe


def exact(value):
    """Compare transient complete scalar helper results without saving them."""
    if isinstance(value, float):
        return value.hex()
    if isinstance(value, dict):
        return [(key, exact(item)) for key, item in value.items()]
    return value


def selected_calls(probe):
    """Use the unchanged published geometry, then compare all selected calls."""
    inputs = json.loads(MANIFEST.read_text())
    original = ephe.difdeg2n
    calls, projections = [], 0

    def recorded(first, second):
        result = original(first, second)
        calls.append((first, second, result))
        return result

    for index, (first, second) in enumerate(inputs["pairs"]):
        for extra in (None, *inputs["extra_orbs"]):
            kwargs = {} if extra is None else {"extra_orb": extra}
            with patch.object(ephe, "difdeg2n", recorded):
                captured = utils.get_aspect_from_two_points(inputs["settings"], first, second, **kwargs)
            ordinary = utils.get_aspect_from_two_points(inputs["settings"], first, second, **kwargs)
            if exact(captured) != exact(ordinary):
                raise AssertionError("default projection mismatch: pair-" + str(index))
            projections += 1
    for values in inputs["movements"]:
        with patch.object(ephe, "difdeg2n", recorded):
            captured = utils.calculate_aspect_movement(*values)
        ordinary = utils.calculate_aspect_movement(*values)
        if exact(captured) != exact(ordinary):
            raise AssertionError("default movement projection mismatch")
        projections += 1

    request = "".join(f"{first!r} {second!r}\n" for first, second, _ in calls)
    replies = subprocess.check_output([str(probe)], input=request.encode()).decode().splitlines()
    if len(replies) != len(calls):
        raise AssertionError("independent direct call count mismatch")
    bound, typed, maximum, failures = 0, 0, 0.0, []
    for index, ((_, _, result), line) in enumerate(zip(calls, replies)):
        direct_bits, typed_bits, _ = line.split()
        if struct.pack(">d", result).hex() != direct_bits:
            raise AssertionError("bound/direct bits disagree: selected-call-" + str(index))
        bound += 1
        if typed_bits == direct_bits:
            typed += 1
        else:
            failures.append("selected-call-" + str(index))
            direct = struct.unpack(">d", bytes.fromhex(direct_bits))[0]
            candidate = struct.unpack(">d", bytes.fromhex(typed_bits))[0]
            maximum = max(maximum, abs(direct - candidate))
    return {"public_helper_projections": projections, "direct_geometry_calls": len(calls),
            "default_bound_direct_bit_agreements": bound, "typed_direct_bit_agreements": typed,
            "typed_failing_input_ids": failures, "typed_maximum_absolute_residual_degrees": maximum,
            "input_manifest_swiss_revision": inputs["swiss_revision"], "vectors_retained": False}


def boundary_calls(probe):
    """Reconcile intrinsic threshold, signed-zero and nonfinite operations."""
    threshold = 1e-13
    below, above = math.nextafter(threshold, 0.0), math.nextafter(threshold, math.inf)
    pairs = [("zero", 0.0, 0.0), ("negative-zero", -0.0, 0.0),
             ("below-positive", below, 0.0), ("below-negative", -below, 0.0),
             ("threshold-positive", threshold, 0.0), ("threshold-negative", -threshold, 0.0),
             ("above-positive", above, 0.0), ("above-negative", -above, 0.0),
             ("positive-turn", 360.0, 0.0), ("negative-turn", -360.0, 0.0),
             ("positive-half-turn", 180.0, 0.0), ("negative-half-turn", -180.0, 0.0),
             ("nan", float("nan"), 0.0), ("first-infinity", float("inf"), 0.0),
             ("second-infinity", 0.0, float("inf"))]
    replies = subprocess.check_output([str(probe)], input="".join(
        f"{first!r} {second!r}\n" for _, first, second in pairs).encode()).decode().splitlines()
    if len(replies) != len(pairs):
        raise AssertionError("independent boundary count mismatch")
    bit_agreements, nan_agreements = 0, 0
    for (name, first, second), line in zip(pairs, replies):
        direct_bits, typed_bits, _ = line.split()
        direct = struct.unpack(">d", bytes.fromhex(direct_bits))[0]
        typed = struct.unpack(">d", bytes.fromhex(typed_bits))[0]
        bound = utils.difdeg2n(first, second)
        if math.isnan(direct):
            if not math.isnan(typed) or not math.isnan(bound):
                raise AssertionError("boundary nonfinite mismatch: " + name)
            nan_agreements += 1
        else:
            if direct_bits != typed_bits or struct.pack(">d", bound).hex() != direct_bits:
                raise AssertionError("boundary bits mismatch: " + name)
            bit_agreements += 1
    return {"direct_boundary_calls": len(pairs), "bound_typed_direct_finite_bit_agreements": bit_agreements,
            "bound_typed_direct_nan_class_agreements": nan_agreements, "failed_input_ids": []}


class AspectGeometryPair2Tests(unittest.TestCase):
    """Keep the historical Swiss test IDs while checking each wheel against its own SDK."""

    def test_all_forty_selected_calls_agree_with_direct_consumed_swiss(self):
        proof = selected_calls(selected_probe())
        self.assertEqual(proof["public_helper_projections"], 36)
        self.assertEqual(proof["direct_geometry_calls"], 40)
        self.assertEqual(proof["default_bound_direct_bit_agreements"], 40)
        self.assertEqual(proof["typed_direct_bit_agreements"], 40)
        self.assertEqual(proof["typed_failing_input_ids"], [])
        self.assertEqual(proof["typed_maximum_absolute_residual_degrees"], 0.0)

    def test_threshold_signed_zero_and_nonfinite_match_direct_consumed_swiss(self):
        proof = boundary_calls(selected_probe())
        self.assertEqual(proof["direct_boundary_calls"], 15)
        self.assertEqual(proof["bound_typed_direct_finite_bit_agreements"], 12)
        self.assertEqual(proof["bound_typed_direct_nan_class_agreements"], 3)
        self.assertEqual(proof["failed_input_ids"], [])


if __name__ == "__main__":
    unittest.main()
