"""Shared INFO fitting prerequisites; default sections remain separately required."""

import ast
import inspect
import json
import os
import sys
from pathlib import Path
from unittest import TestCase, main
from unittest.mock import patch

from kerykeion.charts import drawer as d
if __name__ != "<run_path>":
    from oracle_inputs import candidate_root, oracle_python, oracle_source, verify_oracle_source


def outcome(call, events):
    try:
        value = call()
        return ["return", value, events]
    except Exception as error:  # noqa: BLE001 -- original application envelope
        return [
            "error",
            type(error).__name__,
            str(error),
            error.args,
            None if error.__cause__ is None else type(error.__cause__).__name__,
            None if error.__context__ is None else type(error.__context__).__name__,
            error.__suppress_context__,
            events,
        ]


def width_case(index, drop):
    return outcome(lambda: d.info_row_clear_width(index, drop), [])


def text_case(text, budget, size):
    return outcome(lambda: d.truncate_to_width(text, budget, font_size=size), [])


def current_measure(mode):
    events = []

    def later(value, size):
        events.append(["later", value, size])
        return len(value) * size

    def measure(value, size):
        events.append(["measure", value, size])
        if mode == "rebind":
            d.estimate_text_width = later
        if mode == "error":
            raise ValueError("current measure")
        return len(value) * size

    with patch.object(d, "estimate_text_width", measure):
        return outcome(lambda: d.truncate_to_width("ABCDE", 25, "!", 10), events)


def current_numbers(mode):
    events = []
    original = max

    def maximum(*values):
        events.append(["max", list(values)])
        if mode == "max error":
            raise ValueError("current maximum")
        return original(values)

    def sqrt(value):
        events.append(["sqrt", value])
        if mode == "sqrt error":
            raise ValueError("current square root")
        return 10.0

    with (
        patch.object(d, "max", maximum, create=True),
        patch.object(d.math, "sqrt", sqrt),
    ):
        return outcome(lambda: d.info_row_clear_width(-1, 7.5), events)


def snapshot():
    cases = [width_case(i, drop) for i in (-1, 0, 5, 300) for drop in (0.0, 7.0, 30.0)]
    cases.extend(
        width_case(0, drop)
        for drop in (1e308, float("nan"), float("inf"), -float("inf"))
    )
    cases.extend(
        text_case(text, budget, size)
        for text in ("", "ABCDE", "λ中文")
        for budget in (0.0, 20.0, 100.0)
        for size in (10.0, 16.0)
    )
    cases.extend(current_measure(mode) for mode in ("normal", "rebind", "error"))
    cases.extend(
        current_numbers(mode) for mode in ("normal", "max error", "sqrt error")
    )
    return cases


class NativeInfoFitting(TestCase):
    def test_source_current_fitting_and_raw_row_domain(self):
        root = Path(__file__).resolve().parents[2]
        sys.path.insert(0, str(root))
        from tools.rust_core.differential import run_children

        source = oracle_source()
        verify_oracle_source(source)
        script = "import sys,runpy,json;sys.path.insert(0,sys.argv[1]);n=runpy.run_path(sys.argv[2]);print(json.dumps(n['snapshot'](),ensure_ascii=True))"
        env = dict(os.environ)
        env.pop("PYTHONPATH", None)
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        result = run_children(
            {
                "source": [
                    oracle_python(),
                    "-B",
                    "-c",
                    script,
                    str(source),
                    str(Path(__file__).resolve()),
                ],
                "candidate": [
                    sys.executable,
                    "-B",
                    "-c",
                    script,
                    str(candidate_root()),
                    str(Path(__file__).resolve()),
                ],
            },
            env,
            parallel=True,
        )
        old, new = [json.loads(result[key]) for key in ("source", "candidate")]
        self.assertEqual(len(old), 40)
        for index, pair in enumerate(zip(old, new, strict=True)):
            with self.subTest(case=index):
                self.assertEqual(*pair)
        self.assertEqual(
            old[12][:4],
            [
                "error",
                "OverflowError",
                "(34, 'Result too large')",
                [34, "Result too large"],
            ],
        )

    def test_original_signatures_docs_native_sentinel_and_source_body_rejection(self):
        root = Path(__file__).resolve().parents[2]
        sys.path.insert(0, str(root))
        from tools.rust_core.architecture import inspect_python

        source = oracle_source() / "kerykeion/charts/drawer.py"
        tree = ast.parse(source.read_text())
        marker = RuntimeError("native info fitting sentinel")
        for name, args in (
            ("info_row_clear_width", (0,)),
            ("truncate_to_width", ("TEXT", 10)),
        ):
            old = next(
                n
                for n in tree.body
                if isinstance(n, ast.FunctionDef) and n.name == name
            )
            function = getattr(d, name)
            new = ast.parse(inspect.getsource(function)).body[0]
            self.assertEqual(ast.dump(old.args), ast.dump(new.args))
            self.assertEqual(ast.get_docstring(old), ast.get_docstring(new))
            self.assertTrue(inspect_python(ast.unparse(old), str(source)))
            self.assertEqual(inspect_python(ast.unparse(new), str(source)), [])
            with (
                patch.object(d._native, "drawer_operation", side_effect=marker),
                self.assertRaises(RuntimeError) as caught,
            ):
                function(*args)
            self.assertIs(caught.exception, marker)


if __name__ == "__main__":
    main()
