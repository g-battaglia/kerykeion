"""Borrowed metadata annotation policies, without astronomical provider input."""

import ast
import gc
import inspect
import json
import os
import sys
import textwrap
import weakref
from contextlib import ExitStack
from pathlib import Path
from types import SimpleNamespace
from unittest import TestCase, main
from unittest.mock import patch

from kerykeion.charts import drawer as d
if __name__ != "<run_path>":
    from oracle_inputs import candidate_root, oracle_python, oracle_source, verify_oracle_source

SVG = (
    '<g kr:node="ChartPoint" kr:slug="Sun" kr:absoluteposition="15.0">'
    '<g kr:node="ChartPoint" kr:slug="Sun" kr:horoscope="1" kr:absoluteposition="15.0">'
)


class Houses(dict):
    """Identical supplied primitive house view in both isolated applications."""

    def __init__(self, count=12):
        super().__init__(
            (f"house_{i}", SimpleNamespace(abs_pos=i * 30.0)) for i in range(count)
        )
        self.houses_names_list = [f"HOUSE_{i}" for i in range(count)]


def receiver(dual=True, count=12):
    obj = object.__new__(d.ChartDrawer)
    obj.first_obj = Houses(count)
    obj.second_obj = Houses(count)
    obj._renderer = SimpleNamespace(is_dual_wheel=lambda: dual)
    obj.available_kerykeion_celestial_points = [SimpleNamespace(abs_pos=15.0)]
    obj.second_subject_celestial_points = [SimpleNamespace(abs_pos=15.0)]
    angles = [
        SimpleNamespace(point="Sun", angle="A&<", distance=1.234567),
        SimpleNamespace(point="Sun", angle="Second", distance=2.345678),
    ]
    stars = [
        SimpleNamespace(points=["Sun", "Moon"], house="First_House"),
        SimpleNamespace(points=["Sun"], house="Second_House"),
    ]
    obj.chart_data = SimpleNamespace(
        angularities=angles,
        stelliums=stars,
        first_subject_angularities=angles,
        first_subject_stelliums=stars,
        second_subject_angularities=[],
        second_subject_stelliums=stars,
    )
    return obj


def observed(mode="projected", variant="normal"):
    """Run only the selected application helper with fresh independent objects."""
    events = []
    obj = receiver(dual=variant != "single", count=11 if variant == "short" else 12)
    value = SVG
    patches = []

    def get_houses(subject):
        events.append(["houses", "first" if subject is obj.first_obj else "second"])
        return [subject[name.lower()] for name in subject.houses_names_list]

    if variant == "houses_callback":
        patches.append(patch.object(d, "get_houses_list", get_houses))
    if variant in ("value_skip", "other_error", "live_catch"):

        def house(position, cusps):
            events.append(["house", position, len(cusps)])
            if variant == "value_skip":
                raise ValueError("skip current house")
            raise KeyError("current house")

        patches.append(patch.object(d, "get_planet_house", house))
        if variant == "live_catch":
            patches.append(patch.object(d, "ValueError", KeyError, create=True))
    if variant in ("early_none", "early_opaque"):
        value = None if variant == "early_none" else object()
        if mode == "projected":
            obj.second_obj = None
        else:
            obj.chart_data = SimpleNamespace()
    if variant == "dual_false":
        obj._renderer = SimpleNamespace(is_dual_wheel=lambda: False)
        value = object()
    if variant == "nonempty_none":
        value = None
    if variant == "duplicates":
        value = '<g kr:node="ChartPoint" kr:slug="Moon" kr:slug="Sun" kr:absoluteposition="10.0" kr:absoluteposition="15.0">'
    if variant == "unicode":
        value = '<g ékr:node="ChartPoint" kr:slug="Sun" kr:absoluteposition="15.0"><g kr:node="ChartPoint" ékr:slug="Sun">'
    if variant == "quotes":
        value = "<g kr:node='ChartPoint' kr:slug='Sun' kr:absoluteposition='15.0'>"
    if variant == "surrogates":
        value = SVG + "\ud800"
    if variant == "repeat_position":

        class Point:
            @property
            def abs_pos(self):
                events.append("position")
                return 15.0

        obj.available_kerykeion_celestial_points = [Point()]
        obj.second_subject_celestial_points = []
    if variant == "cleanup":

        class Point:
            abs_pos = 15.0

            def __init__(self, name):
                self.name = name

            def __del__(self):
                events.append(["drop", self.name])

        class Fresh(d.ChartDrawer):
            def __getattribute__(self, name):
                if name == "available_kerykeion_celestial_points":
                    return [Point("first")]
                if name == "second_subject_celestial_points":
                    return [Point("second")]
                return object.__getattribute__(self, name)

        fresh = object.__new__(Fresh)
        fresh.__dict__.update(obj.__dict__)
        obj = fresh

        class Pattern:
            def sub(self, function, raw):
                events.append("sub")
                return raw

        obj._CHART_POINT_TAG_RE = Pattern()
    if variant == "current_list_order":

        class Chart:
            def __getattribute__(self, name):
                events.append(name)
                if name == "angularities":
                    return [SimpleNamespace(point="Sun", angle="A", distance=1.0)]
                if name == "stelliums":
                    return []
                raise AttributeError(name)

        obj._renderer = SimpleNamespace(is_dual_wheel=lambda: False)
        obj.chart_data = Chart()
    if variant == "falsy_cleanup":

        class Empty:
            def __bool__(self):
                events.append("truth")
                return False

            def __del__(self):
                events.append("drop")

        class Chart:
            def __getattribute__(self, name):
                if name == "angularities":
                    return Empty()
                if name == "stelliums":
                    return []
                raise AttributeError(name)

        def current_list(value):
            events.append("list")
            return list(value)

        obj._renderer = SimpleNamespace(is_dual_wheel=lambda: False)
        obj.chart_data = Chart()
        patches.append(patch.object(d, "list", current_list, create=True))
    if variant in ("str", "escape", "round", "list", "getattr", "callback_str"):
        import builtins

        alias = "str" if variant == "callback_str" else variant
        original = getattr(d, alias, getattr(builtins, alias, None))
        if variant == "escape":
            original = d.escape_svg_text

        def extension(*args):
            events.append(variant)
            return original(*args)

        patches.append(
            patch.object(
                d,
                "escape_svg_text" if variant == "escape" else alias,
                extension,
                create=True,
            )
        )
    if variant in ("callback", "callback_str", "match_error", "identity_error"):

        class Pattern:
            def sub(self, function, raw):
                events.append(
                    [
                        "callback",
                        inspect.isfunction(function),
                        function.__name__,
                        function.__qualname__,
                        function.__globals__ is d.__dict__,
                        [
                            function.__annotations__["match"],
                            function.__annotations__["return"]
                            is getattr(d, "str", str),
                        ],
                    ]
                )
                if variant == "match_error":
                    return function(
                        SimpleNamespace(
                            group=lambda index: (_ for _ in ()).throw(
                                ValueError("match group")
                            )
                        )
                    )
                return function(
                    SimpleNamespace(group=lambda index: SVG.split("><g")[0] + ">")
                )

        obj._CHART_POINT_TAG_RE = Pattern()
        if variant == "identity_error":
            regex = SimpleNamespace(findall=lambda tag: [("slug", "Sun")])
            setattr(
                obj,
                "_CHART_POINT_ID_ATTR_RE"
                if mode == "projected"
                else "_CHART_POINT_ANALYSIS_ATTR_RE",
                regex,
            )
    with ExitStack() as stack:
        for item in patches:
            stack.enter_context(item)
        try:
            result = getattr(
                obj,
                f"_inject_{'projected_house' if mode == 'projected' else 'analysis'}_metadata",
            )(value)
            return [
                "ok",
                result if isinstance(result, str) else ["identity", result is value],
                events,
            ]
        except Exception as error:  # noqa: BLE001 - W0 records the original error envelope.
            context = error.__context__
            return [
                "error",
                type(error).__name__,
                str(error),
                None if context is None else [type(context).__name__, str(context)],
                events,
            ]


def snapshot():
    cases = []
    for mode in ("projected", "analysis"):
        for variant in (
            "normal",
            "single",
            "early_none",
            "early_opaque",
            "dual_false",
            "nonempty_none",
            "duplicates",
            "unicode",
            "quotes",
            "surrogates",
            "callback",
            "callback_str",
            "match_error",
            "identity_error",
        ):
            cases.append(observed(mode, variant))
    for variant in (
        "short",
        "houses_callback",
        "value_skip",
        "other_error",
        "live_catch",
        "repeat_position",
        "cleanup",
    ):
        cases.append(observed("projected", variant))
    for variant in (
        "current_list_order",
        "falsy_cleanup",
        "str",
        "escape",
        "round",
        "list",
        "getattr",
    ):
        cases.append(observed("analysis", variant))
    return cases


class NativeDrawerMetadata(TestCase):
    def test_projected_early_return_preserves_raw_identity(self):
        receiver = SimpleNamespace(second_obj=None)
        for value in (None, object()):
            self.assertIs(
                d.ChartDrawer._inject_projected_house_metadata(receiver, value), value
            )

    def test_empty_analysis_preserves_raw_identity(self):
        receiver = SimpleNamespace(
            chart_data=SimpleNamespace(),
            _renderer=SimpleNamespace(is_dual_wheel=lambda: False),
        )
        for value in (None, object()):
            self.assertIs(
                d.ChartDrawer._inject_analysis_metadata(receiver, value), value
            )

    def test_actual_default_metadata_never_prepares_a_document(self):
        obj = receiver()
        with patch.object(
            d._native,
            "drawer_template_payload",
            side_effect=AssertionError("document projection"),
        ):
            self.assertIn(
                'kr:projectedhouse="First_House"',
                obj._inject_projected_house_metadata(SVG),
            )
            self.assertIn(
                'kr:angularity="A&amp;&lt;:1.2346 Second:2.3457"',
                obj._inject_analysis_metadata(SVG),
            )

    def test_nominal_annotation_callback_cycle_is_collectable(self):
        obj = receiver()

        class Pattern:
            def sub(self, function, value):
                self.callback = function
                return value

        pattern = Pattern()
        obj._CHART_POINT_TAG_RE = pattern
        obj._inject_analysis_metadata(SVG)
        reference = weakref.ref(pattern.callback)
        del obj, pattern
        gc.collect()
        self.assertIsNone(reference())

    def test_source_headers_regex_literals_and_direct_native_failure(self):
        root = Path(__file__).resolve().parents[2]
        source = ast.parse(
            (
                oracle_source() / "kerykeion/charts/drawer.py"
            ).read_text()
        )
        klass = next(
            node
            for node in source.body
            if isinstance(node, ast.ClassDef) and node.name == "ChartDrawer"
        )
        for name in ("_inject_projected_house_metadata", "_inject_analysis_metadata"):
            function = getattr(d.ChartDrawer, name)
            original = next(
                node
                for node in klass.body
                if isinstance(node, ast.FunctionDef) and node.name == name
            )
            current = ast.parse(textwrap.dedent(inspect.getsource(function))).body[0]
            self.assertEqual(ast.dump(original.args), ast.dump(current.args))
            self.assertEqual(len(current.body), 2)
            with (
                patch.object(
                    d._native,
                    "drawer_operation",
                    side_effect=RuntimeError("native metadata sentinel"),
                ),
                self.assertRaisesRegex(RuntimeError, "native metadata sentinel"),
            ):
                function(object(), object())
        for name in (
            "_CHART_POINT_TAG_RE",
            "_CHART_POINT_ID_ATTR_RE",
            "_CHART_POINT_ANALYSIS_ATTR_RE",
        ):
            original = next(
                node
                for node in klass.body
                if isinstance(node, ast.Assign)
                and any(
                    isinstance(target, ast.Name) and target.id == name
                    for target in node.targets
                )
            )
            self.assertEqual(
                getattr(d.ChartDrawer, name).pattern,
                ast.literal_eval(original.value.args[0]),
            )

    def test_isolated_source_metadata_envelopes(self):
        root = Path(__file__).resolve().parents[2]
        sys.path.insert(0, str(root))
        from tools.rust_core.differential import run_children

        source = oracle_source()
        verify_oracle_source(source)
        script = "import sys,runpy,json;sys.path.insert(0,sys.argv[1]);n=runpy.run_path(sys.argv[2]);print(json.dumps(n['snapshot'](),ensure_ascii=True))"
        env = dict(os.environ)
        env.pop("PYTHONPATH", None)
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        outputs = run_children(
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
        old, new = [json.loads(outputs[name]) for name in ("source", "candidate")]
        self.assertEqual(len(old), 42)
        for index, values in enumerate(zip(old, new, strict=True)):
            with self.subTest(case=index):
                self.assertEqual(*values)


if __name__ == "__main__":
    main()
