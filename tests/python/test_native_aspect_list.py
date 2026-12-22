"""Source aspect-list stages over shared checked native layout and raw models."""

import ast
import gc
import inspect
import json
import os
import sys
import types
import weakref
from pathlib import Path
from types import SimpleNamespace
from unittest import TestCase, main
from unittest.mock import patch

from kerykeion.charts import utils as u
from kerykeion.schemas.models import AspectModel
if __name__ != "<run_path>":
    from oracle_inputs import candidate_root, oracle_python, oracle_source, verify_oracle_source


def aspect(orbit=2.5):
    """One identical manually supplied aspect, without an ephemeris provider."""
    return AspectModel(
        p1_name="Sun",
        p1_owner="FIRST",
        p2_name="Moon",
        p2_owner="SECOND",
        p1_abs_pos=10,
        p2_abs_pos=100,
        p1=0,
        p2=1,
        aspect="square",
        aspect_degrees=90,
        orbit=orbit,
        diff=90,
        aspect_movement="Applying",
    )


def envelope(function, events):
    """Capture ordinary errors/cause/context and current callback effects."""
    try:
        return ["return", function(), events]
    except Exception as error:  # noqa: BLE001 -- exact supplied protocol errors

        def describe(value):
            return None if value is None else [type(value).__name__, str(value)]

        return [
            "error",
            type(error).__name__,
            str(error),
            describe(error.__cause__),
            describe(error.__context__),
            error.__suppress_context__,
            events,
        ]


def ordinary(count, per, line, height, orbit=2.5):
    """Default, signed, zero and extended-capacity list paths on manual data."""
    return envelope(
        lambda: u.draw_transit_aspect_list(
            "A & B",
            [aspect(orbit)] * count,
            object(),
            [{"name": "square", "degree": 90}],
            aspects_per_column=per,
            line_height=line,
            chart_height=height,
        ),
        [],
    )


def callbacks(mode):
    """Current framework classes, helpers, next/generator laziness and effects."""
    events = []

    class Row(dict):
        def __getitem__(self, key):
            events.append(["get", self.get("tag"), key])
            if mode == "getter_stop" and key == "name":
                raise StopIteration("current setting")
            if mode == "getter_error" and key == "name":
                raise ValueError("current setting")
            if mode == "value_lifetime" and key in ("aspect", "degree"):
                return Glyph(super().__getitem__(key))
            return super().__getitem__(key)

    rows = [
        Row(tag="OTHER", name="other", degree=30),
        Row(tag="MATCH", name="square", degree=90),
        Row(tag="LATE", name="square", degree=91),
    ]

    class Settings(list):
        def __iter__(self):
            events.append(["settings-iterator"])
            if mode == "capture_next":
                u.next = lambda *_: "LATE-NEXT"
            return super().__iter__()

    class Glyph(str):
        def __del__(self):
            events.append(["drop-glyph", str(self)])

    if mode == "value_lifetime":
        rows[1]["degree"] = "90"
    if mode in ("first_none", "first_zero", "first_empty"):
        rows[1]["degree"] = {
            "first_none": None,
            "first_zero": 0,
            "first_empty": "",
        }[mode]
    rows = Settings(rows)
    values = [
        {
            "tag": "ASPECT",
            "p1_name": "Sun",
            "p2_name": "Moon",
            "aspect": "square",
            "orbit": 2.5,
        }
    ]

    def model(**fields):
        events.append(["aspect-model", list(fields)])
        if mode == "model_error":
            raise ValueError("current aspect model")
        return Row(**fields)

    def language(**fields):
        events.append(["language-model", list(fields)])
        if mode == "language_error":
            raise ValueError("current language model")
        return object()

    def glyph(name):
        events.append(["glyph", name])
        if mode == "glyph_error":
            raise ValueError("current glyph")
        if mode == "alias":
            u.convert_decimal_to_degree_string = lambda *_: "CURRENT-DEGREES"
        return Glyph(name) if mode in ("glyph_lifetime", "value_lifetime") else name

    def degree(value):
        events.append(["degree", value])
        return "DEGREE"

    def escape(value):
        events.append(["escape", value])
        return "TITLE"

    def current_next(iterator, default):
        events.append(["next", isinstance(iterator, types.GeneratorType), default])
        if mode == "lazy":
            return "OVERRIDE"
        if mode == "next_error":
            raise ValueError("current next")
        if mode == "iterator_capture":
            rows[0]["name"] = "square"
        return next(iterator, default)

    with patch.multiple(
        u,
        create=True,
        AspectModel=model,
        KerykeionLanguageCelestialPointModel=language,
        _resolve_point_glyph_id=glyph,
        convert_decimal_to_degree_string=degree,
        escape_svg_text=escape,
        next=current_next,
    ):
        return envelope(
            lambda: u.draw_transit_aspect_list("TITLE", values, {"LANG": {}}, rows),
            events,
        )


def snapshot():
    """Finite application-only ordinary/callback/error coverage for the list."""
    cases = [
        ordinary(count, per, line, height)
        for count in (0, 1, 16, 153)
        for per, line, height in (
            (14, 14, None),
            (0, 14, None),
            (2, -14, 550),
            (-2, -7, -20),
            (14, 0, None),
            (14, 14, 800.5),
        )
    ]
    cases.extend(
        ordinary(1, 14, 14, None, orbit)
        for orbit in (
            1e25,
            -1e25,
            1e308,
            -1e308,
            float("nan"),
            float("inf"),
            float("-inf"),
        )
    )
    cases.extend(
        callbacks(mode)
        for mode in (
            "normal",
            "alias",
            "lazy",
            "next_error",
            "getter_error",
            "getter_stop",
            "glyph_error",
            "model_error",
            "language_error",
            "iterator_capture",
            "capture_next",
            "glyph_lifetime",
            "value_lifetime",
            "first_none",
            "first_zero",
            "first_empty",
        )
    )
    return cases


class NativeAspectList(TestCase):
    def test_native_sentinel_replaces_the_original_list_algorithm(self):
        marker = RuntimeError("native list sentinel")
        original = u._native.drawer_operation

        def entry(operation, *args, **kwargs):
            if operation == "transit_aspect_list":
                raise marker
            return original(operation, *args, **kwargs)

        with (
            patch.object(u._native, "drawer_operation", side_effect=entry),
            self.assertRaises(RuntimeError) as caught,
        ):
            u.draw_transit_aspect_list("TITLE", [], object(), [])
        self.assertIs(caught.exception, marker)

    def test_zero_stride_fails_before_empty_emission(self):
        result = ordinary(0, 14, 0, None)
        self.assertEqual(result[:3], ["error", "ZeroDivisionError", "division by zero"])

    def test_current_next_observes_a_nominal_lazy_generator(self):
        result = callbacks("lazy")
        self.assertEqual(result[0], "return")
        self.assertIn(["next", True, None], result[-1])
        self.assertNotIn(["get", "OTHER", "name"], result[-1])

    def test_next_is_captured_before_settings_iterator_creation(self):
        result = callbacks("capture_next")
        self.assertEqual(result[0], "return")
        events = result[-1]
        self.assertLess(
            events.index(["settings-iterator"]), events.index(["next", True, None])
        )
        self.assertNotIn("LATE-NEXT", result[1])

    def test_supplied_next_can_retain_and_release_the_native_generator(self):
        retained = []
        refs = []

        class Rows:
            def __iter__(self):
                return self

            def __next__(self):
                raise StopIteration

        def collect(iterator, default):
            self.assertIsInstance(iterator, types.GeneratorType)
            retained.append(iterator)
            return default

        rows = Rows()
        refs.append(weakref.ref(rows))
        with patch.object(u, "next", collect, create=True):
            u.draw_transit_aspect_list("TITLE", [aspect()], object(), rows)
        del rows
        gc.collect()
        self.assertIsNotNone(refs[0]())
        retained.clear()
        gc.collect()
        self.assertIsNone(refs[0]())

    def typed_fields(self, orbit):
        """Existing owned-document ingress on identical manual canonical models."""
        from kerykeion.charts import drawer as d
        from test_native_chart_drawer import chart, full_chart

        first = full_chart().subject
        data = chart(
            dual=True,
            chart_type="Transit",
            first_subject=first,
            second_subject=first,
            active_points=["Sun"],
            aspects=[],
        )
        # This private typed boundary receives the same manually supplied models;
        # it does not claim full mutable live section-read order or constructor.
        receiver = SimpleNamespace(
            chart_data=data,
            first_obj=first,
            second_obj=first,
            chart_type="Transit",
            active_points=data.active_points,
            active_aspects=data.active_aspects,
        )
        data.aspects = [aspect(orbit)]
        return u._native.drawer_operation("document", d.__dict__, receiver, ())

    def test_typed_payload_preserves_finite_orbit_overflow_class(self):
        for orbit in (1e308, -1e308):
            with self.subTest(orbit=orbit):
                fields = self.typed_fields(orbit)
                with self.assertRaises(OverflowError) as caught:
                    u._native.drawer_template_payload(
                        fields, plain=True, auto_size=False
                    )
                self.assertEqual(
                    str(caught.exception), "cannot convert float infinity to integer"
                )
                self.assertIsNone(caught.exception.__cause__)
                self.assertIsNone(caught.exception.__context__)

    def test_typed_side_grid_degree_and_zodiac_errors_keep_python_classes(self):
        """Finite binary64 input can overflow the Source-scaled degree floor."""
        fields = self.typed_fields(2.5)
        fields["second_subject"]["sun"]["position"] = 1e308
        with self.assertRaisesRegex(
            OverflowError, "cannot convert float infinity to integer"
        ):
            u._native.drawer_template_payload(fields, plain=True, auto_size=False)
        # Wheel-only labels floor the unscaled position; they have no artificial
        # finite capacity restriction and do not visit the scaled side grids.
        svg = u._native.render_chart(
            fields, variant="wheel", style="classic", auto_size=False
        )
        self.assertIn("<svg", svg)
        for field in ("first_subject", "second_subject"):
            fields[field]["zodiac_type"] = "Sidereal"
            fields[field]["sidereal_mode"] = "FAGAN_BRADLEY"
            fields[field]["ayanamsa_value"] = 1e308
        with self.assertRaisesRegex(
            OverflowError, "cannot convert float infinity to integer"
        ):
            u._native.drawer_template_payload(
                fields, plain=True, auto_size=False, show_ayanamsa_value=True
            )

    def test_owned_document_nonfinite_projection_remains_a_required_gap(self):
        """Source-valid nonfinite orbit reaches null in the existing serde seam.

        This is an executable existing-boundary refusal, not an accepted domain
        restriction. Direct native Rust/list arithmetic and live Python helpers
        preserve the source classes; full document projection remains required.
        """
        for orbit in (float("nan"), float("inf"), float("-inf")):
            with self.subTest(orbit=orbit):
                with self.assertRaises(u._native.NativeCalculationError) as caught:
                    u._native.drawer_template_payload(
                        self.typed_fields(orbit), plain=True, auto_size=False
                    )
                self.assertEqual(
                    caught.exception.args[:2],
                    ("invalid_configuration", "invalid type: null, expected f64"),
                )

    def test_signature_native_guard_and_source_original_negative(self):
        root = Path(__file__).resolve().parents[2]
        sys.path.insert(0, str(root))
        from tools.rust_core.architecture import inspect_native, inspect_python

        path = oracle_source() / "kerykeion/charts/utils.py"
        old = next(
            n
            for n in ast.parse(path.read_text()).body
            if isinstance(n, ast.FunctionDef) and n.name == "draw_transit_aspect_list"
        )
        body = inspect.getsource(u.draw_transit_aspect_list)
        current = ast.parse(body).body[0]
        self.assertEqual(ast.dump(old.args), ast.dump(current.args))
        self.assertEqual(ast.dump(old.returns), ast.dump(current.returns))
        self.assertEqual(inspect_python(body, str(path)), [])
        self.assertTrue(inspect_python(ast.unparse(old), str(path)))
        binder = root / "crates/python/src/drawer_bridge.rs"
        self.assertEqual(inspect_native(binder.read_text(), str(binder)), [])

    def test_isolated_source_list_envelopes(self):
        root = Path(__file__).resolve().parents[2]
        sys.path.insert(0, str(root))
        from tools.rust_core.differential import run_children

        source = oracle_source()
        verify_oracle_source(source)
        script = "import sys,runpy,json;sys.path.insert(0,sys.argv[1]);n=runpy.run_path(sys.argv[2]);print(json.dumps(n['snapshot'](),ensure_ascii=True))"
        env = dict(os.environ)
        env.pop("PYTHONPATH", None)
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        results = run_children(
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
        old, new = [json.loads(results[name]) for name in ("source", "candidate")]
        self.assertEqual(len(old), 47)
        for i, values in enumerate(zip(old, new, strict=True)):
            with self.subTest(case=i):
                self.assertEqual(*values)


if __name__ == "__main__":
    main()
