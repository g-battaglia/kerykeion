"""Current constructor theme/height stages over manual application models.

Full width and template/layout observation remain separate requirements. Source
and candidate children use identical synthetic models without astronomy.
"""

import ast
import inspect
import json
import os
import re
import runpy
import sys
import tempfile
import textwrap
from pathlib import Path
from types import SimpleNamespace
from unittest import TestCase, main
from unittest.mock import patch

from kerykeion.charts import drawer as d
if __name__ != "<run_path>":
    from oracle_inputs import candidate_root, oracle_python, oracle_source, verify_oracle_source


def constructor_hook(stage):
    fixtures = runpy.run_path(
        str(Path(__file__).with_name("test_native_chart_drawer.py"))
    )
    chart = fixtures["full_chart"]()
    events = []

    def theme(self, value):
        events.append(["theme", value, self.first_obj is chart.subject])
        if stage == "theme":
            raise RuntimeError("theme hook")

    def height(self):
        events.append("height")
        if stage == "height":
            raise RuntimeError("height hook")

    def extended(self):
        events.append("extended")
        raise RuntimeError("extended hook")

    with (
        patch.object(d.ChartDrawer, "set_up_theme", theme, create=True),
        patch.object(
            d.ChartDrawer, "_apply_dynamic_height_adjustment", height, create=True
        ),
        patch.object(
            d.ChartDrawer,
            "_adjust_height_for_extended_aspect_columns",
            extended,
            create=True,
        ),
    ):
        try:
            d.ChartDrawer(chart, auto_size=False)
            return ["return", events]
        except Exception as error:  # noqa: BLE001 -- Source application envelope
            return ["error", type(error).__name__, str(error), events]


def envelope(call, events):
    try:
        return ["return", call(), events.copy()]
    except Exception as error:  # noqa: BLE001 -- Source current-protocol envelope
        return [
            "error",
            type(error).__name__,
            str(error),
            None if error.__cause__ is None else type(error.__cause__).__name__,
            None if error.__context__ is None else type(error.__context__).__name__,
            error.__suppress_context__,
            events.copy(),
        ]


def theme_case(none=False):
    events = []
    receiver = d.ChartDrawer.__new__(d.ChartDrawer)
    sheet = object()

    class Path:
        def __truediv__(self, value):
            events.append(["path", value])
            return self

    class Theme:
        def __format__(self, specification):
            events.append(["format", specification])
            return "chosen"

    path = Path()

    def string(value):
        events.append(["str", value is path])
        return "filename"

    def read(value):
        events.append(["read", value])
        return sheet

    with (
        patch.object(d, "_MODULE_DIR", path),
        patch.object(d, "str", string, create=True),
        patch.object(d, "_load_cached_file", read),
    ):
        receiver.set_up_theme(None if none else Theme())
    return [
        receiver.color_style_tag == "" if none else receiver.color_style_tag is sheet,
        events,
    ]


def cached_file_case(mode):
    events = []
    token = {"sheet": "raw"}

    class File:
        def __enter__(self):
            events.append("enter")
            return self

        def read(self):
            events.append("read")
            if mode in ("read", "suppress", "exit"):
                raise ValueError("read error")
            return token

        def __exit__(self, kind, error, traceback):
            events.append(
                [
                    "exit",
                    None if kind is None else kind.__name__,
                    None if sys.exception() is None else type(sys.exception()).__name__,
                ]
            )
            if mode == "exit":
                raise RuntimeError("exit error")
            return mode == "suppress"

    def open_file(*args, **kwargs):
        events.append(["open", list(args), list(kwargs.items())])
        return File()

    d._load_cached_file.cache_clear()
    with patch.object(d, "open", open_file, create=True):

        def call():
            first = d._load_cached_file("manual")
            if mode == "cache":
                second = d._load_cached_file("manual")
                return [
                    first is token,
                    second is first,
                    list(d._load_cached_file.cache_info()),
                ]
            return first is token if first is not None else None

        result = envelope(call, events)
    d._load_cached_file.cache_clear()
    return result


def dynamic_case(count=21, dual=False, panel=False, height=550):
    events = []
    receiver = d.ChartDrawer.__new__(d.ChartDrawer)
    receiver.height = height
    receiver.main_radius = 240
    receiver._count_active_planets = lambda: events.append("count") or count
    receiver._renderer = SimpleNamespace(
        is_dual_wheel=lambda: events.append("dual") or dual
    )
    receiver._is_right_panel_mode = lambda: events.append("panel") or panel
    receiver._apply_dynamic_height_adjustment()
    return [
        receiver.height,
        type(receiver.height).__name__,
        receiver._vertical_offsets,
        events,
    ]


def extended_case(count, mode="list", dual=True, panel=False, height=550):
    events = []
    receiver = d.ChartDrawer.__new__(d.ChartDrawer)
    receiver.double_chart_aspect_grid_type = mode
    receiver._renderer = SimpleNamespace(
        is_dual_wheel=lambda: events.append("dual") or dual
    )
    receiver._is_right_panel_mode = lambda: events.append("panel") or panel
    receiver.aspects_list = [None] * count
    receiver.height = height
    offsets = d.VerticalOffsetsConfig().to_dict()
    receiver._vertical_offsets = offsets
    receiver._adjust_height_for_extended_aspect_columns()
    return [
        receiver.height,
        type(receiver.height).__name__,
        receiver._vertical_offsets is offsets,
        offsets,
        events,
    ]


def right_panel_case(mode, dual, count):
    events = []
    receiver = d.ChartDrawer.__new__(d.ChartDrawer)
    receiver.double_chart_aspect_grid_type = mode
    receiver._renderer = SimpleNamespace(
        is_dual_wheel=lambda: events.append("dual") or dual
    )
    receiver._count_active_planets = lambda: events.append("active") or count
    receiver._count_aspect_grid_planets = lambda: events.append("union") or count
    return [receiver._is_right_panel_mode(), events]


def raw_panel_result():
    token = object()

    class Count:
        def __gt__(self, other):
            return token

    receiver = d.ChartDrawer.__new__(d.ChartDrawer)
    receiver.double_chart_aspect_grid_type = "list"
    receiver._renderer = SimpleNamespace(is_dual_wheel=lambda: True)
    receiver._count_active_planets = lambda: Count()
    return receiver._is_right_panel_mode() is token


def dynamic_replaced_dual():
    events = []
    token = {}
    receiver = d.ChartDrawer.__new__(d.ChartDrawer)
    receiver._count_active_planets = lambda: events.append("count") or 25
    receiver._renderer = SimpleNamespace(
        is_dual_wheel=lambda: events.append("dual") or True
    )

    class Offsets:
        def __init__(self):
            events.append("config")

        def to_dict(self):
            events.append("offsets")
            return token

    def helper(**kwargs):
        events.append(
            [
                [key, value is token if key == "offsets" else value]
                for key, value in kwargs.items()
            ]
        )

    receiver._apply_synastry_height_adjustment = helper
    with patch.object(d, "VerticalOffsetsConfig", Offsets):
        receiver._apply_dynamic_height_adjustment()
    return events


def current_max_capture():
    events = []

    def maximum(*args):
        events.append(["max", list(args)])
        return max(args)

    def replaced(*args):
        events.append("replaced")
        raise AssertionError("late max")

    class Receiver(d.ChartDrawer):
        @property
        def height(self):
            events.append("height")
            d.max = replaced
            return 550

        @height.setter
        def height(self, value):
            events.append(["write", value])

    receiver = Receiver.__new__(Receiver)
    receiver._count_active_planets = lambda: 0
    receiver._renderer = SimpleNamespace(is_dual_wheel=lambda: False)
    with patch.object(d, "max", maximum, create=True):
        receiver._apply_dynamic_height_adjustment()
    return events


def actual_file_case(invalid=False):
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "manual"
        path.write_bytes(b"a\r\nb\rc" if not invalid else b"a\xffb")
        d._load_cached_file.cache_clear()
        try:
            value = d._load_cached_file(str(path))
            return ["return", value]
        except UnicodeDecodeError as error:
            return [
                "error",
                type(error).__name__,
                str(error),
                error.encoding,
                error.start,
                error.end,
                error.reason,
            ]
        finally:
            d._load_cached_file.cache_clear()


def default_constructor():
    fixtures = runpy.run_path(
        str(Path(__file__).with_name("test_native_chart_drawer.py"))
    )
    value = fixtures["full_chart"]()
    receiver = d.ChartDrawer(value, auto_size=False)
    return [
        receiver.first_obj is value.subject,
        receiver.aspects_list is value.aspects,
        receiver.height,
        receiver.width,
        receiver._vertical_offsets,
        receiver.color_style_tag,
    ]


def snapshot():
    cases = [constructor_hook(stage) for stage in ("theme", "height", "extended")]
    cases += [theme_case(False), theme_case(True)]
    cases += [cached_file_case(mode) for mode in ("cache", "read", "suppress", "exit")]
    cases += [
        dynamic_case(count, dual, panel, height)
        for count, dual, panel, height in (
            (0, False, False, 550),
            (20, False, False, 700.0),
            (21, False, False, 550),
            (52, False, False, 550),
            (81, False, False, 550),
            (21, False, True, 550),
            (0, True, False, 550),
            (14, True, False, 550),
            (15, True, False, 550),
            (25, True, False, 550),
            (25, True, True, 550),
            (52, True, True, 550),
        )
    ]
    cases += [default_constructor()]
    cases += [
        extended_case(*values)
        for values in (
            (0,),
            (154,),
            (155,),
            (1000,),
            (155, "table"),
            (155, "list", False),
            (155, "list", True, True),
            (155, "list", True, False, 1000),
        )
    ]
    cases += [
        right_panel_case(*values)
        for values in (
            ("list", False, 100),
            ("list", True, 24),
            ("list", True, 25),
            ("table", True, 25),
        )
    ]
    cases += [
        raw_panel_result(),
        dynamic_replaced_dual(),
        current_max_capture(),
        actual_file_case(False),
        actual_file_case(True),
    ]
    return cases


class NativeDrawerHeight(TestCase):
    def test_default_constructor_keeps_canonical_references(self):
        fixtures = runpy.run_path(
            str(Path(__file__).with_name("test_native_chart_drawer.py"))
        )
        chart = fixtures["full_chart"]()
        with patch.object(
            type(chart), "model_dump", side_effect=AssertionError("snapshot")
        ):
            receiver = d.ChartDrawer(chart, auto_size=False)
        self.assertIs(receiver.first_obj, chart.subject)
        self.assertIs(receiver.aspects_list, chart.aspects)
        self.assertEqual(receiver.height, 550)
        self.assertEqual(
            receiver._vertical_offsets, d.VerticalOffsetsConfig().to_dict()
        )
        self.assertTrue(receiver.color_style_tag)

    def test_direct_height_delegates_and_signatures(self):
        root = Path(__file__).resolve().parents[2]
        core = (root / "src/rendering/charts/geometry_state.rs").read_text()
        declaration = core.split("pub trait Objects: Lifecycle {", 1)[1].split(
            "\n}\n", 1
        )[0]
        self.assertEqual(
            re.findall(r"\bfn\s+(\w+)\s*(?:<|\()", declaration),
            [
                "add",
                "multiply",
                "floor_divide",
                "less_equal",
                "triple",
                "generator",
                "next",
                "iterator",
                "ordinary_error",
                "base_init",
            ],
        )
        self.assertIn("pub fn invoke<O: Objects>", core)
        self.assertIn("pub fn invoke_with_height<O: HeightObjects>", core)
        frozen = ast.parse(
            (
                oracle_source() / "kerykeion/charts/drawer.py"
            ).read_text()
        )
        original_class = next(
            node
            for node in frozen.body
            if isinstance(node, ast.ClassDef) and node.name == "ChartDrawer"
        )
        originals = {
            node.name: node
            for node in original_class.body
            if isinstance(node, ast.FunctionDef)
        }
        names = (
            "set_up_theme",
            "_apply_dynamic_height_adjustment",
            "_adjust_height_for_extended_aspect_columns",
            "_apply_synastry_height_adjustment",
            "_is_right_panel_mode",
            "_count_aspect_grid_planets",
            "_get_aspect_grid_planets_setting",
        )
        for name in names:
            current = ast.parse(
                textwrap.dedent(inspect.getsource(getattr(d.ChartDrawer, name)))
            ).body[0]
            self.assertEqual(ast.dump(current.args), ast.dump(originals[name].args))
            self.assertEqual(
                ast.dump(current.returns), ast.dump(originals[name].returns)
            )
            self.assertFalse(
                any(
                    isinstance(
                        node,
                        (ast.If, ast.For, ast.While, ast.ListComp, ast.GeneratorExp),
                    )
                    for node in ast.walk(current)
                )
            )
            self.assertIsInstance(current.body[-1], ast.Return)
            self.assertEqual(current.body[-1].value.func.attr, "drawer_operation")
        original_file = next(
            node
            for node in frozen.body
            if isinstance(node, ast.FunctionDef) and node.name == "_load_cached_file"
        )
        current_file = ast.parse(
            textwrap.dedent(inspect.getsource(d._load_cached_file))
        ).body[0]
        self.assertEqual(ast.dump(current_file.args), ast.dump(original_file.args))
        self.assertEqual(
            ast.dump(current_file.returns), ast.dump(original_file.returns)
        )
        self.assertEqual(
            [ast.dump(node) for node in current_file.decorator_list],
            [ast.dump(node) for node in original_file.decorator_list],
        )
        self.assertEqual(current_file.body[-1].value.func.attr, "drawer_operation")

    def test_source_constructor_stages(self):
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
        self.assertEqual(len(old), 39)
        for index, (expected, actual) in enumerate(zip(old, new, strict=True)):
            with self.subTest(case=index):
                self.assertEqual(expected, actual)


if __name__ == "__main__":
    main()
