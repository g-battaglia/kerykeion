"""Run Source comparisons against an explicitly admitted installed candidate."""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

from compatibility_paths import (
    LIB_SDK_BY_FACADE, NATIVE_LIB_VERSION, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT,
    real_backend, sdk_backend_source_digest,
)
from installed_charts_support import differential as checkout_differential

ROOT = Path(__file__).resolve().parents[2]

INSTALLED_DRIVER = """
import runpy
import sys

root, file, *arguments = sys.argv[1:]
sys.path.insert(0, root)
from tools.run_python_tests import installed_native
assert installed_native() is not None
sys.argv = [file, *arguments]
runpy.run_path(file, run_name="__main__")
"""


def snapshot_package_root(checkout):
    """Resolve the admitted wheel's package root for a candidate snapshot."""
    from tools.run_python_tests import installed_native

    admitted = installed_native()
    if admitted is not None:
        return Path(admitted[1]["path"]).parent.parent
    return checkout / "python"


def admit_lib_snapshot(backend, root):
    """Check either worker protocol: only the candidate may omit its package root."""
    assert backend.BACKEND_NAME == 'libephemeris'
    origin = Path(backend.__file__).resolve(strict=True)
    if root is not None and root.resolve() == SOURCE_ROOT.resolve():
        from libephemeris import _core

        facade = sdk_backend_source_digest(root)
        assert origin == root.resolve() / 'kerykeion/ephemeris_backend/backend.py'
        assert backend.ephe.__version__ == LIB_SDK_BY_FACADE[facade]
        native = Path(_core.__file__).resolve(strict=True)
        expected = os.environ.get('KERYKEION_TEST_SDK_NATIVE_SHA256')
        if (not native.is_relative_to(Path(sys.prefix).resolve())
                or hashlib.sha256(native.read_bytes()).hexdigest() != expected):
            raise ValueError('Lib reference SDK identity differs')
        return

    # Isolated chart workers pass an explicit library path on both arms.
    # Never infer the candidate's identity from that caller-supplied path.
    sys.path.insert(0, str(ROOT))
    candidate = snapshot_package_root(ROOT).resolve()
    assert root is None or root.resolve() == candidate
    assert origin == candidate / 'kerykeion/ephemeris_backend/backend.py'
    assert backend.ephe.__version__ == NATIVE_LIB_VERSION


def installed_observations(test, file):
    """Return exact Source and installed observations when a wheel was admitted."""
    sys.path.insert(0, str(ROOT))
    from tools.run_python_tests import installed_native
    from tools.rust_core.differential import verify_source

    admitted = installed_native()
    if admitted is None:
        return None

    candidate = Path(admitted[1]["path"]).parent.parent
    environment = dict(os.environ, PYTHONDONTWRITEBYTECODE="1", KERYKEION_BACKEND=real_backend())
    commands = (
        [str(SOURCE_PYTHON), "-I", "-B", str(file), "--snapshot", str(SOURCE_ROOT)],
        [sys.executable, "-I", "-B", "-c", INSTALLED_DRIVER, str(ROOT), str(file),
         "--snapshot", str(candidate)],
    )
    verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)
    observations = []
    for command in commands:
        result = subprocess.run(command, cwd=ROOT, env=environment, capture_output=True,
                                text=True, timeout=180)
        test.assertEqual(result.returncode, 0, "group child failed: " + result.stderr)
        observations.append(json.loads(result.stdout))
    verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)
    return observations


def differential(test, file):
    """Compare the unchanged Source snapshot with the actual selected package."""
    observations = installed_observations(test, file)
    if observations is None:
        checkout_differential(test, file)
        return
    expected, actual = observations
    test.assertEqual(list(expected), list(actual))
    for key in expected:
        with test.subTest(case=key):
            test.assertTrue(expected[key] == actual[key], "public group output differs")
