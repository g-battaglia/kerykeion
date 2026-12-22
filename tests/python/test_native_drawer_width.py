"""Current auto-width stage over identical manual Source application models."""

import json
import os
import runpy
import sys
from pathlib import Path
from unittest import TestCase, main
from unittest.mock import patch

from kerykeion.charts import drawer as d
if __name__ != "<run_path>":
    from oracle_inputs import candidate_root, oracle_python, oracle_source, verify_oracle_source


def constructor_hook(auto):
    fixtures = runpy.run_path(
        str(Path(__file__).with_name("test_native_chart_drawer.py"))
    )
    chart = fixtures["full_chart"]()
    events = []

    def width(self):
        events.append(
            [
                "width",
                self.first_obj is chart.subject,
                self.height,
                hasattr(self, "_vertical_offsets"),
                bool(self.color_style_tag),
            ]
        )
        raise RuntimeError("width hook")

    with patch.object(d.ChartDrawer, "_update_width_to_content", width, create=True):
        try:
            d.ChartDrawer(chart, auto_size=auto)
            return ["return", events]
        except Exception as error:  # noqa: BLE001 -- Source application envelope
            return ["error", type(error).__name__, str(error), events]


def snapshot():
    return [constructor_hook(False), constructor_hook(True)]


class NativeDrawerWidth(TestCase):
    def test_source_auto_width_stage(self):
        """Auto-sizing uses the requested theme, height and extended layout."""
        root = Path(__file__).resolve().parents[2]
        sys.path.insert(0, str(root))
        from tools.rust_core.differential import run_children

        source = oracle_source()
        verify_oracle_source(source)
        source_python = oracle_python()
        script = "import sys,runpy,json;sys.path.insert(0,sys.argv[1]);n=runpy.run_path(sys.argv[2]);print(json.dumps(n['snapshot'](),ensure_ascii=True))"
        env = dict(os.environ)
        env.pop("PYTHONPATH", None)
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        outputs = run_children(
            {
                "source": [
                    source_python,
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
        old, new = [json.loads(outputs[key]) for key in ("source", "candidate")]
        self.assertEqual(len(old), 2)
        for index, (expected, actual) in enumerate(zip(old, new, strict=True)):
            with self.subTest(case=index):
                self.assertEqual(expected, actual)


if __name__ == "__main__":
    main()
