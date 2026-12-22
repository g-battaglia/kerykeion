"""Selected cotrans_sp invocation; reference values remain subprocess RAM."""

import importlib.abc
import inspect
import json
import os
from pathlib import Path
import subprocess
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(fullname)


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402
from compatibility_paths import LEB_FILE as DATA, real_backend, select_real_backend, sdk_backend_source_digest
from failures import qualified_exception_class

SOURCE = os.environ.get("KERYKEION_ORACLE_SOURCE", "")
PYTHON = os.environ.get("KERYKEION_SWISS_ORACLE_PYTHON", "")
LEB_PYTHON = os.environ.get("KERYKEION_ORACLE_PYTHON", "")
INVOCATIONS = [
    ([[45, 10, 2, 1, 0.1, 0.2], 23.44], {}),
    ([], {"coord": [45, 10, 2, 1, 0.1, 0.2], "eps_or_speed": 23.44}),
    ([], {"coord": [45, 10, 2, 1, 0.1, 0.2], "eps": 23.44}),
    ([], {}),
    ([[45, 10, 2, 1, 0.1, 0.2]], {}),
    ([[45, 10, 2], [1, 0.1, 0.2], 23.44], {}),
    ([[45, 10, 2, 1, 0.1, 0.2], 23.44, None], {}),
    ([[45, 10, 2, 1, 0.1, 0.2], 23.44, 0, 0], {}),
    ([], {"bad": 0}),
    ([[45, 10, 2, 1, 0.1, 0.2], 23.44], {"coord": []}),
    ([[45, 10, 2, 1, 0.1, 0.2]], {"eps_or_speed": 23.44}),
    ([[45, 10, 2, 1, 0.1, 0.2]], {"eps": 23.44}),
    ([[45, 10, 2, 1, 0.1, 0.2]], {"bad": 23.44}),
    ([None, 23.44], {}),
    ([45, 23.44], {}),
    ([[], 23.44], {}),
    ([[45, 10, 2], 23.44], {}),
    ([[45, 10, 2, 1, 0.1, 0.2, 7], 23.44], {}),
    ([[None, 10, 2, 1, 0.1, 0.2], 23.44], {}),
    ([["45", 10, 2, 1, 0.1, 0.2], 23.44], {}),
    ([[45, 10, None, 1, 0.1, 0.2], 23.44], {}),
    ([[45, 10, "2", 1, 0.1, 0.2], 23.44], {}),
    ([[45, 10, 2, None, 0.1, 0.2], 23.44], {}),
    ([[45, 10, 2, 1, 0.1, None], 23.44], {}),
    ([[45, 10, 2, 1, 0.1, 0.2], None], {}),
    ([[45, 10, 2, 1, 0.1, 0.2], "23.44"], {}),
    ([[45, 10, 0, 1, 0.1, 0.2], 23.44], {}),
    ([[45, 10, -2, 1, 0.1, 0.2], 23.44], {}),
]


DRIVER = inspect.getsource(qualified_exception_class) + "\n" + """
import hashlib,json,sys
from pathlib import Path
source=Path(sys.argv[1]);assert hashlib.sha256((source/'kerykeion/ephemeris_backend/backend.py').read_bytes()).hexdigest()==sys.argv[2]
sys.path.insert(0,str(source))
from kerykeion.ephemeris_backend.backend import ephe,BACKEND_NAME
assert BACKEND_NAME==sys.argv[4]
if BACKEND_NAME=='libephemeris':
 import libephemeris
 assert libephemeris.__version__=='3.2.1'
else:
 import swisseph
 assert swisseph.version=='2.10.03'
results=[]
for args,kwargs in json.loads(sys.argv[3]):
 try:
  result=ephe.cotrans_sp(*args, **kwargs);shape=[type(result).__name__,len(result),[type(v).__name__ for v in result]];result=result[0]+result[1] if len(result)==2 else result;results.append({'shape':shape,'value':[None if not isinstance(item,(int,float,str,type(None))) else item for item in result],'type':type(result).__name__,'component_types':[type(item).__name__ for item in result]})
 except Exception as error:results.append({'error':qualified_exception_class(type(error))})
print(json.dumps(results))
"""


@unittest.skipUnless(
    SOURCE and Path(SOURCE).is_dir(),
    "requires the immutable application source",
)
class OracleCotransSpInvocationTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe)

    def tearDown(self):
        backend.ephe.reopen()

    def compare_cases(self, label, cases, engine):
        """Compare ephemeral coordinate/rate values, shape, types and errors; keep only input/count/scalar evidence."""
        env = {k: v for k, v in os.environ.items() if not k.startswith("KERYKEION_")}
        env.update(KERYKEION_BACKEND=engine, PYTHONDONTWRITEBYTECODE="1")
        python = LEB_PYTHON if engine == "libephemeris" else PYTHON
        source = subprocess.run(
            [
                python,
                "-B",
                "-c",
                DRIVER,
                SOURCE,
                sdk_backend_source_digest(SOURCE),
                json.dumps(cases),
                engine,
            ],
            capture_output=True,
            text=True,
            env=env,
            cwd="/tmp",
            timeout=90,
        )
        self.assertEqual(source.returncode, 0, source.stderr)
        expected = json.loads(source.stdout)
        self.assertEqual(len(expected), len(cases))
        misses = []
        values = errors = nulls = 0
        maximum = 0.0
        for index, ((args, kwargs), reference) in enumerate(zip(cases, expected)):
            try:
                result = backend.ephe.cotrans_sp(*args, **kwargs)
                shape = [
                    type(result).__name__,
                    len(result),
                    [type(v).__name__ for v in result],
                ]
                result = result[0] + result[1] if len(result) == 2 else result
                actual = {
                    "shape": shape,
                    "value": [
                        None
                        if not isinstance(item, (int, float, str, type(None)))
                        else item
                        for item in result
                    ],
                    "type": type(result).__name__,
                    "component_types": [type(item).__name__ for item in result],
                }
            except Exception as error:
                actual = {"error": qualified_exception_class(type(error))}
            if "error" in reference:
                errors += 1
            else:
                values += 1
                nulls += reference["value"] is None
            matches = actual == reference
            if "value" in actual and "value" in reference:
                matches = (
                    actual["shape"] == reference["shape"]
                    and actual["type"] == reference["type"]
                    and actual["component_types"] == reference["component_types"]
                )
                if matches and reference["type"] == "tuple":
                    matches = True
                    for component, (value, wanted) in enumerate(
                        zip(actual["value"], reference["value"])
                    ):
                        if isinstance(wanted, (int, float)) and isinstance(
                            value, (int, float)
                        ):
                            delta = abs(value - wanted)
                            maximum = max(maximum, delta)
                            matches = matches and delta <= 1e-9
                        else:
                            matches = matches and value == wanted
            if not matches:
                misses.append(index)
                print(
                    "failing input:",
                    label,
                    index,
                    args,
                    kwargs,
                    actual.get("error"),
                    reference.get("error"),
                )
        print(
            f"cotrans_sp {engine} {label}: cases={len(cases)} values={values} nulls={nulls} errors={errors} mismatches={len(misses)} max_component={maximum:.6e}"
        )
        self.assertEqual(
            misses, [], "complete selected cotrans_sp invocation gate failed"
        )

    @unittest.skipUnless(real_backend() == "swisseph" and PYTHON, "requires selected Swiss source")
    def test_selected_swiss_invocation(self):
        self.compare_cases("invocation", INVOCATIONS, "swisseph")

    @unittest.skipUnless(
        real_backend() == "libephemeris" and LEB_PYTHON and DATA.is_file(), "requires immutable LEB invocation oracle"
    )
    def test_original_leb_invocation(self):
        self.compare_cases("invocation", INVOCATIONS, "libephemeris")


if __name__ == "__main__":
    unittest.main()
