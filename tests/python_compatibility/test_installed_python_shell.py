"""Public application smoke for the Python shell without a Python CLI bridge."""

import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import SOURCE_PYTHON, SOURCE_REPOSITORY

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from tools.rust_core.differential import run_manifest


class PythonShellTests(unittest.TestCase):
    def test_source_application_contract_without_cli(self):
        cases = []
        for name in ("normalize_degree", "normalize_longitude", "wrap_180"):
            for degree in (-720.1, -360, -0.0, 0, 29.999999, 180, 359.999999, 360):
                cases.append({"id": f"{name}:{degree}",
                              "call": "kerykeion.utilities.core." + name,
                              "args": [degree]})
        for index, (name, args) in enumerate((
            ("angular_separation", [350, 10]),
            ("circular_mean", [350, 10]),
            ("format_absolute_degrees", [149.99687, 2]),
            ("format_degrees_below_bound", [29.999999, 30, 2]),
            ("validate_latitude", [91]),
            ("validate_longitude", [-181]),
            ("get_kerykeion_point_from_degree", [359.999999, "Sun", "AstrologicalPoint"]),
            ("calculate_moon_phase", [180, 0]),
        )):
            cases.append({"id": f"public:{index}",
                          "call": "kerykeion.utilities.core." + name, "args": args})
        source = Path(os.environ.get("KERYKEION_SOURCE_ROOT", ROOT / "target/rust-core/source-f7608a1"))
        source_python = SOURCE_PYTHON
        with tempfile.TemporaryDirectory(prefix="s1-python-shell-") as directory:
            manifest = Path(directory) / "inputs.json"
            manifest.write_text(json.dumps({"search": False, "cases": cases}))
            results = run_manifest(manifest, source_python, source, Path(sys.executable),
                                   SOURCE_REPOSITORY)
        self.assertEqual(len(results), len(cases))
        self.assertEqual([row["id"] for row in results if not row["passed"]], [])

    def test_native_delegation_and_canonical_mutable_models(self):
        from kerykeion import _native
        from kerykeion.schemas.models import KerykeionPointModel, LunarPhaseModel
        from kerykeion.utilities import core

        self.assertFalse(hasattr(_native, "cli_execute"))
        with patch.object(_native, "utility_normalize_degree", return_value=173.0) as native:
            self.assertEqual(core.normalize_degree(10), 173.0)
            native.assert_called_once_with(angle=10)
        point = core.get_kerykeion_point_from_degree(12, "Sun", "AstrologicalPoint")
        self.assertIs(type(point), KerykeionPointModel)
        point.abs_pos = 45.0
        self.assertEqual(point.model_dump()["abs_pos"], 45.0)
        phase = core.calculate_moon_phase(180, 0)
        self.assertIs(type(phase), LunarPhaseModel)
        phase.moon_phase = 14
        self.assertEqual(phase.model_dump()["moon_phase"], 14)


if __name__ == "__main__":
    unittest.main()
