"""Direct pinned SDK clock results for the installed invocation tests."""

import json
from pathlib import Path
import subprocess
import tempfile
from compatibility_paths import LEB_FILE as DATA
from utc_sdk_support import LIB_PYTHON, SWISS_PYTHON, sdk_digest


SDK_CLOCK = """
import hashlib, importlib, json, sys
from pathlib import Path

engine, digest, image, requests = sys.argv[1:]
sdk = importlib.import_module(engine)
lib = engine == "libephemeris"
native = importlib.import_module("libephemeris._core") if lib else sdk
path = Path(native.__file__).resolve(strict=True)
assert path.is_relative_to(Path(sys.prefix).resolve())
assert hashlib.sha256(path.read_bytes()).hexdigest() == digest
if lib:
    sdk.set_calc_mode("leb")
    sdk.set_network_policy("sealed")
    sdk.set_leb_file(image)
    assert [row["path"] for row in sdk.get_leb_inventory()["files"]] == [image]
print(json.dumps([getattr(sdk, name)(*args, **kwargs).hex()
                  for name, args, kwargs in json.loads(requests)]))
"""


def sdk_clock(engine, requests):
    python = LIB_PYTHON if engine == "libephemeris" else SWISS_PYTHON
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / DATA.name
        path.symlink_to(DATA.resolve(strict=True))
        result = subprocess.run(
            [python, "-I", "-B", "-c", SDK_CLOCK,
             engine, sdk_digest(engine), str(path), json.dumps(requests)],
            capture_output=True, text=True, timeout=30, check=True,
        )
    return json.loads(result.stdout)
