"""Direct SDK results for the installed phenomena invocation tests."""

from contextlib import nullcontext
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile

from compatibility_paths import LEB_FILE as DATA

SWISS_PATH = Path(os.environ.get("SWISSEPH_EPHE_DIR", str(Path.home() / ".kerykeion/sweph")))
SDK_PHENO = """
import hashlib, importlib, json, struct, sys
from pathlib import Path

engine, digest, image, directory, operation, requests, sidereal = sys.argv[1:]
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
else:
    sdk.set_ephe_path(directory)
if sidereal != "null":
    sdk.set_sid_mode(255, *json.loads(sidereal))
rows = []
for day, body, flags in json.loads(requests):
    if not lib:
        flags = (flags & ~7) | 4
    try:
        values = getattr(sdk, operation)(day, body, flags)
    except sdk.Error as error:
        rows.append(["error", type(error).__name__, str(error), vars(error)])
    else:
        rows.append(["ok", struct.pack("!20d", *values).hex()])
print(json.dumps(rows))
"""


def assert_native_phenomena(case, ephe, error_type, operation, engines, requests, *, user_mode=None):
    for engine in engines:
        with case.subTest(engine=engine), tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / DATA.name
            path.symlink_to(DATA.resolve(strict=True))
            if engine == "libephemeris":
                ephe.select_leb(str(path))
            else:
                ephe.select_analytical()
                ephe.set_ephe_path(str(SWISS_PATH))
            digest = (os.environ["KERYKEION_TEST_LIB_SDK_NATIVE_SHA256"]
                      if engine == "libephemeris" else os.environ["KERYKEION_TEST_SDK_NATIVE_SHA256"])
            reference = subprocess.run(
                [os.environ["KERYKEION_SOURCE_PYTHON"], "-I", "-B", "-c", SDK_PHENO,
                 engine, digest, str(path), str(SWISS_PATH), operation, json.dumps(requests), json.dumps(user_mode)],
                capture_output=True, text=True, timeout=30, check=True,
            )
            expected = json.loads(reference.stdout)
            session = nullcontext()
            if user_mode is not None:
                from kerykeion.ephemeris_backend.backend import ephemeris_session

                epoch, offset = user_mode
                session = ephemeris_session(
                    zodiac_type="Sidereal",
                    sidereal_mode="USER",
                    custom_ayanamsa_t0=epoch,
                    custom_ayanamsa_ayan_t0=offset,
                )
            with session:
                rows = []
                for day, body, flags in requests:
                    try:
                        values = getattr(ephe, operation)(day, body, flags)
                    except error_type as error:
                        rows.append(["error", type(error).__name__, str(error), vars(error)])
                    else:
                        case.assertIs(type(values), tuple)
                        rows.append(["ok", struct.pack("!20d", *values).hex()])
            case.assertEqual(rows, expected)


SDK_ARGUMENT_ERRORS = """
import hashlib, importlib, json, sys
from pathlib import Path
engine, digest, operation, requests = sys.argv[1:]
sdk = importlib.import_module(engine)
native = importlib.import_module("libephemeris._core") if engine == "libephemeris" else sdk
path = Path(native.__file__).resolve(strict=True)
assert path.is_relative_to(Path(sys.prefix).resolve())
assert hashlib.sha256(path.read_bytes()).hexdigest() == digest
rows = []
for args, kwargs in json.loads(requests):
    try:
        getattr(sdk, operation)(*args, **kwargs)
    except (TypeError, OverflowError) as error:
        rows.append([type(error).__name__, str(error), vars(error)])
    else:
        raise AssertionError("malformed request was accepted")
print(json.dumps(rows))
"""


def assert_phenomena_argument_errors(case, ephe, engine, operation, day_name):
    day = 2451545.
    requests = [
        ([], {}), ([day], {}), ([day, 0, 2, 0], {}), ([], {"bad": 0}),
        ([day, 0], {day_name: day}), ([day, 0], {"planet": 0}),
        ([day, 0, 2], {"flags": 2}), ([day], {"bad": 0}), ([day, 0], {"bad": 0}),
        ([None, 0], {}), ([day, None], {}), ([day, 0], {"flags": None}),
        ([day, 0], {"flags": 2**31}), ([day, 0], {"flags": 2**65}),
    ]
    key = ("KERYKEION_TEST_LIB_SDK_NATIVE_SHA256" if engine == "libephemeris"
           else "KERYKEION_TEST_SDK_NATIVE_SHA256")
    executable = os.environ["KERYKEION_SOURCE_PYTHON"]
    digest = os.environ[key]
    result = subprocess.run(
        [executable, "-I", "-B", "-c", SDK_ARGUMENT_ERRORS,
         engine, digest, operation, json.dumps(requests)],
        capture_output=True, text=True, timeout=30, check=True,
    )
    expected = json.loads(result.stdout)
    case.assertEqual(len(expected), len(requests))
    method = getattr(ephe, operation)
    for (args, kwargs), row in zip(requests, expected):
        with case.subTest(engine=engine, args=args, kwargs=kwargs):
            with case.assertRaises((TypeError, OverflowError)) as caught:
                method(*args, **kwargs)
            error = caught.exception
            case.assertEqual([type(error).__name__, str(error), vars(error)], row)
