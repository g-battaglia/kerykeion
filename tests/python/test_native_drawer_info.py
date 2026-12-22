"""Borrowed default INFO builders/stages over identical manual models and hooks.

No ephemeris values are calculated. Source/candidate envelopes are compared only
in isolated memory; default grid/comparison document and physical/frame contracts
remain separate. Every newly linked public body has a native-sentinel guard.
"""

import ast
import gc
import inspect
import json
import os
import runpy
import sys
import types
import weakref
from pathlib import Path
from types import SimpleNamespace
from unittest import TestCase, main
from unittest.mock import patch

from kerykeion.charts import drawer as d
from kerykeion.charts import utils as u
from kerykeion.schemas import models as m
if __name__ != "<run_path>":
    from oracle_inputs import candidate_root, oracle_python, oracle_source, verify_oracle_source


def envelope(call, events):
    try:
        return ["return", call(), events.copy()]
    except Exception as error:  # noqa: BLE001 -- exact original application envelope
        return [
            "error",
            type(error).__name__,
            str(error),
            error.args,
            None if error.__cause__ is None else type(error.__cause__).__name__,
            None if error.__context__ is None else type(error.__context__).__name__,
            error.__suppress_context__,
            events.copy(),
        ]


def utility_cases():
    values = []
    for coord in (
        0.0,
        -0.0,
        41.9,
        -33.8688,
        1e25,
        -1e25,
        1e308,
        float("nan"),
        float("inf"),
    ):
        values.append(
            envelope(
                lambda coord=coord: u._convert_coordinate_to_string(coord, "N", "S"), []
            )
        )
    for text in ("Rome", "Rome, City, Italy", "中文, Middle, 中文", "Ends,", ""):
        for length in (-1, 0, 5, 35):
            values.append(
                envelope(
                    lambda text=text, length=length: u.format_location_string(
                        text, length
                    ),
                    [],
                )
            )
    for text in (
        "2000-01-01T12:00:00+00:39:58",
        "20230615",
        "2023-W24-4🌓14:30:00+01:00",
        "2023-06-15 14:30:00-00:00:30",
        "0001-01-01",
        "0000-raw-fieldTabc+raw",
        "-0500-03-21T12:00:00+01:35",
        "-bad",
        "invalid",
        "2023-02-30",
    ):
        values.append(
            envelope(lambda text=text: u.format_datetime_with_timezone(text), [])
        )
    for angle in (
        -1e-300,
        -30.0,
        0.0,
        45.0,
        90.0,
        180.0,
        270.0,
        360.0,
        float("inf"),
        float("nan"),
    ):
        values.append(
            envelope(lambda angle=angle: u.calculate_moon_phase_chart_params(angle), [])
        )
        values.append(envelope(lambda angle=angle: u.make_lunar_phase(angle, 90.0), []))
    events = []

    def convert(value):
        events.append(["float", value])
        return 1.25

    def rounder(value):
        events.append(["round", value])
        return 4567

    with (
        patch.object(u, "float", convert, create=True),
        patch.object(u, "round", rounder, create=True),
    ):
        values.append(
            envelope(lambda: u._convert_coordinate_to_string(5.0, "POS", "NEG"), events)
        )
    return values


class Phase(SimpleNamespace):
    def __getitem__(self, key):
        return getattr(self, key)


def manual_subject(**changes):
    fields = {
        "perspective_type": "Apparent Geocentric",
        "is_diurnal": True,
        "zodiac_type": "Tropical",
        "lunar_phase": None,
        "effective_houses_system_identifier": "P",
        "effective_houses_system_name": "Placidus",
        "iso_formatted_utc_datetime": "2000-01-01T12:00:00+00:00",
        "_main_house_fallback": lambda: None,
    }
    fields.update(changes)
    return SimpleNamespace(**fields)


def builder_cases():
    values = []
    for polar in (False, True):
        events = []

        def translate(key, default, events=events):
            events.append(["translate", key, default])
            return default

        first = manual_subject(
            _main_house_fallback=lambda polar=polar: "fallback" if polar else None
        )
        second = manual_subject(
            is_diurnal=False,
            effective_houses_system_identifier="O",
            effective_houses_system_name="Porphyry",
        )
        drawer = SimpleNamespace(
            first_obj=first,
            second_obj=second,
            show_polar_fallback_note=polar,
            show_diurnality=True,
            show_relationship_score=True,
            chart_data=SimpleNamespace(
                relationship_score=SimpleNamespace(
                    score_description="Important", score_value=12
                )
            ),
            _translate=translate,
            _get_zodiac_info=lambda: "Zodiac: Tropical",
            _get_perspective_string=lambda subject: (
                "Perspective: " + subject.perspective_type
            ),
            _format_latitude_string=lambda value, abbreviated: (
                f"LAT {value} {abbreviated}"
            ),
            _format_longitude_string=lambda value, abbreviated: (
                f"LON {value} {abbreviated}"
            ),
        )
        b = d.InfoSectionBuilder(drawer)
        first.lunar_phase = Phase(
            moon_phase_name="Waxing Crescent", degrees_between_s_m=45.0
        )
        calls = [
            lambda b=b: b._translate("key", "fallback"),
            b.build_zodiac_info,
            b.zodiac_row_carries_an_ayanamsa,
            lambda b=b, first=first: b.build_lunar_phase_info_line(first, "Natal "),
            lambda b=b, first=first: b._translated_house_system(first),
            lambda b=b, first=first, second=second: b._translated_house_systems(
                first, second
            ),
            lambda b=b, first=first, second=second: b._marks_a_polar_fallback(
                first, second
            ),
            lambda b=b, first=first, second=second: b._fit_house_row(
                lambda terse, first=first, second=second: "T" if terse else "V" * 100,
                first,
                second,
                1,
            ),
            lambda b=b, second=second: b.build_domification_info(second),
            lambda b=b, first=first: b.build_perspective_info(first, 3, 7.0),
            lambda b=b, first=first, second=second: b.build_houses_system_info(
                first, second
            ),
            lambda b=b, first=first: b._diurnality_value(first),
            lambda b=b, first=first: b.build_diurnality_info(first),
            b.build_relationship_score_info,
            lambda b=b, first=first, second=second: b._is_symbolic_direction(
                first, second
            ),
            lambda b=b, first=first, second=second: b.build_dual_diurnality_info(
                (first, "Natal"), (second, "Transit")
            ),
            lambda b=b: b.build_location_coordinates(41.9, -74.0),
            lambda b=b, first=first: b.build_perspective_info(first, None, 1e308),
        ]
        for call in calls:
            events.clear()
            values.append(envelope(call, events))
        for subject in (first, manual_subject()):
            row = {"before": "retained"}
            events.clear()
            result = envelope(
                lambda b=b, row=row, subject=subject: b.build_lunar_phase_info(
                    row, subject
                ),
                events,
            )
            values.append([result, row])
        row = {f"bottom_left_{i}": "" for i in range(6)}
        events.clear()
        values.append(
            [
                envelope(
                    lambda b=b, row=row, first=first: b.refit_perspective_to_landing(
                        row, first, 3, 7.0
                    ),
                    events,
                ),
                row,
            ]
        )
    return values


def stage_cases():
    fixture = runpy.run_path(
        str(Path(__file__).with_name("test_native_chart_drawer.py"))
    )
    original = fixture["full_chart"]()
    first = original.subject
    second = first.model_copy(
        update={"name": "Second", "city": "Other", "is_diurnal": False}
    )
    composite = m.CompositeSubjectModel.model_construct(
        **first.__dict__, first_subject=first, second_subject=second
    )
    returned = m.PlanetReturnModel.model_construct(
        **first.__dict__, return_type="Solar"
    )
    values = []
    for cls, chart in (
        (d.NatalChartRenderer, original),
        (
            d.CompositeChartRenderer,
            fixture["chart"](chart_type="Composite", subject=composite),
        ),
        (
            d.TransitChartRenderer,
            fixture["chart"](
                True, chart_type="Transit", first_subject=first, second_subject=second
            ),
        ),
        (
            d.ProgressionChartRenderer,
            fixture["chart"](
                True,
                chart_type="Progression",
                first_subject=first,
                second_subject=second,
            ),
        ),
        (
            d.SynastryChartRenderer,
            fixture["chart"](True, first_subject=first, second_subject=second),
        ),
        (
            d.SingleReturnChartRenderer,
            fixture["chart"](chart_type="SingleReturnChart", subject=returned),
        ),
        (
            d.DualReturnChartRenderer,
            fixture["chart"](
                True,
                chart_type="DualReturnChart",
                first_subject=first,
                second_subject=returned,
            ),
        ),
    ):
        drawer = d.ChartDrawer(chart, auto_size=False)
        data = {"before": "retained"}
        drawer._live_display_fields = lambda: (_ for _ in ()).throw(
            AssertionError("INFO must not prepare a document")
        )
        renderer = cls(drawer)
        result = envelope(
            lambda renderer=renderer, data=data: renderer.setup_info_sections(data), []
        )
        values.append([cls.__name__, result, data])
    return values


def current_stage_cases():
    cases = []
    classes = (
        d.NatalChartRenderer,
        d.CompositeChartRenderer,
        d.TransitChartRenderer,
        d.ProgressionChartRenderer,
        d.SynastryChartRenderer,
        d.SingleReturnChartRenderer,
        d.DualReturnChartRenderer,
    )
    for cls in classes:
        for failing in (None, "build_perspective_info"):
            events = []

            class Subject:
                def __init__(self, name):
                    self.name = name
                    self.city = "City"
                    self.nation = "Country"
                    self.lat = 12.5
                    self.lng = -1.5
                    self.iso_formatted_local_datetime = "2000-01-01T12:00:00+01:00"
                    self.day_of_week = "Saturday"
                    self.lunar_phase = Phase(
                        moon_phase_name="Waxing Crescent", degrees_between_s_m=45.0
                    )

                def __getattribute__(self, name, events=events):
                    if name not in ("__dict__", "__class__"):
                        events.append(["field", name])
                    return object.__getattribute__(self, name)

            (first, second) = (Subject("First"), Subject("Second"))
            first.first_subject = second
            first.second_subject = first

            def translate(key, default, events=events):
                events.append(["translate", key, default])
                return default

            def lunar(data, subject, latitude, events=events):
                events.append(["disc", latitude])
                data["makeLunarPhase"] = "<MOON/>"

            drawer = SimpleNamespace(
                first_obj=first,
                second_obj=second,
                geolat=12.5,
                geolon=-1.5,
                _translate=translate,
                _setup_lunar_phase=lunar,
                _clear_element_quality_strings=lambda data, events=events: (
                    events.append(["clear"])
                ),
                _truncate_name=lambda name, **kwargs: name,
            )

            class Builder:
                def __init__(self, owner, events=events, drawer=drawer):
                    events.append(["builder", owner is drawer])

                def __getattribute__(self, name, events=events, failing=failing):
                    events.append(["helper", name])

                    def helper(*args, events=events, failing=failing, **kwargs):
                        events.append(["call", name, list(kwargs)])
                        if name == failing:
                            raise ValueError("current " + name)
                        if name == "build_location_coordinates":
                            return ("LAT", "LON")
                        if name == "zodiac_row_carries_an_ayanamsa":
                            return False
                        if name == "build_relationship_score_info":
                            return ("SCORE", "BAND")
                        if name == "build_lunar_phase_info":
                            args[0][kwargs.get("key_phase", "bottom_left_5")] = "PHASE"
                            return None
                        if name == "refit_perspective_to_landing":
                            return None
                        return name

                    return helper

            renderer = cls.__new__(cls)
            renderer.drawer = drawer
            renderer._return_label = lambda subject: "Solar Return"
            data = {"before": "retained"}
            with patch.object(d, "InfoSectionBuilder", Builder):
                result = envelope(
                    lambda renderer=renderer, data=data: renderer.setup_info_sections(
                        data
                    ),
                    events,
                )
            cases.append([cls.__name__, failing, result, data])
    return cases


def current_builder_cases():
    events = []
    first = manual_subject()
    drawer = SimpleNamespace(
        first_obj=first,
        show_polar_fallback_note=True,
        show_diurnality=True,
        _translate=lambda key, default: default,
    )
    builder = d.InfoSectionBuilder(drawer)
    cases = []

    def any_current(values):
        events.append(["any", isinstance(values, types.GeneratorType), values.__name__])
        return list(values)

    with patch.object(d, "any", any_current, create=True):
        cases.append(
            envelope(lambda: builder._marks_a_polar_fallback(first, None), events)
        )
    retained = []

    def sum_current(values):
        events.append(["sum", isinstance(values, types.GeneratorType), values.__name__])
        retained.append(values)
        return 0.0

    events.clear()
    with patch.object(d, "sum", sum_current, create=True):
        cases.append(
            envelope(
                lambda: builder.build_dual_diurnality_info(
                    (first, "Natal"), (manual_subject(is_diurnal=False), "Transit")
                ),
                events,
            )
        )
    cases.append([list(values) for values in retained])
    events.clear()

    class Label:
        def __format__(self, spec):
            events.append(["format", spec])
            builder._translated_house_systems = lambda *args, **kwargs: (
                events.append(["late", kwargs["terse"]]) or "LATE"
            )
            return "LABEL"

    builder._translate = lambda key, default: Label()
    builder._fit_house_row = lambda compose, *args: compose(False)
    cases.append(envelope(builder.build_domification_info, events))
    return cases


class NativeInfo(TestCase):
    def compare_source(self, name):
        root = Path(__file__).resolve().parents[2]
        sys.path.insert(0, str(root))
        from tools.rust_core.differential import run_children

        source = oracle_source()
        verify_oracle_source(source)
        script = "import sys,runpy,json;sys.path.insert(0,sys.argv[1]);n=runpy.run_path(sys.argv[2]);print(json.dumps(n[sys.argv[3]](),ensure_ascii=True))"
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
                    name,
                ],
                "candidate": [
                    sys.executable,
                    "-B",
                    "-c",
                    script,
                    str(candidate_root()),
                    str(Path(__file__).resolve()),
                    name,
                ],
            },
            env,
            parallel=True,
        )
        (old, new) = [json.loads(result[key]) for key in ("source", "candidate")]
        for index, pair in enumerate(zip(old, new, strict=True)):
            with self.subTest(case=index):
                self.assertEqual(*pair)
        return old

    def test_source_utilities_current_primitives_and_checked_domains(self):
        old = self.compare_source("utility_cases")
        self.assertEqual(old[4][0], "return")
        self.assertTrue(old[4][1].endswith(" N"))

    def test_source_builder_current_fields_helpers_and_fitting(self):
        self.compare_source("builder_cases")

    def test_actual_seven_default_info_stages_do_not_prepare_a_document(self):
        old = self.compare_source("stage_cases")
        self.assertEqual(len(old), 7)
        self.assertTrue(all(case[1][0] == "return" for case in old))

    def test_current_helper_capture_field_order_and_partial_writes(self):
        old = self.compare_source("current_stage_cases")
        self.assertEqual(len(old), 14)
        self.assertTrue(all(case[2][0] == "return" for case in old[::2]))
        self.assertTrue(all(case[2][0] == "error" for case in old[1::2]))

    def test_current_nominal_relays_laziness_and_formatter_capture(self):
        self.compare_source("current_builder_cases")

    def test_native_delegates_keep_original_signatures_docs_and_no_source_executor(
        self,
    ):
        root = Path(__file__).resolve().parents[2]
        sys.path.insert(0, str(root))
        from tools.rust_core.architecture import inspect_python

        source = oracle_source() / "kerykeion/charts"
        marker = RuntimeError("native INFO sentinel")
        targets = []
        old = ast.parse((source / "drawer.py").read_text())
        for cls in old.body:
            if not isinstance(cls, ast.ClassDef):
                continue
            names = {n.name for n in cls.body if isinstance(n, ast.FunctionDef)}
            if cls.name == "InfoSectionBuilder":
                selected = names
            elif cls.name == "ChartDrawer":
                selected = {
                    "_get_zodiac_info",
                    "_get_perspective_string",
                    "_format_latitude_string",
                    "_format_longitude_string",
                    "_setup_lunar_phase",
                    "_clear_element_quality_strings",
                }
            elif cls.name == "BaseChartRenderer":
                selected = {"_return_label"}
            elif cls.name in {
                "NatalChartRenderer",
                "CompositeChartRenderer",
                "TransitChartRenderer",
                "ProgressionChartRenderer",
                "SynastryChartRenderer",
                "SingleReturnChartRenderer",
                "DualReturnChartRenderer",
            }:
                selected = {"setup_info_sections"} & names
            else:
                selected = set()
            if cls.name == "BaseChartRenderer":
                selected.discard("setup_info_sections")
            for node in cls.body:
                if isinstance(node, ast.FunctionDef) and node.name in selected:
                    targets.append(
                        (
                            node,
                            getattr(getattr(d, cls.name), node.name),
                            source / "drawer.py",
                        )
                    )
        old = ast.parse((source / "utils.py").read_text())
        names = {
            "_convert_coordinate_to_string",
            "convert_latitude_coordinate_to_string",
            "convert_longitude_coordinate_to_string",
            "format_location_string",
            "format_datetime_with_timezone",
            "calculate_moon_phase_chart_params",
            "make_lunar_phase",
        }
        targets.extend(
            (node, getattr(u, node.name), source / "utils.py")
            for node in old.body
            if isinstance(node, ast.FunctionDef) and node.name in names
        )
        self.assertEqual(len(targets), 41)
        for old, function, path in targets:
            with self.subTest(name=function.__qualname__):
                import textwrap

                new = ast.parse(textwrap.dedent(inspect.getsource(function))).body[0]
                self.assertEqual(ast.dump(old.args), ast.dump(new.args))
                self.assertEqual(ast.get_docstring(old), ast.get_docstring(new))
                self.assertEqual(inspect_python(ast.unparse(new), str(path)), [])
                self.assertEqual(len(new.body), 2)
                self.assertIsInstance(new.body[1], ast.Return)
                self.assertEqual(
                    ast.unparse(new.body[1].value.func), "_native.drawer_operation"
                )
                args = [
                    object()
                    for p in inspect.signature(function).parameters.values()
                    if p.default is inspect.Parameter.empty
                ]
                with (
                    patch.object(d._native, "drawer_operation", side_effect=marker),
                    self.assertRaises(RuntimeError) as raised,
                ):
                    function(*args)
                self.assertIs(raised.exception, marker)

    def test_raw_terminal_equality_identity_and_nominal_lambda_collection(self):

        class Answer:
            def __bool__(self):
                return False

        answer = Answer()

        class Zodiac:
            def __eq__(self, other):
                return answer

        builder = d.InfoSectionBuilder(
            SimpleNamespace(first_obj=SimpleNamespace(zodiac_type=Zodiac()))
        )
        self.assertIs(builder.zodiac_row_carries_an_ayanamsa(), answer)
        self.assertIs(
            d.InfoSectionBuilder._is_symbolic_direction(
                SimpleNamespace(iso_formatted_utc_datetime=Zodiac()),
                SimpleNamespace(iso_formatted_utc_datetime="UTC"),
            ),
            answer,
        )
        namespace = {"_native": d._native, "__name__": "supplied_info_namespace"}
        function = types.FunctionType(
            d.InfoSectionBuilder.build_domification_info.__code__, namespace
        )
        retained = []

        def fit(compose, first, second, row_index, _namespace=namespace):
            self.assertIsInstance(compose, types.FunctionType)
            self.assertEqual(compose.__name__, "<lambda>")
            self.assertEqual(list(inspect.signature(compose).parameters), ["terse"])
            retained.append(compose)
            _namespace["retained"] = compose
            return "ROW"

        receiver = SimpleNamespace(
            drawer=SimpleNamespace(first_obj=object()),
            _translate=lambda key, default: default,
            _fit_house_row=fit,
        )
        self.assertEqual(function(receiver, None, 1), "ROW")
        reference = weakref.ref(retained[0])
        retained.clear()
        del function, namespace, receiver, fit
        gc.collect()
        self.assertIsNone(reference())


if __name__ == "__main__":
    main()
