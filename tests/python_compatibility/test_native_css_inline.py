"""Public typed CSS rendering preserves pinned text and Kerykeion warnings.

The thirteen original manual string inputs and expected Source comparisons stay
unchanged. Private regex/global callbacks and runtime closure/GC subjects are
removed with their emulation; both sides use the actual public logger.
"""

import ast
import builtins
import json
import logging
import os
import re
import subprocess
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

from kerykeion import _native
from kerykeion.utilities import core

from compatibility_paths import SOURCE_REPOSITORY, SOURCE_ROOT
from tools.rust_core.architecture import inspect_native, inspect_python
from tools.rust_core.differential import verify_source

ROOT = Path(__file__).resolve().parents[2]
MODULE = "kerykeion/utilities/core.py"
PIN = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"
ORIGINAL = subprocess.check_output(
    ["git", "-C", SOURCE_REPOSITORY, "show", f"{PIN}:{MODULE}"], text=True
)
NAME = "inline_css_variables_in_svg"


def function(text):
    return next(
        n
        for n in ast.parse(text).body
        if isinstance(n, ast.FunctionDef) and n.name == NAME
    )


def namespace(native, events):
    if native:
        return {NAME: core.inline_css_variables_in_svg}
    ns = {
        "__builtins__": vars(builtins).copy(),
        "re": re,
        "_CSS_VARIABLE_PATTERN": re.compile(r"--([a-zA-Z0-9_-]+)\s*:\s*([^;]+);"),
        "logger": logging.getLogger("kerykeion.utilities"),
    }
    node = function(ORIGINAL)
    exec(compile(ast.Module(body=[node], type_ignores=[]), MODULE, "exec"), ns)
    return ns


CASES = [
    "",
    "var(foo)",
    "<style>--x: red;</style>var(--x) var(--z, blue)",
    "<style>--x:;</style>var(--x, red)",
    "<style>--outer: --inner: red;</style>var(--inner, blue)",
    "var(--x, var(--y, red))",
    "<style>--x: var(--x);</style>var(--x)",
    "<style>--x:rgba(1, 2, 3, 1);</style>var(--x)",
    "<style>--x: red;--x: blue;</style>var(--x)",
    "var(--é, 紫) var(--不存在, 茶)",
    "<style>--x: red;</style>var(--x) var(--x)",
    "<style>--a:var(--b);--b:var(--a);</style>var(--a)",
    "<style>"
    + "".join(f"--x{i}: var(--x{i + 1});" for i in range(10))
    + "</style>var(--x0)",
]


def envelope(native, text):
    events = []

    class Capture(logging.Handler):
        def emit(self, record):
            events.append([record.levelname.lower(), record.msg, *record.args])

    logger = logging.getLogger("kerykeion.utilities")
    handler = Capture()
    logger.addHandler(handler)
    try:
        ns = namespace(native, events)
        try:
            value = ns[NAME](text)
            return ["ok", value, events]
        except BaseException as error:
            return ["error", type(error).__name__, str(error), events]
    finally:
        logger.removeHandler(handler)


class NativeCssInline(unittest.TestCase):
    def test_actual_public_entry_requires_native_policy(self):
        marker = RuntimeError("native CSS sentinel")
        with patch.object(
            _native,
            "utility_inline_css_variables_in_svg",
            side_effect=marker,
            create=True,
        ):
            with self.assertRaises(RuntimeError) as caught:
                core.inline_css_variables_in_svg("var(--x, red)")
            self.assertIs(caught.exception, marker)

    def test_patterns_fallbacks_unicode_repetition_and_warning_match_source(self):
        for text in CASES:
            with self.subTest(text=text):
                self.assertEqual(envelope(False, text), envelope(True, text))

    def test_source_signatures_docs_and_native_guard(self):
        node = function((ROOT / "python" / MODULE).read_text())
        old = function(ORIGINAL)
        self.assertEqual(ast.dump(node.args), ast.dump(old.args))
        self.assertEqual(ast.get_docstring(node), ast.get_docstring(old))
        self.assertEqual(inspect_python(ast.unparse(node), MODULE), [])
        path = "crates/python/src/numeric_utilities/css_utilities.rs"
        self.assertEqual(inspect_native((ROOT / path).read_text(), path), [])
        self.assertTrue(
            inspect_python(
                "def inline_css_variables_in_svg(x):\n return [y for y in x]\n", MODULE
            )
        )


    def test_separate_processes_use_identical_synthetic_state(self):
        verify_source(
            SOURCE_ROOT,
            SOURCE_REPOSITORY,
            include_cli=True,
        )
        for text in CASES[1::4]:
            outputs = [
                subprocess.check_output(
                    [
                        sys.executable,
                        "-B",
                        str(Path(__file__).resolve()),
                        "--case",
                        side,
                        text,
                    ],
                    env=dict(
                        os.environ,
                        PYTHONDONTWRITEBYTECODE="1",
                        PYTHONPATH=os.pathsep.join(
                            value
                            for value in (str(ROOT), os.environ.get("PYTHONPATH"))
                            if value
                        ),
                    ),
                    text=True,
                )
                for side in ("source", "native")
            ]
            self.assertEqual(*outputs)


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--case":
        print(json.dumps(envelope(sys.argv[2] == "native", sys.argv[3])))
    else:
        unittest.main()
