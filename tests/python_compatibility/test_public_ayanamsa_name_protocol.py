"""Selected native mode-name metadata preserves source integer and binding rules."""

import importlib.abc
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
from compatibility_paths import SOURCE_PYTHON, real_backend
from kerykeion.ephemeris_backend import backend

DATA = Path(os.environ.get("KERYKEION_LEB_FILE", Path.home() / ".libephemeris/leb/base_core.leb2"))
LIB_MODES = (*range(49), 255, -1, 256, 257, 2**80 + 1, -257, 1.5, "1", None)


def observe_mode(get_name, mode):
    try:
        value = get_name(mode)
    except (TypeError, OverflowError) as error:
        return [type(error).__name__, str(error), vars(error)]
    return [type(value).__name__, value]


SDK_WORKER = r"""
import hashlib
import json
from pathlib import Path
import sys
from libephemeris import _core, get_ayanamsa_name

digest, values = sys.argv[1:]
path = Path(_core.__file__).resolve(strict=True)
assert path.is_relative_to(Path(sys.prefix).resolve())
assert hashlib.sha256(path.read_bytes()).hexdigest() == digest
rows = []
for mode in json.loads(values):
    try:
        value = get_ayanamsa_name(mode)
    except (TypeError, OverflowError) as error:
        rows.append([type(error).__name__, str(error), vars(error)])
    else:
        rows.append([type(value).__name__, value])
print(json.dumps(rows))
"""


class PublicAyanamsaNameProtocolTests(unittest.TestCase):
    def setUp(self):
        if real_backend() == "swisseph":
            backend.ephe.select_analytical()
        else:
            backend.ephe.select_leb(DATA)

    def tearDown(self):
        if real_backend() == "swisseph":
            backend.ephe.select_analytical()
        else:
            backend.ephe.select_leb(DATA)

    @unittest.skipUnless(real_backend() == "swisseph", "requires selected Swiss owner")
    def test_swiss_integer_admission_and_width_errors(self):
        for value, name in ((1.5, "float"), ("1", "str"), (None, "NoneType")):
            with self.assertRaises(TypeError) as caught:
                backend.ephe.get_ayanamsa_name(value)
            self.assertEqual(
                str(caught.exception),
                f"'{name}' object cannot be interpreted as an integer",
            )
            self.assertEqual(vars(caught.exception), {})
        with self.assertRaises(OverflowError) as caught:
            backend.ephe.get_ayanamsa_name(2**31)
        self.assertEqual(
            str(caught.exception), "signed integer is greater than maximum"
        )
        with self.assertRaises(OverflowError) as caught:
            backend.ephe.get_ayanamsa_name(2**63)
        self.assertEqual(
            str(caught.exception), "Python int too large to convert to C long"
        )

    def test_index_protocol_and_original_native_closed_metadata(self):
        class Index:
            def __index__(self):
                return 1

        self.assertEqual(
            backend.ephe.get_ayanamsa_name(Index()), backend.ephe.get_ayanamsa_name(1)
        )
        expected = backend.ephe.get_ayanamsa_name(1)
        backend.ephe.close()
        try:
            self.assertEqual(backend.ephe.get_ayanamsa_name(257), expected)
            self.assertTrue(backend.ephe.is_closed)
        finally:
            backend.ephe.reopen()

    def test_selected_one_slot_binding_and_original_leb_low_byte(self):
        if real_backend() == "swisseph":
            with self.assertRaises(TypeError) as caught:
                backend.ephe.get_ayanamsa_name(bad=1)
            self.assertEqual(str(caught.exception), "function missing required argument 'sidmode' (pos 1)")
            with self.assertRaises(TypeError) as caught:
                backend.ephe.get_ayanamsa_name(0, 1)
            self.assertEqual(str(caught.exception), "function takes at most 1 argument (2 given)")
            with self.assertRaises(TypeError) as caught:
                backend.ephe.get_ayanamsa_name(sidmode=0, bad=1)
            self.assertEqual(str(caught.exception), "function takes at most 1 keyword argument (2 given)")
        backend.ephe.select_leb(str(DATA))
        with self.assertRaises(OverflowError) as caught:
            backend.ephe.get_ayanamsa_name(10**1000 + 1)
        self.assertEqual(str(caught.exception), "Python int too large to convert to C long")
        self.assertEqual(vars(caught.exception), {"__notes__": ["while processing 'sidmode'"]})
        for value in (1.5, "1", None):
            with self.subTest(value=value), self.assertRaises(TypeError) as caught:
                backend.ephe.get_ayanamsa_name(value)
            self.assertEqual(
                str(caught.exception),
                f"'{type(value).__name__}' object cannot be interpreted as an integer",
            )
            self.assertEqual(vars(caught.exception), {"__notes__": ["while processing 'sidmode'"]})
        self.assertEqual(
            backend.ephe.get_ayanamsa_name(257),
            backend.ephe.get_ayanamsa_name(1),
        )
        with self.assertRaises(TypeError) as caught:
            backend.ephe.get_ayanamsa_name(bad=1)
        self.assertEqual(
            str(caught.exception),
            "get_ayanamsa_name() got an unexpected keyword argument 'bad'",
        )

    def test_original_lib_mode_inputs_match_pinned_sdk(self):
        backend.ephe.select_leb(DATA)
        backend.ephe.close()
        try:
            result = subprocess.run(
                [str(SOURCE_PYTHON), "-I", "-B", "-c", SDK_WORKER,
                 os.environ["KERYKEION_TEST_LIB_SDK_NATIVE_SHA256"], json.dumps(LIB_MODES)],
                check=True, capture_output=True, text=True, timeout=30,
            )
            for mode, expected in zip(LIB_MODES, json.loads(result.stdout), strict=True):
                with self.subTest(mode=mode):
                    self.assertEqual(observe_mode(backend.ephe.get_ayanamsa_name, mode), expected)
        finally:
            backend.ephe.reopen()


if __name__ == "__main__":
    unittest.main()
