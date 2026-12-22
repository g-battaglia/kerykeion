"""S1 public charts differential over manual models and renderer extensions."""

import contextlib
import datetime
import io
import json
import logging
import os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import sys
import tempfile
import threading
from types import MappingProxyType
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from installed_charts_support import chart, chart_kind, differential, normalize, observe, subject


@contextlib.contextmanager
def suppress_save_notice():
    """Suppress the same application notice from Python or native stdout.

    The buffer is intentionally not an assertion operand. The native writer
    owns file output, so replacing sys.stdout alone cannot capture its fd.
    """
    sys.stdout.flush()
    saved = os.dup(1)
    try:
        with open(os.devnull, "wb") as output, contextlib.redirect_stdout(io.StringIO()):
            os.dup2(output.fileno(), 1)
            try:
                yield
            finally:
                os.dup2(saved, 1)
    finally:
        os.close(saved)


def snapshot():
    from kerykeion.charts import drawer as d, draw_modern, draw_planets, glyph_metrics, spreading, svg_metadata, utils
    result = {"public_declarations": observe(lambda: {
        "glyph_drop": d.DIURNALITY_GLYPH_DROP,
        "second_subject_type": repr(d.SecondSubjectType),
        "active_points": d.DEFAULT_ACTIVE_POINTS,
        "type_checking": d.TYPE_CHECKING,
        "drawer_annotations": {name: repr(value) for name, value in d.ChartDrawer.__annotations__.items() if not name.startswith("_")},
    })}
    for indicator in (None, {"start_y": 2.0, "tick_length": 3.0, "arc_radius": 4.0}, {"extra": {"public": [1, 2]}}):
        profile = draw_modern.ClusterProfile(*[float(value) for value in range(1, 12)], indicator=indicator)
        def project_profile(profile=profile):
            value = {"scale": profile.scale_config(), "rows": profile.planet_y_config(), "indicator": profile.indicator_config()}
            if value["indicator"] is not None:
                value["indicator"]["start_y"] = -10.0
                value["indicator_again"] = profile.indicator_config()
            return value
        result["cluster_profile_" + str(indicator)] = observe(project_profile)
    result["modern_public_data"] = observe(lambda: {
        "cusp_scale": draw_modern.CUSP_STAGGER_SCALE,
        "cusp_offset": draw_modern.CUSP_LANE_OFFSET,
        "zodiac_outer": draw_modern.ZODIAC_OUTER_SCALE_MAP,
        "zodiac_inner": draw_modern.ZODIAC_INNER_SCALE_MAP,
        "profiles": {size: {ring: {"scale": profile.scale_config(),
            "rows": profile.planet_y_config(), "indicator": profile.indicator_config(),
            "min_separation": profile.min_separation}
            for ring, profile in rings.items()}
            for size, rings in draw_modern.GLYPH_SIZE_PROFILES.items()},
    })
    manual = subject()
    manual_points = [manual.sun, manual.moon, manual.mercury, manual.venus, manual.mars]
    manual_houses = [getattr(manual, name.lower()) for name in manual.houses_names_list]
    point_settings = [{"name": point.name, "color": "#123456"} for point in manual_points]
    aspect_rows = [
        {"aspect": "square", "p1_abs_pos": 280.0, "p2_abs_pos": 10.0,
         "p1_name": "Sun <&>", "p2_name": "Moon", "orbit": 0.0,
         "aspect_degrees": 90, "diff": 90.0, "aspect_movement": "Separating"},
        {"aspect": "square", "p1_abs_pos": 281, "p2_abs_pos": 11},
        {"aspect": "parallel"},
    ]
    aspect_settings = [{"name": "square", "color": "#ff0000"},
                       {"name": "square", "color": "#0000ff"}]
    for size in ("small", "medium", "large"):
        result["public_modern_single_" + size] = observe(lambda size=size:
            draw_modern.draw_modern_horoscope(manual_points, manual_houses,
                aspect_rows, 300.0, point_settings, aspect_settings,
                show_motion_state=True, show_aspect_movement=True, glyph_size=size))
    for kind in ("Transit", "Synastry", "Progression", "DualReturnChart"):
        result["public_modern_dual_" + kind] = observe(lambda kind=kind:
            draw_modern.draw_modern_dual_horoscope(manual_points, manual_houses,
                manual_points, aspect_rows, 300.0, point_settings, aspect_settings,
                chart_type=kind, show_aspect_movement=True))
    for orientation in (0.0, 179.75):
        crowded = [point.model_copy(deep=True) for point in manual_points]
        for index, point in enumerate(crowded):
            point.abs_pos = (orientation + index * 0.05) % 360.0
            point.position = index + 0.25
        crowded[0].house = None
        crowded[0].retrograde = True
        crowded[0].motion_state = "stationary_direct"
        crowded[0].gauquelin_sector = 30.0
        crowded[1].motion_state = "stationary_retrograde"
        for size in ("small", "large"):
            result["public_modern_crowded_" + str(orientation) + size] = observe(
                lambda crowded=crowded, size=size:
                draw_modern.draw_modern_horoscope(crowded, manual_houses,
                    [], 300.0, point_settings, [], glyph_size=size,
                    show_zodiac_background_ring=False, show_motion_state=True))
    for seventh in (-360.0, -0.5, 0.0, 179.75, 360.0):
        for background in (False, True):
            result["public_modern_ring_geometry_" + str(seventh) + str(background)] = observe(
                lambda seventh=seventh, background=background:
                draw_modern.draw_modern_horoscope([], manual_houses, [], seventh, [], [],
                    show_zodiac_background_ring=background))
    # Whole modern sections share typed borrowed inputs: close cusp lanes,
    # crossing paint order, actual sector longitudes and nullable/duplicate ink.
    for winding, degrees in (
        ("reverse", [float((-i * 30) % 360) for i in range(12)]),
        ("collapsed", [0.0, 0.0, 0.05, 90.0, 120.0, 150.0, 180.0,
                        210.0, 240.0, 270.0, 300.0, 330.0]),
        ("crossing", [100.0, 110.0, 105.0, 190.0, 220.0, 250.0,
                       280.0, 310.0, 340.0, 10.0, 40.0, 70.0]),
    ):
        houses = [house.model_copy(update={"abs_pos": value})
                  for house, value in zip(manual_houses, degrees)]
        result["public_modern_sections_" + winding] = observe(
            lambda houses=houses: draw_modern.draw_modern_horoscope(
                manual_points, houses, aspect_rows, 300.0, point_settings,
                aspect_settings, show_zodiac_background_ring=False,
                show_motion_state=True, show_aspect_movement=True))
    for sectors, label in ((None, "default"),
            ([float((-i * 10 + (0.25 if i % 2 else 0.0)) % 360)
              for i in range(36)], "supplied"), ([0.0], "short")):
        result["public_modern_sections_gauquelin_" + label] = observe(
            lambda sectors=sectors: draw_modern.draw_modern_horoscope(
                manual_points, manual_houses, aspect_rows, 300.0,
                point_settings, aspect_settings, gauquelin_sectors=True,
                gauquelin_cusps=sectors, show_zodiac_background_ring=False))
    result["public_modern_sections_inks_metadata"] = observe(lambda:
        draw_modern.draw_modern_horoscope(manual_points, manual_houses,
            aspect_rows + [{"aspect": "unknown", "p1_abs_pos": True,
                "p2_abs_pos": 45, "orbit": None, "aspect_degrees": 45.0,
                "diff": False, "aspect_movement": "Separating"}],
            300.0, point_settings + [{"name": "Sun", "color": None}],
            [{"name": "square", "color": None},
             {"name": "unknown", "color": "#654321"}],
            show_aspect_movement=True))
    for size, first, second in (("small", manual_points, []),
                                ("large", [], manual_points)):
        result["public_modern_frame_dual_" + size] = observe(
            lambda size=size, first=first, second=second:
            draw_modern.draw_modern_dual_horoscope(first, manual_houses,
                second, aspect_rows, 300.0, point_settings, aspect_settings,
                chart_type="Synastry", show_zodiac_background_ring=False,
                show_motion_state=True, show_aspect_movement=True, glyph_size=size))
    result["public_modern_unknown_size"] = observe(lambda:
        draw_modern.draw_modern_horoscope(manual_points, manual_houses, [],
            300.0, point_settings, [], glyph_size="unknown"))
    for kind in ("Natal", "Transit", "Synastry", "Progression", "DualReturnChart"):
        secondary = None if kind == "Natal" else manual_points
        for external in (False, True):
            result["public_classic_points_" + kind + str(external)] = observe(
                lambda kind=kind, secondary=secondary, external=external:
                draw_planets.draw_planets(240, manual_points, point_settings,
                    80, 120.0, 300.0, kind, secondary,
                    None if secondary is None else point_settings,
                    external_view=external, first_circle_radius=0,
                    second_circle_radius=36, show_motion_state=True))
    complete_settings = [dict(row, label=row["name"]) for row in point_settings]
    for kind in ("Natal", "Transit"):
        result["public_classic_complete_" + kind] = observe(lambda kind=kind:
            draw_planets.draw_planets(240, manual_points, complete_settings, 80,
                120.0, 300.0, kind,
                None if kind == "Natal" else manual_points,
                None if kind == "Natal" else complete_settings,
                first_circle_radius=0, show_motion_state=True))
    # Circular Classic placement keeps duplicate/wrap crowds and caller labels.
    for label, positions in (("pair", [0.0, 1.0, 180.0]),
                             ("wrap", [359.5, 0.25, 120.0]),
                             ("coincident", [0.0, 0.0, 0.0]),
                             ("five", [0.0, 0.0, 0.0, 0.0, 0.0])):
        selected = [point.model_copy(update={"abs_pos": value})
                    for point, value in zip(manual_points, positions)]
        settings = [dict(row, label="Label " + row["name"])
                    for row in point_settings[:len(selected)]]
        result["public_classic_circular_" + label] = observe(
            lambda selected=selected, settings=settings:
            draw_planets.draw_planets(240, selected, settings, 80, 120.0,
                300.0, "Natal", first_circle_radius=0, show_motion_state=True))
    for kind in ("Transit", "Synastry"):
        outer = manual_points[:2] + manual_houses[:1]
        outer_settings = [dict(name=point.name, label=point.name, color="#345678",
                               glyph_id="FixedStar" if index == 0 else None)
                          for index, point in enumerate(outer)]
        result["public_classic_outer_no_indicators_" + kind] = observe(
            lambda kind=kind: draw_planets.draw_planets(240, manual_points,
                complete_settings, 80, 120.0, 300.0, kind, outer,
                outer_settings, show_degree_indicators=False, show_motion_state=True))
    result["public_classic_secondary_settings_fallback"] = observe(lambda:
        draw_planets.draw_planets(240, manual_points, complete_settings, 80,
            120.0, 300.0, "Synastry", manual_points[:2]))
    layout_messages = []
    layout_error = RuntimeError("public layout logging failed")
    fail_layout = False
    class LayoutMessages(logging.Handler):
        def emit(self, record):
            layout_messages.append(record.getMessage())
            if fail_layout:
                raise layout_error
    layout_logger = logging.getLogger("kerykeion.charts.draw_planets")
    old_layout_level = layout_logger.level
    layout_handler = LayoutMessages()
    layout_logger.addHandler(layout_handler)
    try:
        selected = [point.model_copy(update={"abs_pos": value})
                    for point, value in zip(manual_points, [0.0, 1.0, 180.0])]
        settings = [dict(row, label="Label " + row["name"])
                    for row in point_settings[:len(selected)]]
        def render_logged_classic():
            return draw_planets.draw_planets(240, selected, settings, 80,
                120.0, 300.0, "Natal", first_circle_radius=0)
        layout_logger.setLevel(logging.DEBUG)
        result["public_classic_debug_output"] = observe(render_logged_classic)
        result["public_classic_debug_messages"] = list(layout_messages)
        layout_messages.clear()
        fail_layout = True
        def logging_failure_identity():
            try:
                render_logged_classic()
            except RuntimeError as actual:
                return [actual is layout_error, str(actual)]
            return [False, "logging failure was not propagated"]
        result["public_classic_debug_error"] = observe(logging_failure_identity)
        layout_logger.setLevel(logging.WARNING)
        layout_messages.clear()
        result["public_classic_debug_disabled"] = observe(render_logged_classic)
        result["public_classic_disabled_messages"] = list(layout_messages)
        # Full drawers share the same public application layout logger, including
        # the Classic preparation retained by Modern and grid-only documents.
        fail_layout = False
        layout_logger.setLevel(logging.DEBUG)
        for dual in (False, True):
            for style in ("classic", "modern"):
                full_drawer = d.ChartDrawer(chart(dual), style=style)
                for setting in full_drawer.planets_settings:
                    if setting["name"] == "Sun":
                        setting["label"] = "Solar λ <&>"
                for variant, method in (
                    ("full", "generate_svg_string"),
                    ("wheel", "generate_wheel_only_svg_string"),
                    ("grid", "generate_aspect_grid_only_svg_string"),
                ):
                    layout_messages.clear()
                    key = f"full_drawer_debug_{dual}_{style}_{variant}"
                    result[key] = observe(lambda method=method:
                        getattr(full_drawer, method)(minify=False))
                    result[key + "_messages"] = list(layout_messages)
        class LoggedExtension(d.NatalChartRenderer):
            def setup_aspects(self, template_dict):
                super().setup_aspects(template_dict)
        layout_messages.clear()
        with patch.dict(d.CHART_RENDERERS, Natal=LoggedExtension):
            result["full_drawer_debug_extension"] = observe(lambda:
                d.ChartDrawer(chart(), style="classic").generate_svg_string())
        result["full_drawer_debug_extension_messages"] = list(layout_messages)
        fail_layout = True
        for style in ("classic", "modern"):
            full_drawer = d.ChartDrawer(chart(), style=style)
            layout_messages.clear()
            def full_logging_failure_identity():
                try:
                    full_drawer.generate_svg_string()
                except RuntimeError as actual:
                    return [actual is layout_error, str(actual)]
                return [False, "full-drawer logging failure was not propagated"]
            result["full_drawer_debug_error_" + style] = observe(full_logging_failure_identity)
        layout_logger.setLevel(logging.WARNING)
        layout_messages.clear()
        result["full_drawer_debug_disabled"] = observe(lambda:
            d.ChartDrawer(chart(), style="classic").generate_svg_string())
        result["full_drawer_disabled_messages"] = list(layout_messages)
    finally:
        layout_logger.removeHandler(layout_handler)
        layout_logger.setLevel(old_layout_level)
    result["public_classic_missing_secondary"] = observe(lambda:
        draw_planets.draw_planets(240, manual_points, point_settings, 80,
            120.0, 300.0, "Transit"))
    # Direct public helpers use manually supplied geometry and display rows.
    # These cases do not construct subjects through an ephemeris backend.
    from kerykeion.schemas import models as m
    from kerykeion.schemas.settings_models import KerykeionLanguageCelestialPointModel
    from kerykeion.settings.translation_strings import LANGUAGE_SETTINGS
    language = KerykeionLanguageCelestialPointModel(**LANGUAGE_SETTINGS["EN"]["celestial_points"])
    for radius in (240, 240.0):
        result["utility_circles_" + repr(radius)] = observe(lambda radius=radius: [
            utils.draw_background_circle(radius, "#123456", "none"),
            utils.draw_first_circle(radius, "#123456", "Natal", 0),
            utils.draw_second_circle(radius, "#123456", "none", "Natal", 36),
            utils.draw_third_circle(radius, "#123456", "none", "Natal", 120),
            utils.draw_first_circle(radius, "#123456", "Transit"),
            utils.draw_second_circle(radius, "#123456", "none", "Transit"),
            utils.draw_transit_ring(radius, "#ffffff", "#123456"),
            utils.draw_zodiac_slice(0, "Natal", 300.0, 0, radius, "fill:none", "Ari"),
        ])
    result["utility_circle_missing_first"] = observe(lambda: utils.draw_first_circle(240, "red", "Natal"))
    result["utility_circle_missing_second"] = observe(lambda: utils.draw_second_circle(240, "red", "none", "Natal"))
    result["utility_degree_rings"] = observe(lambda: [
        utils.draw_transit_ring_degree_steps(240.0, 300.0),
        utils.draw_degree_ring(240.0, 0.0, 300.0, "#123456"),
    ])
    result["utility_tick_one_step_offsets"] = observe(lambda: [
        fragment
        for seventh in (-721.25, 360.0, 721.25)
        for fragment in (utils.draw_degree_ring(240.0, 36.5, seventh, "#123456"),
            utils.draw_transit_ring_degree_steps(240.0, seventh))])
    result["utility_zodiac_numeric_kinds"] = observe(lambda: [
        utils.draw_zodiac_slice(inset, kind, -0.75, 11, radius, "fill:none", "Pis")
        for radius in (240, 240.0)
        for inset in (0, 36.5)
        for kind in ("Natal", "Transit")])
    for max_length in (35, 0, -2):
        result["utility_location_" + str(max_length)] = observe(lambda max_length=max_length:
            utils.format_location_string("Manual <city>, Extended region, Country", max_length))
    result["utility_datetime"] = observe(lambda:
        utils.format_datetime_with_timezone("2000-01-01T12:34:56+01:30"))
    for text in ("invalid", "2023-02-30", "2024-01-01T24:00", "-bad", "0000-03-22"):
        result["utility_datetime_" + text] = observe(
            lambda text=text: utils.format_datetime_with_timezone(text))
    for dec in ("12.25", "bad", None):
        result["utility_degree_" + repr(dec)] = observe(
            lambda dec=dec: utils.convert_decimal_to_degree_string(dec))
    result["utility_width"] = observe(lambda: [
        utils.planet_grid_column_width(["Sun", "Nordknoten (T)"], True, 12.5),
        utils.abbreviate_point_name("Nordknoten (T)"),
    ])
    result["utility_decoded_names"] = observe(lambda: [
        utils.get_decoded_kerykeion_celestial_point_name("Sun", language),
        utils.get_decoded_kerykeion_celestial_point_name("Sun_Moon_Midpoint", language),
    ])
    result["utility_oob"] = observe(lambda: [utils.out_of_bounds_badge_svg(point, "#123456")
        for point in [manual.sun, manual.moon.model_copy(update={"is_out_of_bounds": True})]])
    for helper in (utils.draw_main_house_grid, utils.draw_secondary_house_grid):
        result["utility_" + helper.__name__] = observe(lambda helper=helper:
            helper(manual_houses, "Cusp <&>", "#123456", -10, 20))
    for count in (0, 1, 9, 10, 24):
        houses = (manual_houses * 2)[:count]
        result["public_house_table_count_" + str(count)] = observe(
            lambda houses=houses: [helper(houses, "Cusp λ <&> (", "#123456", -35, 7)
                for helper in (utils.draw_main_house_grid, utils.draw_secondary_house_grid)])
    for count in (0, 21, 41):
        points = [manual_points[index % len(manual_points)].model_copy(update={
            "name": "Long localized λ point (T)" if index % 2 else "Sun",
            "is_out_of_bounds": index % 3 == 0,
            "retrograde": index % 2 == 0,
        }) for index in range(count)]
        result["public_planet_table_columns_" + str(count)] = observe(
            lambda points=points: [helper("Points <&>", "Name λ <&>", points,
                kind, language, "#123456", -10, 20, True)
                for helper in (utils.draw_main_planet_grid, utils.draw_secondary_planet_grid)
                for kind in ("Natal", "Transit", "DualReturnChart")])
    for count in (0, 16, 17, 24, 25, 73):
        points = [manual_points[index % len(manual_points)].model_copy(update={
            "name": "Long λ_point_name" if index % 2 else "Sun",
            "gauquelin_sector": (1.25, 9.5, 18.5, 28.5, 5.5)[index % 5],
            "declination": (None, -0.0, -10.999999, 23.25)[index % 4],
            "is_out_of_bounds": index % 3 == 0,
            "retrograde": index % 2 == 0,
        }) for index in range(count)]
        result["public_gauquelin_table_density_" + str(count)] = observe(
            lambda points=points: [utils.draw_gauquelin_unified_grid(points,
                "#123456", -10, 20, labels, "#abcdef", True)
                for labels in (None, language)])
    for helper in (utils.draw_main_planet_grid, utils.draw_secondary_planet_grid):
        result["utility_" + helper.__name__] = observe(lambda helper=helper:
            helper("Points <&>", manual.name, manual_points, "Natal", language,
                "#123456", -10, 20, True))
    gauquelin_points = [manual.sun.model_copy(update={"gauquelin_sector": 1.25, "is_out_of_bounds": True}),
        manual.moon.model_copy(update={"gauquelin_sector": 5.5})]
    result["utility_gauquelin_default"] = observe(lambda: utils.draw_gauquelin_unified_grid(gauquelin_points))
    result["utility_gauquelin_supplied"] = observe(lambda:
        utils.draw_gauquelin_unified_grid(gauquelin_points, "#123456", -10, 20,
            language, "#abcdef", True))
    result["utility_house_sectors"] = observe(lambda:
        utils.draw_house_sectors(240, manual_houses, 0, 120, "Natal", horoscope_id="first",
            outer_r_offset=5, inner_r_offset=110, quantize_offsets_to_whole_degrees=False))
    result["utility_house_cusps"] = observe(lambda:
        utils.draw_houses_cusps_and_text_number(240.0, manual_houses, "gray", "red", "green",
            "blue", "black", 0.0, 120.0, "Transit", manual_houses, "orange"))
    for name, positions in (
        ("forward", [float(i * 30) for i in range(12)]),
        ("reverse", [float((-i * 30) % 360) for i in range(12)]),
        ("collapsed", [0.0, 0.0, 60.0, 90.0, 120.0, 150.0, 180.0, 210.0,
                       240.0, 270.0, 300.0, 330.0]),
        ("mixed", [0.0, 60.0, 30.0, 90.0, 120.0, 150.0, 180.0, 210.0,
                   240.0, 270.0, 300.0, 330.0]),
    ):
        houses = [house.model_copy(update={"abs_pos": value, "position": value % 30.0})
            for house, value in zip(manual_houses, positions)]
        result["public_house_wheel_geometry_" + name] = observe(
            lambda houses=houses: [utils.draw_house_sectors(radius, houses, 0, 120,
                "Natal", horoscope_id="manual", quantize_offsets_to_whole_degrees=quantize)
                for radius in (240, 240.0) for quantize in (False, True)] + [
                utils.draw_houses_cusps_and_text_number(240.0, houses, "gray", "red",
                    "green", "blue", "black", 0.0, 120.0, kind, houses, "orange")
                for kind in ("Natal", "Transit", "Synastry")])
    result["public_gauquelin_radius_kinds"] = observe(lambda: [
        utils.draw_gauquelin_sector_hit_areas(radius, 0, inner, 300.0, cusps)
        for radius in (240, 240.0) for inner in (120, 120.0)
        for cusps in (None, [float((-i * 10) % 360) for i in range(36)])])
    row = m.PointInHouseModel(point_name="Sun", point_degree=10.0, point_sign="Cap",
        point_owner_name="First <&>", point_owner_house_number=6, point_owner_house_name="Sixth_House",
        projected_house_number=7, projected_house_name="Seventh_House", projected_house_owner_name="Second <&>")
    cusp = row.model_copy(update={"point_name": "First_House", "point_owner_house_number": 1,
        "point_owner_house_name": "First_House"})
    comparison = m.HouseComparisonModel(first_subject_name="First <&>", second_subject_name="Second <&>",
        first_points_in_second_houses=[row], second_points_in_first_houses=[row],
        first_cusps_in_second_houses=[cusp], second_cusps_in_first_houses=[cusp])
    for helper in (utils.draw_house_comparison_grid, utils.draw_single_house_comparison_grid):
        result["utility_" + helper.__name__] = observe(lambda helper=helper:
            helper(comparison, language, ["Sun"], points_owner_subject_number=2))
    for helper in (utils.draw_cusp_comparison_grid, utils.draw_single_cusp_comparison_grid):
        result["utility_" + helper.__name__] = observe(lambda helper=helper:
            helper(comparison, language, cusps_owner_subject_number=2))
        for label in ("Owner\x1cCusp", "\x1d\x1e\x1f", ""):
            result[f"utility_{helper.__name__}_{label!r}"] = observe(
                lambda helper=helper, label=label: helper(comparison, language, owner_cusp_label=label))
    grid_planets = [{"id": 0, "name": "Sun", "is_active": True},
        {"id": 1, "name": "Moon", "is_active": True, "glyph_id": "Moon"},
        {"id": 2, "name": "Mercury", "is_active": False}]
    grid_aspects = [{"p1": 0, "p2": 1, "aspect_degrees": 90}]
    named_aspects = [dict(grid_aspects[0], aspect="square"),
        {"p1": 0, "p2": 1, "aspect_degrees": 0, "aspect": "parallel"}]
    for helper in (utils.draw_aspect_grid, utils.draw_transit_aspect_grid):
        result["utility_" + helper.__name__] = observe(lambda helper=helper:
            helper("#123456", grid_planets, grid_aspects))
        result["utility_" + helper.__name__ + "_filtered"] = observe(lambda helper=helper:
            helper("#123456", grid_planets, named_aspects, aspects_settings=[{"name": "square"}]))
    full_aspect = dict(aspect_rows[0], p1_name="Sun", p1_owner="First", p2_owner="Second", p1=0, p2=1)
    def supplied_line():
        positions = [(1.0, 2.0, 90)]
        fragments = [utils.draw_aspect_line(240.0, 160.0, full_aspect, "red", 300.0,
            rendered_icon_positions=positions, icon_collision_threshold=4.0, show_aspect_movement=True)
            for _ in range(2)]
        return {"fragments": fragments, "positions": positions}
    result["utility_aspect_line"] = observe(supplied_line)
    for per_column, maximum in ((2, 1), (-1, -2)):
        result["utility_aspect_list_" + str(per_column)] = observe(lambda per_column=per_column, maximum=maximum:
            utils.draw_transit_aspect_list("Aspects <&>", [full_aspect] * 3, language,
                [{"name": "square", "degree": 90.0}], aspects_per_column=per_column,
                max_columns=maximum, chart_height=400.0, x_offset=-15, y_offset=30))
    duplicate_grid_planets = [
        {"id": 2**40 + 17, "name": "Sun", "is_active": True, "glyph_id": ""},
        {"id": -7, "name": "Moon", "is_active": True, "glyph_id": "CustomMoon"},
        {"id": 2**40 + 17, "name": "Sun", "is_active": True, "glyph_id": "Sun"},
        {"id": 22, "name": "Mercury", "is_active": False},
    ]
    duplicate_grid_aspects = [
        {"p1": -7, "p2": 2**40 + 17, "aspect_degrees": 90, "aspect": "square"},
        {"p1": 2**40 + 17, "p2": -7, "aspect_degrees": 180, "aspect": "opposition"},
        {"p1": -7, "p2": 2**40 + 17, "aspect_degrees": 0, "aspect": "parallel"},
        {"p1": -7, "p2": 2**40 + 17, "aspect_degrees": 90, "aspect": "square"},
    ]
    for helper in (utils.draw_aspect_grid, utils.draw_transit_aspect_grid):
        for selected in (None, [{"name": "square"}], []):
            result["utility_grid_duplicates_" + helper.__name__ + str(selected)] = observe(
                lambda helper=helper, selected=selected: helper("#123456", duplicate_grid_planets,
                    duplicate_grid_aspects, aspects_settings=selected))
    # IDs are lookup keys, not coordinates. Truncation would merge both active
    # endpoints and the unrelated third endpoint into the same grid cell.
    large = 1 << 16000
    wide_planets = [dict(grid_planets[0], id=large), dict(grid_planets[1], id=-large)]
    wide_aspects = [
        {"p1": large, "p2": -large, "aspect_degrees": 90},
        {"p1": -large, "p2": large, "aspect_degrees": 60},
        {"p1": large, "p2": 0, "aspect_degrees": 120},
    ]
    for helper in (utils.draw_aspect_grid, utils.draw_transit_aspect_grid):
        result["utility_grid_wide_ids_" + helper.__name__] = observe(
            lambda helper=helper: helper("#123456", wide_planets, wide_aspects))
    result["utility_grid_signed_size"] = observe(lambda: [
        utils.draw_transit_aspect_grid("#123456", duplicate_grid_planets,
            duplicate_grid_aspects, x_indent=-8, y_indent=0, box_size=size)
        for size in (0, -7)])
    def supplied_conjunctions():
        positions = [(1.0, 2.0, 90)]
        conjunction = dict(full_aspect, aspect="conjunction", aspect_degrees=0,
            p1_abs_pos=359.75, p2_abs_pos=0.25, orbit=0.5)
        fragments = [utils.draw_aspect_line(240.0, 160.0, conjunction, "red", -0.75,
            rendered_icon_positions=positions, icon_collision_threshold=16.0,
            show_aspect_movement=True) for _ in range(2)]
        fragments.append(utils.draw_aspect_line(240.0, 160.0, full_aspect, "blue", -0.75,
            show_aspect_icon=False, rendered_icon_positions=positions))
        return {"fragments": fragments, "positions": positions}
    result["utility_aspect_conjunction_collision"] = observe(supplied_conjunctions)
    result["utility_aspect_list_first_degree"] = observe(lambda: [
        utils.draw_transit_aspect_list("Aspects <&>", [dict(full_aspect, orbit=-0.1)] * 3,
            language, settings, aspects_per_column=2, max_columns=1)
        for settings in ([{"name": "square", "degree": None}, {"name": "square", "degree": 90}],
            [{"name": "square", "degree": 90.0}], [{"name": "square", "degree": False}],
            [{"name": "square", "degree": ""}], [])])
    result["utility_aspect_list_tall_columns"] = observe(lambda: [
        utils.draw_transit_aspect_list("Aspects <&>", [full_aspect] * 25, language,
            [{"name": "square", "degree": 90}], aspects_per_column=2, max_columns=1,
            column_width=-70, line_height=line, chart_height=height, x_offset=-3, y_offset=y)
        for line, height, y in ((14, 800.5, 273), (-14, 400.0, 30), (14, None, 273))])
    result["utility_aspect_list_empty_zero_stride"] = observe(lambda:
        utils.draw_transit_aspect_list("Aspects", [], language, [], line_height=0))
    for labels in ([{"Sun": "Sun", "Moon": "Moon"}], ({"Sun": "Sun"},), {}):
        key = "utility_aspect_list_labels_" + type(labels).__name__
        result[key] = observe(lambda labels=labels:
            utils.draw_transit_aspect_list("Aspects", [full_aspect], labels, []))
        result[key + "_zero_stride"] = observe(lambda labels=labels:
            utils.draw_transit_aspect_list("Aspects", [], labels, [], line_height=0))
    second_manual = manual.model_copy(update={"sun": manual.sun.model_copy(update={"element": "Fire", "quality": "Mutable"})})
    for method in ("weighted", "pure_count"):
        for helper in (utils.calculate_element_points, utils.calculate_quality_points):
            result["utility_" + helper.__name__ + "_" + method] = observe(lambda helper=helper, method=method:
                list(helper([], manual.active_points, manual, method=method,
                    custom_weights={"Sun": 3.0, "moon": 0.5}).items()))
        for helper in (utils.calculate_synastry_element_points, utils.calculate_synastry_quality_points):
            for percentages in (False, True):
                result["utility_" + helper.__name__ + "_" + method + str(percentages)] = observe(
                    lambda helper=helper, method=method, percentages=percentages:
                    list(helper([], manual.active_points, manual, second_manual, method=method,
                        custom_weights={"Sun": 3.0}, as_percentages=percentages).items()))
    for dual in (False, True):
        for style in ("classic", "modern"):
            data = chart(dual)
            renderer = d.ChartDrawer(data, style=style, custom_title="Manual <Title> & Co")
            fields = (
                "first_obj",
                "second_obj",
                "chart_type",
                "theme",
                "double_chart_aspect_grid_type",
                "chart_language",
                "active_points",
                "active_aspects",
                "transparent_background",
                "external_view",
                "show_house_position_comparison",
                "custom_title",
                "fire",
                "earth",
                "air",
                "water",
                "cardinal",
                "fixed",
                "mutable",
                "first_circle_radius",
                "second_circle_radius",
                "third_circle_radius",
                "width",
                "language_settings",
                "chart_colors_settings",
                "planets_settings",
                "aspects_settings",
                "available_planets_setting",
                "all_available_planets_setting",
                "available_kerykeion_celestial_points",
                "second_subject_celestial_points",
                "height",
                "location",
                "geolat",
                "geolon",
                "template",
            )
            # Private eager allocation is not API; check the same public factory on both sides.
            public_renderer = d.get_chart_renderer(renderer.chart_type, renderer)
            result[f"public_instance_owners_{dual}_{style}"] = {
                "renderer": type(public_renderer).__name__,
                "renderer_drawer": public_renderer.drawer is renderer,
                "builder_drawer": d.InfoSectionBuilder(renderer).drawer is renderer,
            }
            result[f"selected_models_{dual}_{style}"] = {
                "first_sun": renderer.available_kerykeion_celestial_points[0] is data.first_subject.sun if dual else renderer.available_kerykeion_celestial_points[0] is data.subject.sun,
                "second_sun": renderer.second_subject_celestial_points[0] is data.second_subject.sun if dual else renderer.second_subject_celestial_points == [],
            }
            result[f"public_attributes_{dual}_{style}"] = {
                name: observe(lambda name=name: getattr(renderer, name)) for name in fields
            }
            for variant, method in (("full", "generate_svg_string"), ("wheel", "generate_wheel_only_svg_string"),
                                    ("grid", "generate_aspect_grid_only_svg_string")):
                key = f"render_{dual}_{style}_{variant}"
                result[key] = observe(lambda method=method: getattr(renderer, method)(minify=True))
            result[f"language_{dual}_{style}"] = observe(
                lambda: d.ChartDrawer(data, style=style, chart_language="IT", transparent_background=True).generate_svg_string())
    for first_name, second_name in (("A" * 120, "B"), ("λ" * 90, "日本語" * 60)):
        data = chart(True)
        data = data.model_copy(update={
            "first_subject": data.first_subject.model_copy(update={"name": first_name}),
            "second_subject": data.second_subject.model_copy(update={"name": second_name}),
        })
        result["info_name_budget_" + first_name[:1]] = observe(lambda data=data:
            d.ChartDrawer(data, style="classic", show_diurnality=True).generate_svg_string(minify=False))
    # Public mutable models can change between calls. The selected point objects
    # are retained at construction, while subject metadata and house fields stay
    # live; replacing an input attribute is distinct from mutating its old point.
    for style in ("classic", "modern"):
        data = chart()
        renderer = d.ChartDrawer(data, style=style)
        original_sun = renderer.first_obj.sun
        mutation = {"before": observe(lambda: renderer.generate_svg_string())}
        renderer.first_obj.sun.abs_pos = 278.25
        renderer.first_obj.first_house.abs_pos = 121.0
        renderer.first_obj.name = "Renamed <Model> & Co"
        mutation["mutated"] = observe(lambda: renderer.generate_svg_string())
        replacement = original_sun.model_copy(update={"abs_pos": 281.0, "position": 11.0})
        renderer.first_obj.sun = replacement
        mutation["replaced"] = observe(lambda: renderer.generate_svg_string())
        mutation["public_owners"] = [
            renderer.available_kerykeion_celestial_points[0] is original_sun,
            renderer.first_obj.sun is replacement,
        ]
        result["between_render_mutation_" + style] = mutation
    for kind in ("Transit", "Progression", "Composite", "SingleReturnChart", "DualReturnChart"):
        for style in ("classic", "modern"):
            result[f"kind_{kind}_{style}"] = observe(
                lambda kind=kind, style=style: d.ChartDrawer(chart_kind(kind), style=style).generate_svg_string(minify=True))
    # The composite renderer consumes its real parents and current common
    # fields at each entry. Replacing chart_data.subject does not replace the
    # drawer's original first_obj, while a new drawer uses the replacement.
    for style in ("classic", "modern"):
        data = chart_kind("Composite")
        composite = data.subject
        first, second = composite.first_subject, composite.second_subject
        renderer = d.ChartDrawer(data, style=style)
        before = normalize(data)
        frames = {"before": observe(lambda: renderer.generate_svg_string(minify=False))}
        frames["input_unchanged"] = before == normalize(data)
        composite.name = "Composite changed <&>"
        first.name = "Parent changed λ <&>"
        first.city = "First changed city"
        first.lat, first.lng = -33.9, 151.2
        first.iso_formatted_local_datetime = "2001-02-03T04:05:00+01:00"
        composite.second_subject = subject("Replacement parent <&>")
        composite.second_subject.city = "Second changed city"
        composite.sun.abs_pos = 278.25
        composite.first_house.abs_pos = 121.0
        frames["mutated"] = observe(lambda: renderer.generate_svg_string(minify=False))
        data.subject = chart_kind("Composite").subject
        frames["replaced_chart_slot"] = observe(lambda: renderer.generate_svg_string(minify=False))
        frames["new_drawer"] = observe(lambda: d.ChartDrawer(data, style=style).generate_svg_string(minify=False))
        frames["public_owners"] = [renderer.first_obj is composite,
                                    renderer.first_obj.first_subject is first,
                                    renderer.first_obj.second_subject is second,
                                    data.subject is renderer.first_obj]
        frames["field_sets"] = [sorted(value.model_fields_set)
                                for value in (composite, first, composite.second_subject)]
        result["composite_between_render_mutation_" + style] = frames

        events = []

        class CompositeExtension(d.CompositeChartRenderer):
            def setup_info_sections(self, template_dict):
                owner = self.drawer.first_obj
                events.append([owner.name, owner.first_subject.name,
                               owner.second_subject.name, owner.first_subject.lat,
                               owner.second_subject.iso_formatted_local_datetime])
                super().setup_info_sections(template_dict)

        with patch.dict(d.CHART_RENDERERS, Composite=CompositeExtension):
            extension_data = chart_kind("Composite")
            extension_drawer = d.ChartDrawer(extension_data, style=style)
            extension_first = extension_data.subject.first_subject
            extension_first.name = "Extension parent changed <&>"
            extension_first.lng = -74.0
            extension_data.subject.second_subject.name = "Extension second λ"
            extended = observe(lambda: extension_drawer.generate_svg_string(minify=False))
        result["composite_renderer_extension_" + style] = {"render": extended, "events": events}
    for name, update in (("sidereal", {"zodiac_type": "Sidereal", "sidereal_mode": "LAHIRI"}),
                         ("bce", {"year": -44}), ("polar", {"lat": 80.0})):
        data = chart().model_copy(update={"subject": subject().model_copy(update=update)})
        result[name] = observe(lambda data=data: d.ChartDrawer(data).generate_svg_string(minify=True))
    result["modern_external_view_warning"] = observe(lambda: d.ChartDrawer(chart(), style="modern", external_view=True).generate_svg_string(minify=True))
    classic_options = d.ChartDrawer(chart(), style="modern", external_view=True,
                                    show_degree_indicators=False, show_aspect_icons=False)
    result["modern_classic_options_first"] = observe(lambda: classic_options.generate_svg_string(minify=True))
    result["modern_classic_options_reused"] = observe(lambda: classic_options.generate_wheel_only_svg_string(minify=True))
    callback_drawer = d.ChartDrawer(chart(), style="modern", external_view=True,
                                     show_degree_indicators=False, show_aspect_icons=False)
    warning_error = RuntimeError("drawer warning callback failed")

    class RejectFirstWarning(logging.Handler):
        def emit(self, record):
            raise warning_error

    def reject_warning():
        logger = logging.getLogger("kerykeion.charts.drawer")
        handler = RejectFirstWarning()
        logger.addHandler(handler)
        try:
            callback_drawer.generate_svg_string(minify=True)
        except RuntimeError as error:
            return error is warning_error
        finally:
            logger.removeHandler(handler)
        return False

    result["modern_classic_options_failed_logger"] = observe(reject_warning)
    result["modern_classic_options_after_failed_logger"] = observe(
        lambda: callback_drawer.generate_svg_string(minify=True))
    for option in ({"style": "unknown"}, {"theme": "unknown"}, {"glyph_size": "huge"}, {"chart_language": "XX"}):
        result["invalid_" + next(iter(option))] = observe(lambda option=option: d.ChartDrawer(chart(), **option))
    result["invalid_model"] = observe(lambda: d.ChartDrawer(object()))

    themed = d.ChartDrawer(chart(), style="classic")

    def change_theme(theme):
        loggers = []

        class NoticeOrigins(logging.Handler):
            def emit(self, record):
                if record.levelno >= logging.WARNING:
                    loggers.append(record.name)

        root = logging.getLogger()
        handler = NoticeOrigins()
        root.addHandler(handler)
        try:
            returned = themed.set_up_theme(theme)
            full = themed.generate_svg_string(minify=True)
            flattened = themed.generate_svg_string(minify=True, remove_css_variables=True)
            return returned, themed.color_style_tag, full, flattened, loggers
        finally:
            root.removeHandler(handler)

    for theme in ("dark", "black-and-white", None, "classic"):
        result[f"theme_update_{theme}"] = observe(lambda theme=theme: change_theme(theme))

    with tempfile.TemporaryDirectory() as directory:
        renderer = d.ChartDrawer(chart(), style="classic")
        with suppress_save_notice():
            renderer.save_svg(directory, filename="manual", minify=True)
        result["saved_svg"] = (Path(directory) / "manual.svg").read_text()
        result["saved_template"] = observe(lambda: renderer.template)
        for name, method in (("wheel", "save_wheel_only_svg_file"), ("grid", "save_aspect_grid_only_svg_file")):
            with suppress_save_notice():
                getattr(renderer, method)(directory, filename=name, minify=True)
            result["saved_" + name] = (Path(directory) / (name + ".svg")).read_text()
    result["label_separation"] = observe(lambda: [utils.label_separation_degrees(12, 192), utils.label_separation_degrees(12, 0)])
    result["collapsed_wedges"] = observe(lambda: utils.separate_collapsed_wedges(
        [0.0, 0.0, 120.0, 240.0], [0.0, 120.0, 120.0, 120.0], [False] * 4, 1.0))
    result["gauquelin_divisions"] = observe(lambda: utils.draw_gauquelin_sectors(240, 20, 80, 300.0))
    result["gauquelin_hits"] = observe(lambda: utils.draw_gauquelin_sector_hit_areas(240, 20, 80, 300.0))
    for angle in (0.0, 360.0, -1.0, 359.999):
        result[f"sum_{angle}"] = observe(lambda angle=angle: utils.degree_sum(angle, 2))
        result[f"difference_{angle}"] = observe(lambda angle=angle: utils.degree_difference(angle, 1))
        result[f"phase_{angle}"] = observe(lambda angle=angle: utils.calculate_moon_phase_chart_params(angle))
    result["public_moon_disc_boundaries"] = observe(lambda: [
        [utils.calculate_moon_phase_chart_params(angle),
         utils.make_lunar_phase(angle, -66.0), utils.make_lunar_phase(angle, 66.0)]
        for angle in (0.0, 0.05, 90.0, 120.0, 179.9, 180.0, 180.1,
                      240.0, 270.0, 359.95, -45.0, 1170.0)])
    result["public_grid_label_markers"] = observe(lambda: [
        utils.abbreviate_point_name(name, budget, 12.5)
        for name in ("", "Nordknoten (T)  ", "Long λ name (AB)", "日本語 (M)",
                     "nested (a(b))", "name (abcd)")
        for budget in (56.0, 12.0, -1.0)])
    result["hours"] = observe(lambda: utils.hms_to_decimal_hours(-4, 30, 45))
    result["duration"] = observe(lambda: utils.timedelta_to_decimal_hours(datetime.timedelta(seconds=-3601)))
    result["duration_none"] = observe(lambda: utils.timedelta_to_decimal_hours(None))
    result["coordinates"] = observe(lambda: [utils.convert_latitude_coordinate_to_string(-41.9, "N", "S"),
                                             utils.convert_longitude_coordinate_to_string(12.5, "E", "W")])
    result["wheel"] = observe(lambda: [utils.wheel_x(3, 100, 0), utils.wheel_y(3, 100, 0)])
    for text in ("", "Sun", "λ名", "नमस्ते", "A & B", "☉☽", "𐀀"):
        result["text_width_" + text] = observe(lambda text=text: [
            glyph_metrics.estimate_text_width(text),
            glyph_metrics.estimate_text_width(text, 12.5),
        ])
    result["isotonic"] = observe(lambda: spreading.isotonic_non_decreasing([3, 1, 2, 2]))
    result["spread_seam"] = observe(lambda: spreading.spread_around_wheel([359.0, 0.0, 1.0], 3.0))
    result["spread_empty"] = observe(lambda: spreading.spread_around_wheel([], 3.0))
    result["isotonic_negative"] = observe(lambda: spreading.isotonic_non_decreasing([-3.0, -5.0, 0.0, -2.0]))
    for key, angles, separation, extents in (
        ("negative", [350.0, -1.0, 1.0, 170.0], -2.0, [-2.0, 3.0, -1.0, 0.5]),
        ("empty_nonpositive", [-360.0, 361.0], 0.0, []),
        ("short", [359.0, 0.0, 1.0], 3.0, [0.5]),
        ("oversubscribed", [30.0, 10.0, 20.0], 4.0, [90.0, 89.0, 1.0]),
        ("ties", [360.0, 0.0, -360.0, 180.0], 4.0, None),
    ):
        result["spread_" + key] = observe(lambda angles=angles, separation=separation, extents=extents:
            spreading.spread_around_wheel(angles, separation, extents))
    result["text_fit"] = observe(lambda: d.truncate_to_width("Manual relationship score", d.info_row_clear_width(0)))
    result["motion_marker"] = observe(lambda: draw_modern.motion_marker(subject().sun, show_motion_state=True))
    svg = d.ChartDrawer(chart(), style="classic").generate_svg_string()
    result["parsed_points"] = observe(lambda: normalize([vars(value) for value in svg_metadata.parse_chart_points(svg)]))
    result["parsed_indicators"] = observe(lambda: normalize([vars(value) for value in svg_metadata.parse_indicators(svg)]))
    result["svg_escape_alias"] = observe(lambda: svg_metadata.escape_svg_text("Name <&>"))
    result["point_state"] = observe(lambda: svg_metadata.point_state_attributes(subject().sun))
    for speed in (0.0, -0.0, 0.000001, 0.00001, 0.0001, 1.2345678):
        result["point_state_speed_" + repr(speed)] = observe(lambda speed=speed:
            svg_metadata.point_state_attributes(subject().sun.model_copy(update={"speed": speed})))
    events = []

    class Extension(d.NatalChartRenderer):
        def render(self, template_dict, *, include_classic_wheel=True):
            events.append({
                "initial_fragments": {name: name in template_dict for name in (
                    "makeZodiac", "makeHouseSectors", "makeGauquelinSectors",
                    "makeAspects", "first_circle", "top_left_0", "bottom_left_0",
                    "makeMainPlanetGrid", "makeHouseComparisonGrid",
                )},
                "initial_pixels": [template_dict["chart_width"] + 0,
                                   template_dict["chart_height"] + 0,
                                   template_dict["title_translate_y"] + 0],
            })
            super().render(template_dict, include_classic_wheel=include_classic_wheel)

        def setup_aspects(self, template_dict):
            events.append("aspects")
            super().setup_aspects(template_dict)

    with patch.dict(d.CHART_RENDERERS, Natal=Extension):
        extension_svg = d.ChartDrawer(chart(), style="classic").generate_svg_string()
    result["renderer_extension"] = {"svg": extension_svg, "calls": events}
    # Renderer extensions can supply real images. Both processes serve the
    # same synthetic bytes locally; no external network or astronomy is used.
    class ImageHandler(BaseHTTPRequestHandler):
        def do_GET(self):
            requests.append(self.path)
            self.send_response(200)
            self.send_header("Content-Length", str(len(image)))
            self.end_headers()
            self.wfile.write(image)

        def log_message(self, *args):
            pass

    image = b"owned-raster"
    requests = []
    server = ThreadingHTTPServer(("127.0.0.1", 0), ImageHandler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "owned.png"
            path.write_bytes(image)

            class ImageRenderer(d.NatalChartRenderer):
                def setup_circles(self, template_dict):
                    super().setup_circles(template_dict)
                    template_dict["background_circle"] += (
                        f'<image xlink:href="{path.as_uri()}" width="1" height="1"/>'
                        f'<image xlink:href="http://127.0.0.1:{server.server_port}/owned.png" '
                        'width="1" height="1"/>'
                    )

            with patch.dict(d.CHART_RENDERERS, Natal=ImageRenderer):
                image_svg = d.ChartDrawer(chart(), style="classic").generate_svg_string(minify=True)
            if image_svg.count("data:image/png;base64,b3duZWQtcmFzdGVy") != 2:
                raise AssertionError("default renderer optimization did not embed both images")
            result["renderer_image_extension"] = {"svg": image_svg, "requests": requests}
    finally:
        server.shutdown()
        server.server_close()
        thread.join()
    return result


def distribution_snapshot():
    from kerykeion.charts import utils

    first = subject()
    star = first.sun.model_copy(update={"name": " Spica-Test ", "sign_num": 1})
    second = first.model_copy(update={"fixed_stars": [star]})
    names = ["SUN", "Moon", "Sun", "Missing"]
    weights = (
        MappingProxyType({"SUN": 2.5, "spica_test": 5.0, "__DEFAULT__": 3.0}),
        {"SUN": 2.5, "sun": 4.5},
        {"sun": 4.5, "SUN": 2.5},
        None,
        {},
        {"__default__": 0.0, "sun": -0.0, "moon": 0.0, "spica_test": 0.0},
        {"sun": -2.0, "moon": 2.0},
        {"sun": float("nan")},
        {"sun": float("inf")},
    )
    results = {}
    for single, synastry in (
        (utils.calculate_element_points, utils.calculate_synastry_element_points),
        (utils.calculate_quality_points, utils.calculate_synastry_quality_points),
    ):
        for method in ("weighted", "pure_count", "unknown", None):
            for index, mapping in enumerate(weights):
                options = dict(method=method, custom_weights=mapping, include_fixed_stars=True)
                totals = single([], names, second, **options)
                results[f"{single.__name__}:{method}:{index}"] = [
                    (key, value.hex()) for key, value in totals.items()
                ]
                for percentages in (False, True):
                    totals = synastry([], names, first, second, as_percentages=percentages, **options)
                    results[f"{synastry.__name__}:{method}:{index}:{percentages}"] = [
                        (key, value.hex()) for key, value in totals.items()
                    ]
    return results


def mutable_distribution_snapshot():
    from kerykeion.charts import utils

    first = subject()
    second = first.model_copy(deep=True)
    second.sun.sign_num = 12
    second.moon.sign_num = -1
    second.fixed_stars = [
        first.sun.model_copy(update={"name": "Spica", "sign_num": 1}),
        first.sun.model_copy(update={"name": "Regulus", "sign_num": 10**30}),
    ]
    names = ["Sun", "Moon", "Second_House", "Missing"]
    results = {}
    for single, synastry in (
        (utils.calculate_element_points, utils.calculate_synastry_element_points),
        (utils.calculate_quality_points, utils.calculate_synastry_quality_points),
    ):
        for phase, changes in (
            ("default", {}),
            ("changed", {"sun": 7.0, "spica": 2.5}),
            ("removed", None),
        ):
            with patch.dict(utils.DEFAULT_WEIGHTED_POINT_WEIGHTS, changes or {}):
                if changes is None:
                    del utils.DEFAULT_WEIGHTED_POINT_WEIGHTS["sun"]
                    del utils.DEFAULT_WEIGHTED_POINT_WEIGHTS["spica"]
                for options in ({}, {"method": "pure_count"}, {"custom_weights": {"SUN": 4.0}}):
                    for helper, args in ((single, [second]), (synastry, [first, second])):
                        totals = helper([], names, *args, include_fixed_stars=True, **options)
                        results[f"{helper.__name__}:{phase}:{options}"] = [
                            (key, value.hex()) for key, value in totals.items()
                        ]
    return results


class S1ChartsTests(unittest.TestCase):
    def test_classic_planets_accept_settings_models_without_optional_glyph(self):
        from kerykeion.charts.draw_planets import draw_planets
        from kerykeion.schemas.settings_models import KerykeionSettingsCelestialPointModel

        sun = subject().sun
        row = dict(id=0, name="Sun", color="#123456", element_points=3, label="Sun", is_active=True)
        model = KerykeionSettingsCelestialPointModel(**row)

        def render(setting):
            return draw_planets(240, [sun], [setting], 80, 120.0, 300.0, "Natal")

        expected = render(row)
        self.assertIn("#Sun", expected)
        self.assertEqual(render(model), expected)
        self.assertIn("#FixedStar", render(dict(row, glyph_id="FixedStar")))

    def test_modern_parts_skip_disabled_ink_before_validating_endpoints(self):
        from kerykeion.charts.draw_modern import draw_modern_dual_horoscope, draw_modern_horoscope

        manual = subject()
        houses = [getattr(manual, name.lower()) for name in manual.houses_names_list]

        def single(rows, settings):
            return draw_modern_horoscope(
                [], houses, rows, 180.0, [], settings, show_zodiac_background_ring=False
            )

        def dual(rows, settings):
            return draw_modern_dual_horoscope(
                [], houses, [], rows, 180.0, [], settings, chart_type="Synastry",
                show_zodiac_background_ring=False,
            )

        unnamed = {"p1_abs_pos": "1.0", "p2_abs_pos": 0.0}
        invalid = (
            {"aspect": "trine", "p1_abs_pos": "1.0", "p2_abs_pos": 0.0},
            {"aspect": "trine", "p1_abs_pos": 1.0, "p2_abs_pos": None},
            unnamed,
        )
        for render in (single, dual):
            for settings in ([], [{"name": "trine", "color": None}],
                             [{"name": "trine", "color": ""}]):
                expected = render([], settings)
                for aspect in invalid:
                    with self.subTest(renderer=render.__name__, settings=settings, aspect=aspect):
                        self.assertEqual(render([aspect], settings), expected)
            for settings in ([{"name": "trine"}], [{"name": "trine", "color": "#123456"}]):
                enabled = {"aspect": "trine", "p1_abs_pos": 1.0, "p2_abs_pos": 0.0}
                with self.subTest(renderer=render.__name__, settings=settings):
                    self.assertEqual(render([unnamed], settings), render([], settings))
                    self.assertIn('<g kr:node="Aspect" ', render([enabled], settings))

    def test_public_charts_match_source(self):
        differential(self, Path(__file__))

    def test_public_distribution_mappings_and_methods_match_source(self):
        differential(self, Path(__file__), snapshot="--distribution-snapshot")

    def test_public_distribution_reads_live_points_and_defaults(self):
        differential(self, Path(__file__), snapshot="--mutable-distribution-snapshot")


if __name__ == "__main__":
    if "--mutable-distribution-snapshot" in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        print(json.dumps(mutable_distribution_snapshot()))
    elif "--distribution-snapshot" in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        print(json.dumps(distribution_snapshot()))
    elif "--snapshot" in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        print(json.dumps(snapshot(), ensure_ascii=True))
    else:
        unittest.main()
