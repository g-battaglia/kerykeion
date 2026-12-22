"""Pinned renderer and sidereal label callbacks on installed ChartDrawer entry points."""

import hashlib
import io
import logging
from contextlib import redirect_stdout
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from compatibility_paths import ROOT
from pydantic import ValidationError

from kerykeion import ChartDataFactory, ChartDrawer
from kerykeion.charts.drawer import (
    CHART_RENDERERS,
    InfoSectionBuilder,
    NatalChartRenderer,
    ProgressionChartRenderer,
    SynastryChartRenderer,
    TransitChartRenderer,
)
from kerykeion.ephemeris_backend import backend
from kerykeion.schemas import AstrologicalSubjectModel
from kerykeion.schemas.exceptions import KerykeionException


FIXTURE = ROOT / "validation/references/reference-primary-directions/subject_sidereal.json"
FIXTURE_SHA256 = "0617dc3e1238592a7d7ddad67cbd2cecf5116483c39aa2a05852174c823e503c"
# The regenerated sidereal input produces these same SVG bytes on the previous wheel.
ORDINARY_SVG_SHA256 = "0b1ab5c0e11c76a5737a948eae7008a4aa0789bf6eb64dbb4fa7e9d934a6e364"
NAME = "SyntheticAxisName"
RENDER_ROUTES = (
    ("generate_svg_string", True),
    ("save_svg", True),
    ("generate_wheel_only_svg_string", False),
    ("save_wheel_only_svg_file", False),
    ("generate_aspect_grid_only_svg_string", False),
    ("save_aspect_grid_only_svg_file", False),
)
WARNINGS = [
    'external_view is a classic-style option and the modern style ignores it; '
    'pass style="classic" to keep the external layout.',
    'show_degree_indicators is a classic-style option and the modern style ignores it; '
    'pass style="classic" for it to take effect.',
]


def natal_chart(*, tropical=False):
    """Use the pinned position words without opening an astronomy session."""
    data = FIXTURE.read_bytes()
    if hashlib.sha256(data).hexdigest() != FIXTURE_SHA256:
        raise AssertionError("pinned sidereal subject fixture differs")
    subject = AstrologicalSubjectModel.model_validate_json(data)
    if tropical:
        subject = subject.model_copy(update={
            "zodiac_type": "Tropical", "sidereal_mode": None, "ayanamsa_value": None,
        })
    return ChartDataFactory.create_natal_chart_data(subject)


def run_svg(drawer, route, path):
    method = getattr(drawer, route)
    if route.startswith("save_"):
        # The installed test runner reserves its own stdout for the JSON receipt.
        with redirect_stdout(io.StringIO()) as notice:
            method(output_path=path.parent, filename=path.stem)
        if notice.getvalue() != f"SVG Generated Correctly in: {path}\n":
            raise AssertionError(f"Unexpected save notice: {notice.getvalue()!r}")
        return path.read_text()
    return method(minify=False)


class PublicDrawerAyanamsaCallbackTests(unittest.TestCase):
    def test_builtin_label_keeps_pinned_svg_bytes(self):
        svg = ChartDrawer(natal_chart()).generate_svg_string(minify=False)
        self.assertIn("Ayanamsa: Lahiri", svg)
        self.assertEqual(hashlib.sha256(svg.encode()).hexdigest(), ORDINARY_SVG_SHA256)

    def test_render_variants_invoke_callback_once_and_project_only_visible_rows(self):
        chart = natal_chart()
        for route, label_visible in RENDER_ROUTES:
            with self.subTest(route=route), TemporaryDirectory() as directory:
                drawer = ChartDrawer(chart, style="classic", show_degree_indicators=False)
                output = Path(directory) / "chart.svg"
                with patch.object(backend.ephe, "get_ayanamsa_name", return_value=NAME) as lookup:
                    result = run_svg(drawer, route, output)
                lookup.assert_called_once_with(1)
                self.assertIn("<svg", result)
                self.assertEqual(NAME in result, label_visible)

    def test_callback_failure_keeps_identity_and_prevents_file_writes(self):
        chart = natal_chart()
        failure = AttributeError("synthetic ayanamsa lookup failure")
        for route, _ in RENDER_ROUTES:
            with self.subTest(route=route), TemporaryDirectory() as directory:
                drawer = ChartDrawer(chart, style="classic", show_degree_indicators=False)
                output = Path(directory) / "chart.svg"
                with patch.object(backend.ephe, "get_ayanamsa_name", side_effect=failure) as lookup:
                    with self.assertRaises(AttributeError) as captured:
                        run_svg(drawer, route, output)
                lookup.assert_called_once_with(1)
                self.assertIs(captured.exception, failure)
                self.assertFalse(output.exists())

    def test_public_info_entries_use_the_same_provider_constant_and_label(self):
        drawer = ChartDrawer(natal_chart(), style="classic")
        builder = InfoSectionBuilder(drawer)
        fields = {}
        with patch.object(backend.ephe, "SIDM_LAHIRI", 7):
            with patch.object(backend.ephe, "get_ayanamsa_name", return_value=NAME) as lookup:
                self.assertEqual(builder.build_zodiac_info(), f"Ayanamsa: {NAME}")
                NatalChartRenderer(drawer).setup_info_sections(fields)
            self.assertEqual([call.args for call in lookup.call_args_list], [(7,), (7,)])
        self.assertIn(f"Ayanamsa: {NAME}", fields.values())

        for result, expected in [("", "Ayanamsa: "), (None, "Ayanamsa: None")]:
            with self.subTest(result=result):
                with patch.object(backend.ephe, "get_ayanamsa_name", return_value=result):
                    self.assertEqual(builder.build_zodiac_info(), expected)
        with patch.object(backend.ephe, "get_ayanamsa_name", None):
            with self.assertRaisesRegex(TypeError, "'NoneType' object is not callable"):
                builder.build_zodiac_info()

    def test_tropical_and_invalid_style_do_not_consult_provider(self):
        tropical = ChartDrawer(natal_chart(tropical=True))
        sidereal = ChartDrawer(natal_chart())
        with patch.object(backend.ephe, "get_ayanamsa_name") as lookup:
            tropical.generate_svg_string(minify=False)
            self.assertEqual(InfoSectionBuilder(tropical).build_zodiac_info(), "Zodiac: Tropical")
            with self.assertRaisesRegex(KerykeionException, "Style 'invalid' is not available"):
                sidereal.generate_svg_string(style="invalid")
        lookup.assert_not_called()

    def test_modern_warnings_precede_lookup_and_can_prevent_it(self):
        chart = natal_chart()
        logger = logging.getLogger("kerykeion.charts.drawer")
        for reject in (False, True):
            with self.subTest(reject=reject):
                events = []
                refusal = RuntimeError("warning delivery refused")

                class RecordWarning(logging.Handler):
                    def emit(self, record):
                        events.append(record.getMessage())
                        if reject:
                            raise refusal

                def lookup(mode):
                    events.append(mode)
                    return NAME

                drawer = ChartDrawer(
                    chart, style="modern", external_view=True, show_degree_indicators=False,
                )
                handler = RecordWarning(logging.WARNING)
                logger.addHandler(handler)
                try:
                    with patch.object(backend.ephe, "get_ayanamsa_name", lookup):
                        if reject:
                            with self.assertRaises(RuntimeError) as captured:
                                drawer.generate_svg_string(minify=False)
                            self.assertIs(captured.exception, refusal)
                        else:
                            self.assertIn(NAME, drawer.generate_svg_string(minify=False))
                finally:
                    logger.removeHandler(handler)
                self.assertEqual(events, WARNINGS[:1] if reject else [*WARNINGS, 1])

    def test_custom_renderer_resolves_name_only_inside_inherited_info_stage(self):
        chart = natal_chart()
        events = []
        refusal = RuntimeError("custom stage refused")
        reject = False

        class StagedRenderer(NatalChartRenderer):
            def setup_circles(self, fields):
                events.append("circles")
                if reject:
                    raise refusal
                super().setup_circles(fields)

            def setup_aspects(self, fields):
                events.append("aspects")
                super().setup_aspects(fields)

            def setup_info_sections(self, fields):
                events.append("enter-info")
                super().setup_info_sections(fields)
                events.append("leave-info")

            def setup_grids(self, fields):
                events.append("grids")
                super().setup_grids(fields)

        def lookup(mode):
            events.append(mode)
            return NAME

        with patch.dict(CHART_RENDERERS, Natal=StagedRenderer):
            with patch.object(backend.ephe, "get_ayanamsa_name", lookup):
                drawer = ChartDrawer(chart, style="classic")
                self.assertIn(NAME, drawer.generate_svg_string(minify=False))
                self.assertEqual(events, ["circles", "aspects", "enter-info", 1, "leave-info", "grids"])
                reject = True
                events.clear()
                with self.assertRaises(RuntimeError) as captured:
                    drawer.generate_svg_string(minify=False)
                self.assertIs(captured.exception, refusal)
                self.assertEqual(events, ["circles"])


    def test_custom_output_uses_canonical_template_before_every_projection(self):
        chart = natal_chart()
        drop_key = "top_left_3"

        class DiscardsField(NatalChartRenderer):
            def render(self, fields):
                super().render(fields)
                del fields[drop_key]

        with patch.dict(CHART_RENDERERS, Natal=DiscardsField):
            for route, _ in RENDER_ROUTES:
                with self.subTest(route=route), TemporaryDirectory() as directory:
                    output = Path(directory) / "chart.svg"
                    drawer = ChartDrawer(chart, style="classic", show_degree_indicators=False)
                    with self.assertRaises(ValidationError) as captured:
                        run_svg(drawer, route, output)
                    self.assertEqual(captured.exception.title, "ChartTemplateModel")
                    self.assertEqual(
                        captured.exception.errors(include_input=False, include_url=False),
                        [{"type": "missing", "loc": ("top_left_3",), "msg": "Field required"}],
                    )
                    self.assertFalse(output.exists())

            drop_key = "makeLunarPhase"
            drawer = ChartDrawer(chart, style="modern", show_degree_indicators=False)
            with self.assertRaises(ValidationError) as captured:
                drawer.generate_wheel_only_svg_string(minify=False)
            self.assertEqual(
                captured.exception.errors(include_input=False, include_url=False),
                [{"type": "missing", "loc": ("makeLunarPhase",), "msg": "Field required"}],
            )

            # The template declaration supplies the optional description, while
            # the renderer packer supplies all six bottom slots before validation.
            for drop_key, digest in (
                ("stringDescription", "2ac33b434af092b119c196d0c17c61c7dd2c652444f25116bb08317167baead1"),
                ("bottom_left_5", "6952bba6aa1f5586835cedb1622b9c767d36685dee574410c0db1b5419236c9f"),
            ):
                with self.subTest(drop_key=drop_key):
                    drawer = ChartDrawer(chart, style="classic", show_degree_indicators=False)
                    svg = drawer.generate_svg_string(minify=False)
                    self.assertEqual(hashlib.sha256(svg.encode()).hexdigest(), digest)

    def test_renderer_receives_source_canvas_and_layout_scalar_types(self):
        natal = natal_chart()
        first = natal.subject
        second = first.model_copy(update={"name": "Peer"})
        transit = ChartDataFactory.create_transit_chart_data(first, second)
        cases = (
            ("Natal", natal, (890, 550, 0.0, 50.0, 50.0, 0.0, 0.0, 0.0), (438, 7)),
            ("Transit", transit, (1244, 550, 48.0, 50.0, 50.0, 2, 12.0, 12.0), (532, 0)),
        )
        callback_keys = (
            "chart_width", "chart_height", "houses_and_planets_translate_y",
            "aspect_grid_translate_y", "aspect_list_translate_y", "title_translate_y",
            "elements_translate_y", "qualities_translate_y",
        )
        packed_keys = ("lunar_phase_translate_y", "bottom_left_translate_y")

        def typed(values):
            return [(type(value), value) for value in values]

        for kind, chart, initial, packed in cases:
            with self.subTest(kind=kind):
                callback = []
                renderer_type = CHART_RENDERERS[kind]

                class ScalarRenderer(renderer_type):
                    def render(self, fields):
                        callback.append((
                            typed(fields[key] for key in callback_keys),
                            [key for key in packed_keys if key in fields],
                        ))
                        super().render(fields)
                        fields.update(chart_width=733.25, chart_height=612, elements_translate_y=17)
                        del fields["top_left_3"]

                with patch.dict(CHART_RENDERERS, {kind: ScalarRenderer}):
                    drawer = ChartDrawer(chart, style="classic")
                    with self.assertRaises(ValidationError) as captured:
                        drawer.generate_svg_string(minify=False)
                self.assertEqual(callback, [(typed(initial), [])])
                (error,) = captured.exception.errors(include_url=False)
                self.assertEqual((error["type"], error["loc"]), ("missing", ("top_left_3",)))
                expected = (733.25, 612, *initial[2:6], 17, initial[7], *packed)
                self.assertEqual(
                    typed(error["input"][key] for key in (*callback_keys, *packed_keys)),
                    typed(expected),
                )

    def test_renderer_numeric_replacements_keep_validation_operands(self):
        chart = natal_chart()
        for field, value, category in (
            ("title_translate_y", 7.5, "int_from_float"),
            ("makePlanets", 23, "string_type"),
            ("makePlanets", 23.0, "string_type"),
        ):
            with self.subTest(field=field, value=value, type=type(value)):
                class ScalarRenderer(NatalChartRenderer):
                    def render(self, fields):
                        super().render(fields)
                        fields[field] = value

                with patch.dict(CHART_RENDERERS, Natal=ScalarRenderer):
                    drawer = ChartDrawer(chart, style="classic")
                    with self.assertRaises(ValidationError) as captured:
                        drawer.generate_svg_string(minify=False)
                (error,) = captured.exception.errors(include_url=False)
                self.assertEqual((error["type"], error["loc"]), (category, (field,)))
                self.assertIs(type(error["input"]), type(value))
                self.assertEqual(error["input"], value)

    def test_renderer_publishes_only_source_rows_before_failing_sidereal_callback(self):
        natal = natal_chart()
        first = natal.subject
        second = first.model_copy(update={"name": "Second"})
        cases = (
            ("Natal", NatalChartRenderer, natal, "Location:", []),
            ("Transit", TransitChartRenderer, ChartDataFactory.create_transit_chart_data(first, second),
             "Natal: 1985-03-10 06:15 [+01:00]", [""]),
            ("Progression", ProgressionChartRenderer,
             ChartDataFactory.create_progression_chart_data(first, second),
             "Natal: 1985-03-10 06:15 [+01:00]", [""]),
            ("Synastry", SynastryChartRenderer,
             ChartDataFactory.create_synastry_chart_data(first, second, include_relationship_score=False),
             "Sidereal:", ["", ""]),
        )

        for kind, renderer_type, data, first_row, bottom_before_lookup in cases:
            for registered in (False, True):
                with self.subTest(kind=kind, registered=registered):
                    failure = AttributeError("sidereal label refused")
                    seed = {"caller": "kept", "top_left_1": "before", "bottom_left_4": "untouched"}
                    caller_fields = seed.copy()
                    during = []

                    def visible_fields(fields):
                        return {
                            key: value
                            for key, value in fields.items()
                            if key == "caller" or key.startswith(("top_left_", "bottom_left_"))
                        }

                    def lookup(mode):
                        during.append((mode, visible_fields(caller_fields)))
                        raise failure

                    class GivesAccessToFields(renderer_type):
                        def setup_info_sections(self, fields):
                            nonlocal caller_fields
                            caller_fields = fields
                            fields.update(seed)
                            super().setup_info_sections(fields)

                    with patch.object(backend.ephe, "get_ayanamsa_name", lookup):
                        with self.assertRaises(AttributeError) as captured:
                            if registered:
                                with patch.dict(CHART_RENDERERS, {kind: GivesAccessToFields}):
                                    ChartDrawer(data, style="classic").generate_svg_string(minify=False)
                            else:
                                drawer = ChartDrawer(data, style="classic")
                                renderer_type(drawer).setup_info_sections(caller_fields)
                    self.assertIs(captured.exception, failure)
                    self.assertEqual(len(during), 1)
                    mode, rows = during[0]
                    self.assertEqual(mode, 1)
                    self.assertEqual(rows, visible_fields(caller_fields))
                    self.assertEqual(rows["caller"], "kept")
                    self.assertEqual(rows["bottom_left_4"], "untouched")
                    self.assertEqual(
                        {key for key in rows if key.startswith("top_left_")},
                        {f"top_left_{i}" for i in range(6)},
                    )
                    self.assertEqual(rows["top_left_0"], first_row)
                    self.assertEqual(rows["top_left_1"], "Greenwich, GB")
                    if kind == "Progression":
                        self.assertEqual(rows["top_left_3"], "Transit: 1985-03-10 06:15 [+01:00]")
                    self.assertEqual(
                        [value for key, value in rows.items()
                         if key.startswith("bottom_left_") and key != "bottom_left_4"],
                        bottom_before_lookup,
                    )

    def test_renderer_preserves_callback_edits_to_rows_already_written(self):
        caller_fields = {}

        class SharesFields(NatalChartRenderer):
            def setup_info_sections(self, fields):
                nonlocal caller_fields
                caller_fields = fields
                super().setup_info_sections(fields)

        def lookup(_mode):
            caller_fields["top_left_0"] = "CallbackChangedTopRow"
            return NAME

        with patch.dict(CHART_RENDERERS, Natal=SharesFields):
            with patch.object(backend.ephe, "get_ayanamsa_name", lookup):
                svg = ChartDrawer(natal_chart(), style="classic").generate_svg_string(minify=False)
        self.assertIn("CallbackChangedTopRow", svg)
        self.assertIn(NAME, svg)
