"""Compare complete TT position records using the same configured SDK inputs."""

import json
import math
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import warnings

from angular_invocation_sdk_support import OBSERVE, sdk

POSITION_OBSERVE = OBSERVE.replace(
    '    if kind == "decimal":',
    '''    if kind == "index":
        class Index:
            def __index__(self):
                return 1
        return Index()
    if kind == "decimal":''',
).replace(
    '            record = {"error": qualified_exception_class(type(error))}',
    '''            record = {"error": qualified_exception_class(type(error))}
            fields = {"ConfigurationError": ("missing_config", "suggestion"),
                      "UnknownBodyError": ("body_id",)}
            for field in fields.get(type(error).__name__, ()):
                record[field] = getattr(error, field)''',
)
DRIVER = sdk.DRIVER + "import math, struct\n" + POSITION_OBSERVE + """
if sys.argv[3] == "libephemeris":
    ephe.set_calc_mode("leb")
    ephe.set_network_policy("sealed")
    ephe.set_precision_tier("base")
    ephe.set_leb_file(sys.argv[5])
    assert [row["path"] for row in ephe.get_leb_inventory()["files"]] == [sys.argv[5]]
else:
    ephe.set_ephe_path(sys.argv[5])

results = []
for args, kwargs, mode, site in json.loads(sys.argv[2]):
    if mode is not None:
        if sys.argv[3] == "swisseph":
            ephe.set_ephe_path(sys.argv[5])
        ephe.set_sid_mode(*mode)
    if site is not None:
        ephe.set_topo(*site)
    results.append(observe(ephe, sys.argv[6], args, kwargs))
print(json.dumps(results))
"""
_context = {
    "struct": struct,
    "math": math,
    "warnings": warnings,
    "qualified_exception_class": sdk.qualified_exception_class,
}
exec(POSITION_OBSERVE, _context)
observe = _context["observe"]


def lib_calc_errors(test, args, actual, expected):
    """Check both declared exception classes at the raw SDK and public boundaries."""
    if args == (2451545.0, 0, 258 | 32768):
        name = "ConfigurationError"
        sdk_fields = {
            "missing_config": "observer_location",
            "suggestion": "set an observer (set_topo) before requesting FLG_TOPOCTR",
        }
        public_fields = {"missing_config": None, "suggestion": None}
    elif args == (2451545.0, 999999, 258):
        name = "UnknownBodyError"
        sdk_fields = public_fields = {"body_id": 999999}
    else:
        return False
    test.assertEqual(expected, {"error": f"libephemeris.exceptions.{name}", "warnings": [], **sdk_fields})
    test.assertEqual(actual, {
        "error": sdk.qualified_exception_class(getattr(sdk.backend, name)),
        "warnings": [],
        **public_fields,
    })
    return True


def compare(test, engine, operation, cases):
    requests = [(args, kwargs, *setup) if setup else (args, kwargs, None, None)
                for args, kwargs, *setup in cases]
    owner = sdk.backend.ephe
    test.addCleanup(owner.reopen)
    env = {key: value for key, value in os.environ.items() if not key.startswith("KERYKEION_")}
    env["KERYKEION_BACKEND"] = engine
    with tempfile.TemporaryDirectory() as directory:
        resource = Path(directory)
        if engine == "libephemeris":
            image = Path(os.environ.get("KERYKEION_LEB_FILE", str(sdk.DATA))).resolve(strict=True)
            owner.select_leb(image)
            resource = resource / image.name
            resource.symlink_to(image)
            python = sdk.LIB_PYTHON
        else:
            owner.select_analytical()
            owner.set_ephe_path(str(resource))
            python = sdk.SWISS_PYTHON
        result = subprocess.run(
            [python, "-I", "-B", "-c", DRIVER, sdk.SOURCE, json.dumps(requests), engine,
             sdk.sdk_digest(engine), str(resource), operation],
            cwd="/tmp", env=env, capture_output=True, text=True, timeout=120,
        )
        test.assertEqual(result.returncode, 0, result.stderr)
        for (args, kwargs, mode, site), expected in zip(requests, json.loads(result.stdout), strict=True):
            with test.subTest(operation=operation, args=args, kwargs=kwargs, mode=mode, site=site):
                if mode is not None:
                    # Match the original Swiss fixture's per-request cache reset.
                    if engine == "swisseph":
                        owner.set_ephe_path(str(resource))
                    owner.set_sid_mode(*mode)
                if site is not None:
                    owner.set_topo(*site)
                actual = observe(owner, operation, args, kwargs)
                if (engine == "libephemeris" and operation == "calc" and mode is not None
                        and site is None and lib_calc_errors(test, tuple(args), actual, expected)):
                    continue
                test.assertEqual(actual, expected)
    print(f"{engine} {operation} exact cases={len(requests)}")
