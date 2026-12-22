"""Historical renderer comparisons must exercise the selected candidate, not a local build."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import kerykeion
from kerykeion import _native
from oracle_inputs import candidate_root


class CandidateOriginTests(unittest.TestCase):
    def test_isolated_probe_loads_the_same_package_and_extension(self):
        # Reproduce the path insertion used by the renderer probes. A checkout
        # extension can have the same version as the wheel but different code.
        script = """
import json, sys
sys.path.insert(0, sys.argv[1])
import kerykeion
from kerykeion import _native
print(json.dumps([kerykeion.__file__, _native.__file__]))
"""
        with tempfile.TemporaryDirectory() as work:
            output = subprocess.check_output(
                [sys.executable, "-IB", "-c", script, str(candidate_root())], cwd=work, timeout=60
            )
        expected = [Path(module.__file__).resolve() for module in (kerykeion, _native)]
        self.assertEqual([Path(path).resolve() for path in json.loads(output)], expected)
