"""Exact public position witnesses from the admitted SDK process."""

import inspect
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile

from kerykeion.ephemeris_backend import backend
from failures import qualified_exception_class
from utc_sdk_support import LIB_PYTHON, SWISS_PYTHON, admitted_sdk_digest

LEB_FILE = os.environ.get("KERYKEION_LEB_FILE", str(Path.home() / ".libephemeris/leb/base_core.leb2"))
SWISS_PATH = os.environ.get("SWISSEPH_EPHE_DIR", str(Path.home() / ".kerykeion/sweph"))

WORKER = inspect.getsource(qualified_exception_class) + """
import hashlib, importlib, json, struct, sys
from pathlib import Path
engine, digest, data, day, analytical, requests, jpl_file = sys.argv[1:]
sdk = importlib.import_module(engine)
lib = engine == 'libephemeris'
native = importlib.import_module('libephemeris._core') if lib else sdk
path = Path(native.__file__).resolve(strict=True)
assert path.is_relative_to(Path(sys.prefix).resolve())
assert hashlib.sha256(path.read_bytes()).hexdigest() == digest
if lib:
    sdk.set_calc_mode('leb')
    sdk.set_network_policy('sealed')
    sdk.set_leb_file(data)
    files = sdk.get_leb_inventory()['files']
    assert [Path(entry['path']) for entry in files] == [Path(data)]
else:
    sdk.set_ephe_path(data)
    if jpl_file:
        sdk.set_jpl_file(jpl_file)
sdk.set_sid_mode(0)
results = []
for body, flags, site in json.loads(requests):
    if site is not None:
        sdk.set_topo(*site)
    if analytical == "yes":
        flags = (flags & ~7) | 4
    try:
        values, returned = sdk.calc_ut(float(day), body, flags)
    except Exception as error:
        if lib or type(error) is not sdk.Error:
            raise
        results.append(("error", qualified_exception_class(type(error)), str(error)))
    else:
        results.append((struct.pack('!6d', *values).hex(), returned))
print(json.dumps(results))
"""


def sdk_positions(day, requests, *, analytical=False, swiss_path=SWISS_PATH, jpl_file="", engine=None):
    """Use the admitted SDK for the import engine or an explicitly selected owner."""
    if engine is None:
        engine = backend.BACKEND_NAME
    python = LIB_PYTHON if engine == "libephemeris" else SWISS_PYTHON
    with tempfile.TemporaryDirectory() as directory:
        data = swiss_path
        if engine == "libephemeris":
            # Runtime discovers companion groups next to a named image.
            # The candidate uses select_leb(file), which admits exactly one.
            image = Path(LEB_FILE).resolve(strict=True)
            isolated = Path(directory) / image.name
            isolated.symlink_to(image)
            data = str(isolated)
        worker = subprocess.run(
            [python, "-I", "-B", "-c", WORKER,
             engine, admitted_sdk_digest(engine), data,
             str(day), "yes" if analytical else "no", json.dumps(requests), jpl_file],
            capture_output=True, text=True, timeout=60,
        )
    if worker.returncode:
        raise RuntimeError(f"identified position SDK worker failed: {worker.stderr}")
    return {request: tuple(result) for request, result in
            zip(requests, json.loads(worker.stdout), strict=True)}


def assert_sdk_position(test, expected, operation):
    """Compare the diagnostic and the qualified class independently of numeric words."""
    if expected[0] == "error":
        _, error_class, message = expected
        with test.assertRaises(backend.ephe.Error) as caught:
            operation()
        # An identical message is not a substitute for the same qualified class.
        test.assertEqual(str(caught.exception), message)
        test.assertEqual(qualified_exception_class(type(caught.exception)), error_class)
        return
    words, flags = expected
    actual, returned = operation()
    test.assertEqual(returned, flags)
    test.assertTrue(struct.pack("!6d", *actual).hex() == words, "position words differ")
