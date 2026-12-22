"""Compare public longitude crossing outcomes with independent Swiss runs."""

import json
from pathlib import Path
import subprocess

from kerykeion.ephemeris_backend import backend

from compatibility_paths import SOURCE_PYTHON
from failures import assert_raises_public


def assert_swiss_longitude_crossing(test, method, data, *args):
    """Compare the installed public outcome to an independent Swiss engine."""
    worker = """
import json
from pathlib import Path
import sys
import swisseph as source

assert Path(source.__file__).resolve().is_relative_to(Path(sys.prefix).resolve())
assert source.version == "2.10.03"
method, data, arguments = sys.argv[1:]
source.set_ephe_path(data)
try:
    result = getattr(source, method)(*json.loads(arguments))
except source.Error as error:
    assert type(error) is source.Error
    outcome = ["sdk-error", None]
else:
    assert type(result) is float
    outcome = ["value", result.hex()]
print(json.dumps(outcome))
"""
    result = subprocess.run(
        [str(SOURCE_PYTHON), "-I", "-B", "-c", worker, method,
         str(Path(data).resolve(strict=True)), json.dumps(args)],
        capture_output=True, text=True, timeout=45, check=True,
    )
    kind, expected = json.loads(result.stdout)
    operation = getattr(backend.ephe, method)
    if kind == "sdk-error":
        # The public facade exposes the SDK's error as backend.Error.
        assert_raises_public(backend.Error, lambda: operation(*args))
        return
    test.assertEqual(kind, "value")
    value = operation(*args)
    test.assertIs(type(value), float)
    test.assertEqual(value.hex(), expected)
