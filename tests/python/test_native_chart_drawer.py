"""Linked drawer preparation over manual canonical models; no astronomy.

The complete constructor/layout and renderer observation protocol is not inferred
from these prefix/helper cases. Source runs only in isolated in-memory W0 children.
"""

import ast
import inspect
import json
import os
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from kerykeion.charts import drawer as d
from kerykeion.schemas import models as m
if __name__ != "<run_path>":
    from oracle_inputs import candidate_root, oracle_python, oracle_source, verify_oracle_source


def point(name, value=15.0):
    return m.KerykeionPointModel.model_construct(
        name=name,
        quality="Cardinal",
        element="Fire",
        sign="Ari",
        sign_num=0,
        position=value,
        abs_pos=value,
        emoji="♈",
        house=None,
        retrograde=False,
        speed=1.0,
        declination=0.0,
    )


def subject(**changes):
    fields = {
        "name": "Manual",
        "city": "City",
        "lat": 0.0,
        "lng": 0.0,
        "active_points": [],
        "fixed_stars": [],
        "active_midpoints": [],
    }
    fields.update(changes)
    return m.AstrologicalSubjectModel.model_construct(**fields)


def chart(dual=False, **changes):
    values = {
        "chart_type": "Synastry" if dual else "Natal",
        "active_points": [],
        "active_aspects": [],
        "aspects": [],
        "element_distribution": m.ElementDistributionModel.model_construct(
            fire=1.0,
            earth=1.0,
            air=1.0,
            water=1.0,
            fire_percentage=25,
            earth_percentage=25,
            air_percentage=25,
            water_percentage=25,
        ),
        "quality_distribution": m.QualityDistributionModel.model_construct(
            cardinal=1.0,
            fixed=1.0,
            mutable=1.0,
            cardinal_percentage=34,
            fixed_percentage=33,
            mutable_percentage=33,
        ),
    }
    values.update(
        {
            "first_subject": subject(name="First"),
            "second_subject": subject(name="Second"),
        }
        if dual
        else {"subject": subject()}
    )
    values.update(changes)
    return (m.DualChartDataModel if dual else m.SingleChartDataModel).model_construct(
        **values
    )


def full_chart():
    """Synthetic civil labels, nominal points and twelve cusps; no provider."""
    houses = [
        "First_House",
        "Second_House",
        "Third_House",
        "Fourth_House",
        "Fifth_House",
        "Sixth_House",
        "Seventh_House",
        "Eighth_House",
        "Ninth_House",
        "Tenth_House",
        "Eleventh_House",
        "Twelfth_House",
    ]
    value = subject(
        nation="IT",
        tz_str="UTC",
        year=2000,
        month=1,
        day=1,
        hour=12,
        minute=0,
        iso_formatted_local_datetime="2000-01-01T12:00:00+00:00",
        iso_formatted_utc_datetime="2000-01-01T12:00:00+00:00",
        julian_day=2451545.0,
        day_of_week="Saturday",
        zodiac_type="Tropical",
        houses_system_identifier="P",
        houses_system_name="Placidus",
        perspective_type="Apparent Geocentric",
        houses_names_list=houses,
        is_diurnal=True,
        sun=point("Sun"),
        active_points=["Sun"],
    )
    value.sun.point_type = "AstrologicalPoint"
    for i, name in enumerate(houses):
        cusp = point(name, i * 30.0)
        cusp.point_type = "House"
        setattr(value, name.lower(), cusp)
    return chart(subject=value, active_points=["Sun"])


def options(**changes):
    values = {
        name: parameter.default
        for name, parameter in inspect.signature(
            d.ChartDrawer.__init__
        ).parameters.items()
        if parameter.kind == parameter.KEYWORD_ONLY
    }
    values.update(changes)
    return values


def basic_options(**changes):
    values = options(**changes)
    return {
        name: values[name]
        for name in inspect.signature(
            d.ChartDrawer._store_basic_configuration
        ).parameters
        if name != "self"
    }


def envelope(call, events=None):
    try:
        return ["return", call(), events or []]
    except Exception as error:  # noqa: BLE001 -- object-protocol error envelope
        return [
            "error",
            type(error).__name__,
            str(error),
            None
            if error.__cause__ is None
            else [type(error.__cause__).__name__, str(error.__cause__)],
            None
            if error.__context__ is None
            else [type(error.__context__).__name__, str(error.__context__)],
            error.__suppress_context__,
            events or [],
        ]


def prepare(value, **settings):
    receiver = d.ChartDrawer.__new__(d.ChartDrawer)
    receiver._store_basic_configuration(**basic_options(**settings))
    receiver._extract_chart_data(value)
    receiver._configure_active_celestial_points()
    return receiver


def prepared_state(receiver):
    return [
        receiver.chart_type,
        receiver.active_points is receiver.chart_data.active_points,
        receiver.active_aspects is receiver.chart_data.active_aspects,
        receiver.first_obj
        is (
            receiver.chart_data.subject
            if receiver.chart_type == "Natal"
            else receiver.chart_data.first_subject
        ),
        receiver.second_obj
        is (
            None
            if receiver.chart_type == "Natal"
            else receiver.chart_data.second_subject
        ),
        [p.name for p in receiver.available_kerykeion_celestial_points],
        [p.name for p in receiver.second_subject_celestial_points],
        [dict(row) for row in receiver.available_planets_setting],
        [dict(row) for row in receiver.second_subject_available_planets_setting],
        [dict(row) for row in receiver.all_available_planets_setting],
        receiver._wheel_scale,
        type(receiver._wheel_scale).__name__,
        receiver._vertical_offsets,
    ]


def snapshot():
    """Bounded linked helper behavior and constructor red, without SVG vectors."""
    results = []
    for dual in (False, True):
        for dynamic in (False, True):
            value = chart(dual, active_points=["Sun", "Moon"])
            first = value.first_subject if dual else value.subject
            first.sun = point("Sun")
            first.moon = point("Moon", 20.0)
            if dual:
                value.second_subject.moon = point("Moon", 25.0)
            if dynamic:
                first.fixed_stars = [point("Custom Star"), point("Sirius")]
                first.active_midpoints = [point("Sun_Moon_Midpoint")]
                if dual:
                    value.second_subject.fixed_stars = [point("Second Star")]
            results.append(envelope(lambda value=value: prepared_state(prepare(value))))

    value = chart()

    def no_dump(*args, **kwargs):
        raise AssertionError("chart model_dump executed")

    with patch.object(m.SingleChartDataModel, "model_dump", no_dump):
        results.append(
            envelope(lambda: [d.ChartDrawer(value, auto_size=False).chart_type])
        )

    for value in (object(), subject()):
        results.append(
            envelope(
                lambda value=value: d.ChartDrawer(
                    value, theme="invalid", auto_size=False
                )
            )
        )

    for kwargs in (
        {"chart_language": "invalid", "style": "invalid"},
        {"double_chart_aspect_grid_type": "invalid", "glyph_size": "invalid"},
        {"style": "invalid", "theme": "invalid"},
        {"glyph_size": "invalid", "theme": "invalid"},
    ):
        results.append(envelope(lambda kwargs=kwargs: d.ChartDrawer(chart(), **kwargs)))

    receiver = d.ChartDrawer.__new__(d.ChartDrawer)
    first = point("First Star", 10.0)
    last = point("Last Star", 20.0)
    midpoint = point("Midpoint", 30.0)
    value = SimpleNamespace(
        fixed_stars=[
            SimpleNamespace(name="Same-Star", marker=first),
            SimpleNamespace(name="same star", marker=last),
        ],
        active_midpoints=[SimpleNamespace(name="same_star", marker=midpoint)],
        sun=point("Sun"),
    )
    selected = receiver._collect_subject_points(value, ["Sun", "SAME STAR", "missing"])
    results.append(
        [
            "collect",
            [getattr(p, "marker", p).name for p in selected],
            selected[0] is value.sun,
        ]
    )

    events = []

    class FalsePoint(SimpleNamespace):
        def __bool__(self):
            events.append("star truth")
            return False

    value = SimpleNamespace(
        fixed_stars=[FalsePoint(name="same_star")], active_midpoints=[midpoint]
    )
    midpoint.name = "same_star"
    selected = receiver._collect_subject_points(value, ["SAME STAR"])
    results.append(["false fallback", selected[0] is midpoint, events])

    events = []
    value = SimpleNamespace(fixed_stars=[], active_midpoints=[], sun=point("Sun"))
    ordinary_getattr, ordinary_hasattr = getattr, hasattr

    def read(obj, name, *default):
        events.append(["get", name])
        return ordinary_getattr(obj, name, *default)

    def has(obj, name):
        events.append(["has", name])
        return ordinary_hasattr(obj, name)

    with patch.dict(d.__dict__, getattr=read, hasattr=has):
        selected = receiver._collect_subject_points(value, ["Sun", "sun"])
    results.append(["current primitives", [p.name for p in selected], events])

    events = []
    original = receiver._collect_subject_points

    def callback(value, names):
        events.append(["collect", value.name, list(names)])
        return original(value, names)

    value = chart(True, active_points=["Sun"])
    value.first_subject.sun = point("Sun")
    value.second_subject.sun = point("Sun", 20)
    receiver._store_basic_configuration(**basic_options())
    receiver._extract_chart_data(value)
    receiver._collect_subject_points = callback
    receiver._configure_active_celestial_points()
    results.append(["current collect", prepared_state(receiver), events])

    offsets = d.VerticalOffsetsConfig()
    offsets.shift_bottom_anchored_elements(2.5)
    offsets.shift_top_elements(-3)
    results.append(["offsets", offsets.to_dict()])

    for shared in (False, True):
        events = []

        class Language:
            observations = events

            def __init__(self, **values):
                self.values = values
                self.observations.append(["construct", list(values.items())])

            def model_dump(self):
                self.observations.append(["dump", self.values["marker"]])
                return self.values

        primary = {"marker": "primary"}
        fallback = primary if shared else {"marker": "fallback"}
        receiver = d.ChartDrawer.__new__(d.ChartDrawer)
        receiver.chart_language = "CUSTOM"

        def pair(
            language, overrides, _events=events, _primary=primary, _fallback=fallback
        ):
            _events.append(["pair", language, overrides])
            return _primary, _fallback

        with patch.dict(
            d.__dict__, load_language_pair=pair, KerykeionLanguageModel=Language
        ):
            receiver._load_language_settings({"marker": "overrides"})
        results.append(
            [
                "language",
                events,
                receiver._language_dict is receiver._fallback_language_dict,
                receiver.language_settings is receiver._language_dict,
            ]
        )

    receiver = d.ChartDrawer.__new__(d.ChartDrawer)
    receiver.chart_language = "EN"
    with patch.dict(d.__dict__, load_language_pair=lambda *_: ({}, {})):
        results.append(envelope(lambda: receiver._load_language_settings(None)))

    class Language:
        def __init__(self, **values):
            self.values = values

        def model_dump(self):
            return self.values

    from collections import UserDict

    for primary in (None, [], {3: "wrong"}, UserDict(marker="mapping")):
        receiver = d.ChartDrawer.__new__(d.ChartDrawer)
        receiver.chart_language = "EN"
        with patch.dict(
            d.__dict__,
            load_language_pair=lambda *_, _primary=primary: (
                _primary,
                {"marker": "fallback"},
            ),
            KerykeionLanguageModel=Language,
        ):
            results.append(
                envelope(
                    lambda _receiver=receiver: (
                        _receiver._load_language_settings(None),
                        getattr(_receiver, "_language_dict", None),
                    )
                )
            )
    value = full_chart()
    with (
        patch.object(m.SingleChartDataModel, "model_dump", no_dump),
        patch.object(m.AstrologicalSubjectModel, "model_dump", no_dump),
    ):

        def render_manual():
            svg = d.ChartDrawer(value, auto_size=False).generate_svg_string()
            return ["<svg" in svg, "Manual" in svg]

        results.append(envelope(render_manual))
    return results


class NativeDrawerPreparation(unittest.TestCase):
    def test_real_constructor_model_dump_red_is_green(self):
        value = chart()
        with patch.object(
            m.SingleChartDataModel,
            "model_dump",
            side_effect=AssertionError("chart model_dump executed"),
        ):
            receiver = d.ChartDrawer(value, auto_size=False)
        self.assertEqual(receiver.chart_type, "Natal")
        self.assertIs(receiver.chart_data, value)
        self.assertIs(receiver.first_obj, value.subject)
        self.assertIs(receiver.active_points, value.active_points)

    def test_prepared_aliases_and_point_references_remain_captured(self):
        value = chart(active_points=["Sun"])
        value.subject.sun = point("Sun")
        receiver = d.ChartDrawer(value, auto_size=False)
        old = value.subject.sun
        value.subject.sun = point("Sun", 20)
        old.position = 22.0
        self.assertIs(receiver.available_kerykeion_celestial_points[0], old)
        self.assertEqual(
            receiver.available_kerykeion_celestial_points[0].position, 22.0
        )
        captured = receiver.first_obj
        value.subject = subject(name="Replacement")
        self.assertIs(receiver.first_obj, captured)
        self.assertIsNot(receiver.first_obj, value.subject)

    def test_linked_helpers_are_direct_native_delegates(self):
        for name in (
            "__init__",
            "_store_basic_configuration",
            "_extract_chart_data",
            "_configure_active_celestial_points",
            "_collect_subject_points",
            "_load_language_settings",
            "_validate_chart_style",
            "_validate_glyph_size",
            "_live_display_fields",
        ):
            node = ast.parse(inspect.getsource(getattr(d.ChartDrawer, name)).strip())
            self.assertTrue(
                any(
                    isinstance(n, ast.Attribute) and n.attr == "drawer_operation"
                    for n in ast.walk(node)
                ),
                name,
            )
            self.assertFalse(
                any(
                    isinstance(n, (ast.If, ast.For, ast.While, ast.ListComp))
                    for n in ast.walk(node)
                ),
                name,
            )

    def test_native_projection_does_not_call_any_chart_or_subject_dump(self):
        value = chart()
        receiver = d.ChartDrawer(value, auto_size=False)
        with (
            patch.object(
                m.SingleChartDataModel,
                "model_dump",
                side_effect=AssertionError("chart dump"),
            ),
            patch.object(
                m.AstrologicalSubjectModel,
                "model_dump",
                side_effect=AssertionError("subject dump"),
            ),
        ):
            fields = receiver._live_display_fields()
        self.assertEqual(fields["subject"]["name"], "Manual")
        value.subject = subject(name="Replacement")
        receiver.first_obj.name = "Captured live"
        self.assertEqual(
            receiver._live_display_fields()["subject"]["name"], "Captured live"
        )


    def test_source_manual_preparation_envelopes(self):
        root = Path(__file__).resolve().parents[2]
        sys.path.insert(0, str(root))
        from tools.rust_core.differential import run_children

        source = oracle_source()
        verify_oracle_source(source)
        source_python = oracle_python()
        script = "import sys,runpy,json;sys.path.insert(0,sys.argv[1]);ns=runpy.run_path(sys.argv[2]);print(json.dumps(ns['snapshot'](),ensure_ascii=True))"
        env = dict(os.environ)
        env.pop("PYTHONPATH", None)
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        output = run_children(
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
        self.assertEqual(json.loads(output["source"]), json.loads(output["candidate"]))
        self.assertEqual(len(json.loads(output["source"])), 24)


if __name__ == "__main__":
    unittest.main()
