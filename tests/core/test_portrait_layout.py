"""Contracts for the opt-in native portrait renderer (no browser dependency)."""

from collections import Counter
from copy import deepcopy
from pathlib import Path
import re
import xml.etree.ElementTree as ET

import pytest

from kerykeion import ChartDataFactory, ChartDrawer
from kerykeion.charts.portrait import _bounds
from kerykeion.schemas import KerykeionException

KR = "{https://www.kerykeion.net/}"
SVG = "{http://www.w3.org/2000/svg}"


@pytest.fixture(scope="module")
def natal(johnny_depp):
    return ChartDataFactory.create_natal_chart_data(johnny_depp)


@pytest.fixture(scope="module")
def dual(johnny_depp, john_lennon):
    return ChartDataFactory.create_synastry_chart_data(johnny_depp, john_lennon)


def texts(root):
    return Counter(
        " ".join("".join(e.itertext()).split()) for e in root.iter(f"{SVG}text") if "".join(e.itertext()).strip()
    )


def wheel(root):
    return next(e for e in root.iter() if e.get(f"{KR}node") == "Full_Wheel")


def canonical(element):
    return (
        element.tag,
        sorted((k, v) for k, v in element.attrib.items() if k not in {f"{KR}cx", f"{KR}cy"}),
        (element.text or "").strip(),
        [canonical(e) for e in element],
    )


@pytest.mark.parametrize("style", ["classic", "modern"])
@pytest.mark.parametrize("theme", ["classic", "dark", "black-and-white", None])
def test_complete_data_and_geometry_are_preserved(natal, style, theme):
    drawer = ChartDrawer(natal, style=style, theme=theme)
    original = drawer.generate_svg_string()
    portrait = drawer.generate_svg_string(layout="portrait")
    a, b = ET.fromstring(original), ET.fromstring(portrait)
    assert texts(a) == texts(b)
    assert canonical(wheel(a)) == canonical(wheel(b))
    assert b.get("data-layout") == "portrait"
    assert drawer.generate_svg_string() == original
    assert drawer.generate_svg_string(layout="landscape") == original
    assert not b.findall(f".//{SVG}foreignObject")
    assert not b.findall(f".//{SVG}script")


@pytest.mark.parametrize("style", ["classic", "modern"])
@pytest.mark.parametrize("aspect_grid", ["list", "table"])
def test_dual_tables_center_and_comparisons_pair(dual, style, aspect_grid):
    drawer = ChartDrawer(
        dual,
        style=style,
        double_chart_aspect_grid_type=aspect_grid,
        show_house_position_comparison=True,
        show_cusp_position_comparison=True,
    )
    root = ET.fromstring(drawer.generate_svg_string(layout="portrait"))
    main = next(e for e in root if e.get(f"{KR}node") == "Main_Chart")
    blocks = [e for e in main if e.get("data-portrait-block")]
    names = [e.get("data-portrait-block") for e in blocks]
    assert names.count("comparison") == 4
    assert names[-1] == "lunar-info"
    assert names.index("aspects") < names.index("lunar-info")
    tables = [e for e in blocks if e.get("data-portrait-block") not in {"wheel", "lunar-info"}]
    assert all(_bounds(e).x >= 0 for e in tables)
    assert all(_bounds(e).x + _bounds(e).width <= 600.01 for e in tables)
    comparisons = [_bounds(e) for e in blocks if e.get("data-portrait-block") == "comparison"]
    for a, b in (comparisons[:2], comparisons[2:]):
        assert a.y == pytest.approx(b.y)
        assert a.x + a.width < b.x
        assert (a.x + b.x + b.width) / 2 == pytest.approx(300, abs=0.001)
    assert max(b.y + b.height for b in comparisons[:2]) < comparisons[2].y


def test_header_and_footer_order(natal):
    root = ET.fromstring(ChartDrawer(natal).generate_svg_string(layout="portrait"))
    blocks = {e.get("data-portrait-block"): e for e in root.iter() if e.get("data-portrait-block")}
    location = _bounds(blocks["location"])
    elements = _bounds(blocks["Elements_Percentages"])
    qualities = _bounds(blocks["Qualities_Percentages"])
    assert location.x == pytest.approx(elements.x, abs=0.001)
    assert location.y + location.height < elements.y
    assert elements.y == pytest.approx(qualities.y)
    assert elements.x + elements.width < qualities.x
    footer = deepcopy(blocks["lunar-info"])
    for parent in footer.iter():
        for child in list(parent):
            if child.get(f"{KR}node") == "Lunar_Phase":
                parent.remove(child)
    assert _bounds(footer).x == pytest.approx(elements.x, abs=0.001)
    position = lambda e: float(re.findall(r"[-\d.]+", e.get("transform"))[1])
    assert position(blocks["aspects"]) < position(blocks["lunar-info"])


def test_centers_follow_the_wheel_transform(natal):
    drawer = ChartDrawer(natal)
    a = ET.fromstring(drawer.generate_svg_string())
    b = ET.fromstring(drawer.generate_svg_string(layout="portrait"))
    outer = next(e for e in b.iter() if e.get("data-portrait-block") == "wheel")
    tx, ty, scale = map(float, re.findall(r"[-\d.]+", outer.get("transform")))
    old = [e for e in wheel(a).iter() if e.get(f"{KR}node") == "ChartPoint"]
    new = [e for e in wheel(b).iter() if e.get(f"{KR}node") == "ChartPoint"]
    assert old
    for p, q in zip(old, new):
        assert float(q.get(f"{KR}cx")) == pytest.approx(float(p.get(f"{KR}cx")) * scale + tx, abs=1e-4)
        assert float(q.get(f"{KR}cy")) == pytest.approx(float(p.get(f"{KR}cy")) * scale + ty, abs=1e-4)


@pytest.mark.parametrize("language", ["EN", "PT", "DE", "RU", "CN", "HI"])
def test_localization_and_portable_output(natal, language):
    drawer = ChartDrawer(natal, chart_language=language)
    original = ET.fromstring(drawer.generate_svg_string())
    root = ET.fromstring(drawer.generate_svg_string(layout="portrait", minify=True, remove_css_variables=True))
    assert texts(original) == texts(root)
    assert "var(--" not in ET.tostring(root, encoding="unicode")


def test_title_wrap_preserves_unbroken_tokens(natal):
    title = "W" * 90 + " 中文标题 " + "Ж" * 60
    drawer = ChartDrawer(natal)
    a = ET.fromstring(drawer.generate_svg_string(custom_title=title))
    b = ET.fromstring(drawer.generate_svg_string(custom_title=title, layout="portrait"))
    assert texts(a) == texts(b)


def test_save_and_invalid_layout(natal, tmp_path: Path):
    drawer = ChartDrawer(natal)
    drawer.save_svg(tmp_path, layout="portrait")
    assert len(list(tmp_path.glob("*Portrait.svg"))) == 1
    with pytest.raises(KerykeionException, match="layout"):
        drawer.generate_svg_string(layout="sideways")


def test_input_model_is_not_mutated(dual):
    before = deepcopy(dual.model_dump())
    ChartDrawer(dual).generate_svg_string(layout="portrait")
    assert dual.model_dump() == before


@pytest.mark.parametrize("style", ["classic", "modern"])
@pytest.mark.parametrize("kind", ["transit", "progression"])
def test_other_dual_renderers(johnny_depp, john_lennon, style, kind):
    factory = (
        ChartDataFactory.create_transit_chart_data
        if kind == "transit"
        else ChartDataFactory.create_progression_chart_data
    )
    data = factory(johnny_depp, john_lennon)
    drawer = ChartDrawer(data, style=style, show_cusp_position_comparison=True)
    original = ET.fromstring(drawer.generate_svg_string())
    portrait = ET.fromstring(drawer.generate_svg_string(layout="portrait"))
    assert texts(original) == texts(portrait)


@pytest.mark.parametrize(
    "options",
    [
        {"external_view": True, "style": "classic"},
        {"show_motion_state": True, "show_out_of_bounds": True, "show_aspect_movement": True},
        {"auto_size": False},
        {"transparent_background": True},
    ],
)
def test_optional_rendering_flags(natal, options):
    drawer = ChartDrawer(natal, **options)
    a = ET.fromstring(drawer.generate_svg_string())
    b = ET.fromstring(drawer.generate_svg_string(layout="portrait"))
    assert texts(a) == texts(b)
    assert canonical(wheel(a)) == canonical(wheel(b))


@pytest.mark.parametrize("style", ["classic", "modern"])
@pytest.mark.parametrize("minify", [False, True])
@pytest.mark.parametrize("portable", [False, True])
@pytest.mark.parametrize("near_point", ["O'Brien", "' onmouseover='alert(1)", "var(--missing)"])
def test_metadata_remains_literal_after_postprocessing(natal, style, minify, portable, near_point):
    data = natal.model_copy(deep=True)
    data.subject.sun.near_point = near_point
    svg = ChartDrawer(data, style=style).generate_svg_string(
        layout="portrait", minify=minify, remove_css_variables=portable
    )
    root = ET.fromstring(svg)
    sun = next(e for e in root.iter() if e.get(f"{KR}node") == "ChartPoint" and e.get(f"{KR}slug") == "Sun")
    assert sun.get(f"{KR}nearpoint") == near_point
    assert not any(name.lower().startswith("on") for e in root.iter() for name in e.attrib)
    assert not root.findall(f".//{SVG}script")


@pytest.mark.parametrize("minify", [False, True])
@pytest.mark.parametrize("portable", [False, True])
@pytest.mark.parametrize(
    "title",
    [
        "var(--missing)",
        "var(--kerykeion-chart-color-sun)",
        'Chart "var(--missing)" & <safe> (x)',
        "var(--missing, rgba(1, 2, 3, 0.5))",
    ],
)
def test_css_tokens_in_titles_stay_literal(natal, minify, portable, title):
    drawer = ChartDrawer(natal)
    svg = drawer.generate_svg_string(
        layout="portrait", custom_title=title, minify=minify, remove_css_variables=portable
    )
    root = ET.fromstring(svg)
    assert root.find(f"{SVG}title").text == title
    heading = next(e for e in root.iter() if e.get(f"{KR}node") == "Chart_Title")
    assert "".join(heading.itertext()) == title
