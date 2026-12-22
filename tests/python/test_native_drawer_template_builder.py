"""Current template builder/stage protocols over manual values, without astronomy.

Default per-section model observation and the render tail remain distinct until
linked and proved. These inputs use supplied stage/model declarations, never
execute old candidate Kerykeion helper bodies and persist no SVG/vector output.
"""

import ast
import builtins
import inspect
import json
import os
import sys
from pathlib import Path
from types import SimpleNamespace
from unittest import TestCase, main
from unittest.mock import patch

from kerykeion.charts import drawer as d
from kerykeion.charts import utils as u
if __name__ != "<run_path>":
    from oracle_inputs import candidate_root, oracle_python, oracle_repository, oracle_source, verify_oracle_source


def envelope(call, events):
    try:
        return ["return", call(), events.copy()]
    except Exception as error:  # noqa: BLE001 -- exact Source boundary envelope
        return [
            "error",
            type(error).__name__,
            str(error),
            None if error.__cause__ is None else type(error.__cause__).__name__,
            None if error.__context__ is None else type(error.__context__).__name__,
            error.__suppress_context__,
            events.copy(),
        ]


def builder_case(kind, scale=1.0, failing=None, disc=False, renderer_class=None):
    events = []

    def helper(name, value):
        def callback(*args, **kwargs):
            events.append([name, list(args), list(kwargs.items())])
            if name == failing:
                raise ValueError(name)
            return value

        return callback

    colors = {"paper_0": "PAPER", "paper_1": "BG"}
    colors.update({f"zodiac_icon_{i}": f"SIGN{i}" for i in range(12)})
    obj = SimpleNamespace(
        chart_type=kind,
        color_style_tag="/* current */",
        height=777,
        width=1200,
        main_radius=240,
        _vertical_offsets={
            "wheel": 50.5,
            "grid": 0,
            "aspect_grid": 50,
            "aspect_list": 50,
            "title": 0,
            "elements": 0,
            "qualities": 0,
            "lunar_phase": 518.5,
            "bottom_left": 0.5,
        },
        chart_colors_settings=colors,
        transparent_background=False,
        planets_settings=[{"id": 0, "color": "INK"}],
        aspects_settings=[{"degree": 0, "color": "ASPECT"}],
        fire=4.0,
        earth=3.0,
        air=2.0,
        water=1.0,
        cardinal=4.0,
        fixed=3.0,
        mutable=3.0,
        _wheel_growth_scale=helper("growth", scale),
        _draw_zodiac_circle_slices=helper("slices", "<ZODIAC/>"),
        _translate=helper("translate", "TEXT"),
        _get_chart_title=helper("title", "A & B"),
        _get_chart_description=helper("description", "City < Nation"),
        _dynamic_viewbox=helper("viewbox", "0 -15 1200 807"),
    )

    def renderer(data):
        events.append(
            ["renderer", list(data), obj._wheel_scale, obj._wheel_translate_y]
        )
        if failing == "renderer":
            raise ValueError("renderer")
        data["bottom_left_0"] = ""
        data["bottom_left_1"] = "First & row"
        data["bottom_left_3"] = "Next < row"
        data["makeLunarPhase"] = "<DISC/>" if disc else ""

    if renderer_class is None:
        obj._renderer = SimpleNamespace(render=renderer)
    else:
        # Retain the existing manual field/hook fixture but give the extension
        # the actual public drawer receiver and actual registry construction.
        receiver = d.ChartDrawer.__new__(d.ChartDrawer)
        receiver.__dict__.update(vars(obj))
        obj = receiver
        with patch.dict(d.CHART_RENDERERS, {"OwnedExtension": renderer_class}):
            obj._renderer = d.get_chart_renderer("OwnedExtension", obj)

    def model(**fields):
        events.append(["model", list(fields)])
        if failing == "model":
            raise ValueError("model")
        return fields

    with patch.object(d, "ChartTemplateModel", model):
        return envelope(
            lambda: d.ChartDrawer._create_template_dictionary(
                obj, custom_title="CALLER"
            ),
            events,
        )


def stage_case(failing=None, replaced=False):
    events = []
    obj = SimpleNamespace()

    def setup(name):
        def run(value):
            events.append([name, value is data])
            if name == failing:
                raise RuntimeError(name)
            if replaced and name == "setup_circles":
                obj.setup_aspects = setup("new aspects")

        return run

    for name in (
        "setup_circles",
        "setup_aspects",
        "setup_info_sections",
        "setup_grids",
        "setup_house_comparison",
    ):
        setattr(obj, name, setup(name))
    data = {}
    return envelope(lambda: d.BaseChartRenderer.render(obj, data), events)


def snapshot():
    cases = [
        builder_case(kind, scale, disc=disc)
        for kind in ("Natal", "Transit", "Composite")
        for scale in (1.0, 1.15, 1.45)
        for disc in (False, True)
    ]
    cases += [
        builder_case("Natal", failing=stage)
        for stage in (
            "growth",
            "slices",
            "translate",
            "title",
            "description",
            "viewbox",
            "renderer",
            "model",
        )
    ]
    cases += [
        stage_case(stage)
        for stage in (
            None,
            "setup_circles",
            "setup_aspects",
            "setup_info_sections",
            "setup_grids",
            "setup_house_comparison",
        )
    ]
    cases += [stage_case(replaced=True)]
    return cases


class NativeTemplateBuilder(TestCase):
    def test_default_canonical_builder_uses_current_dimensions_and_no_model_dump(self):
        from kerykeion.schemas import models
        from test_native_chart_drawer import full_chart

        obj = d.ChartDrawer(full_chart(), auto_size=False)
        obj.width, obj.height, obj.color_style_tag = (
            1200,
            777,
            "/* current CSS marker */",
        )
        with (
            patch.object(
                models.SingleChartDataModel,
                "model_dump",
                side_effect=AssertionError("chart dump"),
            ),
            patch.object(
                models.AstrologicalSubjectModel,
                "model_dump",
                side_effect=AssertionError("subject dump"),
            ),
        ):
            template = obj._create_template_dictionary(custom_title="Current < title")
        self.assertIsInstance(template, d.ChartTemplateModel)
        self.assertEqual((template.chart_width, template.chart_height), (1200, 777))
        self.assertEqual(template.viewbox, "0 -15 1200 807")
        self.assertEqual(template.color_style_tag, "/* current CSS marker */")
        self.assertEqual(template.stringTitle, "Current &lt; title")

    def test_source_manual_common_builder_stages_xml_and_errors(self):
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
        old, new = [json.loads(outputs[key]) for key in ("source", "candidate")]
        self.assertEqual(len(old), 33)
        for index, pair in enumerate(zip(old, new, strict=True)):
            with self.subTest(case=index):
                self.assertEqual(*pair)

    def test_registered_renderer_can_consume_inherited_source_info_helpers(self):
        """Run each extension helper through the actual native template consumer.

        Manual fields and current callbacks are supplied by the existing builder
        fixture. No subject is calculated, original Source body is executed, or
        default chart/renderer engine is replaced by a second implementation.
        """
        subject = SimpleNamespace(
            effective_houses_system_identifier="P",
            effective_houses_system_name="Placidus",
            lunar_phase=SimpleNamespace(
                moon_phase_name="Full Moon", get=lambda key, default: "15"),
        )
        latitude, longitude = object(), object()
        cases = (
            ("latitude", "LAT"), ("longitude", "LON"),
            ("houses", "Placidus Houses"),
            ("phase", "Lunar Phase: Full Moon"),
            ("day", "Lunation Day: 15"),
            ("domification", "Domification: Placidus"),
        )
        for helper, expected in cases:
            with self.subTest(helper=helper):
                created, coordinates = [], []

                class Extension(d.BaseChartRenderer):
                    def __init__(self, drawer):
                        super().__init__(drawer)
                        created.append(self)
                        drawer.first_obj = subject
                        drawer._translate = lambda key, default: default

                    def setup_circles(self, data):
                        pass

                    def setup_aspects(self, data):
                        pass

                    def setup_info_sections(self, data):
                        if helper == "latitude":
                            value = self._format_latitude(latitude, True)
                        elif helper == "longitude":
                            value = self._format_longitude(longitude)
                        elif helper == "houses":
                            value = self.drawer._format_houses_system_string(subject)
                        elif helper == "phase":
                            value = self.drawer._format_lunar_phase_name_string(subject)
                        elif helper == "day":
                            value = self.drawer._format_lunation_day_string(subject)
                        else:
                            value = self.drawer._get_domification_string()
                        data["bottom_left_0"] = value

                    def setup_grids(self, data):
                        pass

                def convert_lat(value, positive, negative):
                    coordinates.append((value, positive, negative))
                    return "LAT"

                def convert_lon(value, positive, negative):
                    coordinates.append((value, positive, negative))
                    return "LON"

                with (patch.object(d, "convert_latitude_coordinate_to_string", convert_lat),
                      patch.object(d, "convert_longitude_coordinate_to_string", convert_lon)):
                    result = builder_case("Natal", renderer_class=Extension)
                self.assertEqual(result[0], "return", result)
                # The native builder packs the one filled caption into the
                # final slot. Assert the actual consumer result after packing.
                self.assertEqual([result[1][f"bottom_left_{index}"] for index in range(6)],
                                 ["", "", "", "", "", expected])
                # The inherited seventh helper is already served and remains
                # the actual final stage, with the original mapping write.
                self.assertEqual(result[1]["makeHouseComparisonGrid"], "")
                self.assertEqual(len(created), 1)
                self.assertIs(type(created[0]), Extension)
                self.assertIs(type(created[0].drawer), d.ChartDrawer)
                self.assertEqual(coordinates, [(latitude, "N", "S")] if helper == "latitude"
                                 else [(longitude, "East", "West")] if helper == "longitude"
                                 else [])

    def test_extension_helpers_keep_declarations_and_enter_native_before_callbacks(self):
        """Compare pinned declaration syntax only; every body enters native first."""
        import hashlib
        import subprocess

        source = subprocess.check_output([
            "git", "-C", str(oracle_repository()), "show",
            "f7608a1dee404afc16a440e4bf565eeeec46bcbd:kerykeion/charts/drawer.py",
        ])
        self.assertEqual(hashlib.sha256(source).hexdigest(),
                         "31faed2e1fcd8bfc004ac910e7b16012415d6700c67f2a1251723ae9706c9e7b")
        tree = ast.parse(source)
        original_alias = next(node for node in tree.body if isinstance(node, ast.Assign)
                              and any(isinstance(target, ast.Name) and target.id == "FirstSubjectType"
                                      for target in node.targets))
        current_alias = next(node for node in ast.parse(inspect.getsource(d)).body
                             if isinstance(node, ast.Assign)
                             and any(isinstance(target, ast.Name) and target.id == "FirstSubjectType"
                                     for target in node.targets))
        self.assertEqual(ast.dump(current_alias), ast.dump(original_alias))
        self.assertEqual(d.FirstSubjectType.__args__,
                         (d.AstrologicalSubjectModel, d.CompositeSubjectModel, d.PlanetReturnModel))
        names = {
            "BaseChartRenderer": ("_format_latitude", "_format_longitude"),
            "ChartDrawer": ("_format_houses_system_string", "_format_lunar_phase_name_string",
                            "_format_lunation_day_string", "_get_domification_string"),
        }
        for owner_name, methods in names.items():
            owner = getattr(d, owner_name)
            original_owner = next(node for node in tree.body
                                  if isinstance(node, ast.ClassDef) and node.name == owner_name)
            for name in methods:
                with self.subTest(owner=owner_name, method=name):
                    function = getattr(owner, name)
                    original = next(node for node in original_owner.body
                                    if isinstance(node, ast.FunctionDef) and node.name == name)
                    current = ast.parse(inspect.getsource(function).strip()).body[0]
                    self.assertEqual(ast.dump(current.args), ast.dump(original.args))
                    self.assertEqual(ast.dump(current.returns), ast.dump(original.returns))
                    self.assertEqual(ast.get_docstring(current, clean=False),
                                     ast.get_docstring(original, clean=False))
                    sentinel = RuntimeError("owned native extension entry")
                    args = [object() for parameter in inspect.signature(function).parameters.values()
                            if parameter.default is inspect.Parameter.empty]
                    with patch.object(d._native, "drawer_operation", side_effect=sentinel):
                        with self.assertRaises(RuntimeError) as caught:
                            function(*args)
                    self.assertIs(caught.exception, sentinel)

    def test_extension_caption_callback_order_none_shortcuts_and_error_identity(self):
        """Current descriptors and f-string conversions run in Source order."""
        for operation in ("houses", "domification", "phase", "day"):
            for failing in (None, "name", "translate", "format"):
                with self.subTest(operation=operation, failing=failing):
                    events = []
                    failure = RuntimeError("owned helper " + str(failing))

                    class Text:
                        def __init__(self, label):
                            self.label = label

                        def __format__(self, spec):
                            events.append(("format", self.label, spec))
                            if failing == "format":
                                raise failure
                            return self.label

                    class Phase:
                        @property
                        def moon_phase_name(self):
                            events.append(("name",))
                            if failing == "name":
                                raise failure
                            return "Full Moon"

                        def get(self, key, default):
                            events.append(("get", key, default))
                            return Text("15")

                    class Subject:
                        @property
                        def effective_houses_system_identifier(self):
                            events.append(("id",))
                            return "P"

                        @property
                        def effective_houses_system_name(self):
                            events.append(("name",))
                            if failing == "name":
                                raise failure
                            return "Placidus"

                        @property
                        def lunar_phase(self):
                            events.append(("phase",))
                            return phase

                    class Drawer:
                        @property
                        def first_obj(self):
                            events.append(("first",))
                            return subject

                        def __getattribute__(self, name):
                            if name == "_translate":
                                events.append(("lookup_translate",))
                            return object.__getattribute__(self, name)

                        def _translate(self, key, default):
                            events.append(("translate", key, default))
                            if failing == "translate":
                                raise failure
                            return Text(default)

                    phase, subject, drawer = Phase(), Subject(), Drawer()
                    method = {
                        "houses": d.ChartDrawer._format_houses_system_string,
                        "domification": d.ChartDrawer._get_domification_string,
                        "phase": d.ChartDrawer._format_lunar_phase_name_string,
                        "day": d.ChartDrawer._format_lunation_day_string,
                    }[operation]
                    expected = {
                        "houses": [("id",), ("lookup_translate",), ("name",),
                                   ("translate", "houses_system_P", "Placidus"),
                                   ("format", "Placidus", ""), ("lookup_translate",),
                                   ("translate", "houses", "Houses"), ("format", "Houses", "")],
                        "domification": [("first",), ("id",), ("lookup_translate",),
                                         ("translate", "domification", "Domification"),
                                         ("format", "Domification", ""), ("lookup_translate",),
                                         ("first",), ("name",),
                                         ("translate", "houses_system_P", "Placidus"),
                                         ("format", "Placidus", "")],
                        "phase": [("phase",), ("phase",), ("name",), ("lookup_translate",),
                                  ("translate", "lunar_phase", "Lunar Phase"),
                                  ("format", "Lunar Phase", ""), ("lookup_translate",),
                                  ("translate", "full_moon", "Full Moon"),
                                  ("format", "Full Moon", "")],
                        "day": [("phase",), ("lookup_translate",),
                                ("translate", "lunation_day", "Lunation Day"),
                                ("format", "Lunation Day", ""), ("phase",),
                                ("get", "moon_phase", ""), ("format", "15", "")],
                    }[operation]
                    stop = next((index + 1 for index, event in enumerate(expected)
                                 if event[0] == failing), len(expected))
                    if failing is not None and any(event[0] == failing for event in expected):
                        with self.assertRaises(RuntimeError) as caught:
                            method(drawer, *(() if operation == "domification" else (subject,)))
                        self.assertIs(caught.exception, failure)
                    else:
                        value = method(drawer, *(() if operation == "domification" else (subject,)))
                        self.assertEqual(value, {"houses": "Placidus Houses",
                                               "domification": "Domification: Placidus",
                                               "phase": "Lunar Phase: Full Moon",
                                               "day": "Lunation Day: 15"}[operation])
                    self.assertEqual(events, expected[:stop])
                    if operation in ("phase", "day"):
                        events.clear()
                        phase = None
                        self.assertEqual(method(drawer, subject), "")
                        self.assertEqual(events, [("phase",)])

    def test_native_delegates_and_unchanged_source_signatures(self):
        root = Path(__file__).resolve().parents[2]
        for function, file, klass in (
            (d.ChartDrawer._create_template_dictionary, "drawer.py", "ChartDrawer"),
            (d.BaseChartRenderer.render, "drawer.py", "BaseChartRenderer"),
            (u.escape_svg_text, "utils.py", None),
        ):
            tree = ast.parse(
                (
                    oracle_source() / "kerykeion/charts" / file
                ).read_text()
            )
            if klass:
                tree = next(
                    node
                    for node in tree.body
                    if isinstance(node, ast.ClassDef) and node.name == klass
                )
            original = next(
                node
                for node in tree.body
                if isinstance(node, ast.FunctionDef) and node.name == function.__name__
            )
            current = ast.parse(inspect.getsource(function).strip()).body[0]
            self.assertEqual(ast.dump(original.args), ast.dump(current.args))
            self.assertEqual(len(current.body), 2)
            with (
                patch.object(
                    u._native,
                    "drawer_operation",
                    side_effect=RuntimeError("native sentinel"),
                ),
                self.assertRaisesRegex(RuntimeError, "native sentinel"),
            ):
                args = [
                    object()
                    for param in inspect.signature(function).parameters.values()
                    if param.default is inspect.Parameter.empty
                    and param.kind != inspect.Parameter.KEYWORD_ONLY
                ]
                function(*args)


if __name__ == "__main__":
    main()
