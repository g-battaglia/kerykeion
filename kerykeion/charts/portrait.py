"""Opt-in, browser-free composition of the chart's native SVG panels.

The horizontal renderer remains the source of the wheel and tables. Only their
outer transforms change; astronomical data and wheel geometry are untouched.
Text advances use the same conservative metrics as the existing info panel.
"""

from __future__ import annotations

import math
import re
import xml.etree.ElementTree as ET
from dataclasses import dataclass

from .glyph_metrics import estimate_text_width

SVG = "http://www.w3.org/2000/svg"
KR = "https://www.kerykeion.net/"
XLINK = "http://www.w3.org/1999/xlink"
ET.register_namespace("", SVG)
ET.register_namespace("kr", KR)
ET.register_namespace("xlink", XLINK)
_NUMBER = r"[-+]?(?:\d*\.\d+|\d+\.?\d*)(?:[eE][-+]?\d+)?"
_TRANSFORM = re.compile(r"(translate|scale|rotate|matrix)\s*\(([^)]*)\)")


def _node(e: ET.Element) -> str:
    return e.get(f"{{{KR}}}node", "")


@dataclass(frozen=True)
class Bounds:
    x: float
    y: float
    width: float
    height: float


def _transform(point: tuple[float, float], value: str) -> tuple[float, float]:
    x, y = point
    # SVG lists apply the rightmost transform first.
    for name, arguments in reversed(_TRANSFORM.findall(value)):
        n = [float(v) for v in re.findall(_NUMBER, arguments)]
        if name == "translate":
            x, y = x + n[0], y + (n[1] if len(n) > 1 else 0)
        elif name == "scale":
            x, y = x * n[0], y * (n[1] if len(n) > 1 else n[0])
        elif name == "matrix":
            a, b, c, d, tx, ty = n
            x, y = a * x + c * y + tx, b * x + d * y + ty
        else:
            angle = math.radians(n[0])
            cx, cy = (n[1], n[2]) if len(n) > 1 else (0, 0)
            px, py = x - cx, y - cy
            x, y = cx + px * math.cos(angle) - py * math.sin(angle), cy + px * math.sin(angle) + py * math.cos(angle)
    return x, y


def _bounds(element: ET.Element, font: float = 10) -> Bounds | None:
    """Conservative bounds for the renderer's table/text primitives.

    Wheel paths and the Moon icon have explicit frames and never enter this
    walker. A use is framed by its 24-unit symbol canvas (not the glyph ink).
    """
    kind = element.tag.rsplit("}", 1)[-1]
    if kind in {"defs", "style", "title", "desc"}:
        return None
    size = re.search(r"font-size\s*:\s*([\d.]+)", element.get("style", ""))
    font = float(size.group(1)) if size else float(element.get("font-size", font))
    number = lambda key, default=0: float(element.get(key, default))
    boxes: list[Bounds] = []
    if kind in {"text", "tspan"}:
        content = element.text or ""
        if content.strip():
            w = estimate_text_width(content, font)
            anchor = element.get("text-anchor", "start")
            offset = w if anchor == "end" else w / 2 if anchor == "middle" else 0
            boxes.append(Bounds(number("x") - offset - 1, number("y") - font * 1.15, w + 2, font * 1.5))
    elif kind in {"rect", "use"}:
        boxes.append(Bounds(number("x") - 1, number("y") - 1, number("width", 24) + 2, number("height", 24) + 2))
    elif kind == "line":
        x, y, x2, y2 = number("x1"), number("y1"), number("x2"), number("y2")
        boxes.append(Bounds(min(x, x2) - 1, min(y, y2) - 1, abs(x2 - x) + 2, abs(y2 - y) + 2))
    elif kind in {"circle", "ellipse"}:
        rx, ry = number("r", number("rx")), number("r", number("ry"))
        boxes.append(Bounds(number("cx") - rx - 1, number("cy") - ry - 1, rx * 2 + 2, ry * 2 + 2))
    elif kind == "path":
        raise ValueError("Unexpected path in a portrait table; supply an explicit frame")
    for child in element:
        b = _bounds(child, font)
        if b is not None:
            boxes.append(b)
    if not boxes:
        return None
    points = [
        _transform((x, y), element.get("transform", ""))
        for b in boxes
        for x in (b.x, b.x + b.width)
        for y in (b.y, b.y + b.height)
    ]
    xs, ys = [p[0] for p in points], [p[1] for p in points]
    return Bounds(min(xs), min(ys), max(xs) - min(xs), max(ys) - min(ys))


def _wrap(text: str, width: float, font: float) -> list[str]:
    # Split oversized tokens too: long names and languages without spaces must
    # not force the layout to shrink the whole information panel.
    lines: list[str] = []
    line = ""
    for word in text.split():
        candidate = f"{line} {word}" if line else word
        if line and estimate_text_width(candidate, font) > width:
            lines.append(line)
            line = ""
        if estimate_text_width(word, font) <= width:
            line = f"{line} {word}" if line else word
        else:
            for char in word:
                if line and estimate_text_width(line + char, font) > width:
                    lines.append(line)
                    line = ""
                line += char
    if line:
        lines.append(line)
    return lines


def _reflow(group: ET.Element, width: float, font: float = 20) -> None:
    group.attrib.pop("transform", None)
    y = font
    for text in list(group):
        if text.tag != f"{{{SVG}}}text":
            continue
        value = "".join(text.itertext()).strip()
        if not value:
            group.remove(text)
            continue
        lines = _wrap(value, width, font)
        text.text = None
        for child in list(text):
            text.remove(child)
        text.set("x", "0")
        text.set("y", str(y))
        style = re.sub(r"font-size\s*:[^;]+;?", "", text.get("style", ""))
        text.set("style", f"{style};font-size:{font}px")
        canonical, cursor = " ".join(value.split()), 0
        for i, line in enumerate(lines):
            span = ET.SubElement(text, f"{{{SVG}}}tspan", {"x": "0", "y": str(y + i * font * 1.35)})
            start = canonical.find(line, cursor)
            span.text = canonical[cursor:start] + line
            cursor = start + len(line)
        y += len(lines) * font * 1.35 + 4


def _serialize_protected(root: ET.Element) -> str:
    """Restore literal escaping consumed by the XML layout pass.

    The shared postprocessor swaps quote delimiters and its optional CSS
    inliner scans the whole string. Preserve apostrophes in attributes and
    defuse literal var(...) tokens in text/metadata, while leaving actual
    theme CSS and presentation attributes available to the inliner.
    """

    def attribute(match: re.Match[str]) -> str:
        name, value = match.groups()
        value = value.replace("'", "&apos;")
        if name.startswith(("kr:", "aria-")):
            value = value.replace("var(", "var&#40;")
        return f'{name}="{value}"'

    parts = []
    in_style = False
    for token in re.split(r"(<[^>]*>)", ET.tostring(root, encoding="unicode")):
        if token.startswith("<"):
            if re.match(r"</style\b", token):
                in_style = False
            elif re.match(r"<style\b", token) and not token.endswith("/>"):
                in_style = True
            token = re.sub(r'([\w:.-]+)="([^"]*)"', attribute, token)
        elif not in_style:
            token = token.replace('"', "&quot;").replace("'", "&apos;").replace("var(", "var&#40;")
        parts.append(token)
    return "".join(parts)


def compose_portrait(svg: str, *, wheel_bounds: Bounds, width: float = 600) -> str:
    """Lay out a full chart as one independent portrait SVG, without a browser."""
    root = ET.fromstring(svg)
    main = next(e for e in root if _node(e) == "Main_Chart")
    parts = {_node(e): e for e in main}
    for child in list(main):
        main.remove(child)
    pad, gap = 20.0, 24.0
    available = width - 2 * pad
    consumed: set[ET.Element] = set()

    def group(name: str) -> ET.Element:
        return ET.Element(f"{{{SVG}}}g", {f"{{{KR}}}node": name})

    def place(
        e: ET.Element,
        y: float,
        *,
        x: float | None = None,
        scale: float = 1,
        bounds: Bounds | None = None,
        name: str = "",
    ) -> tuple[float, float, float]:
        b = bounds or _bounds(e)
        consumed.add(e)
        if b is None:
            main.append(e)
            return 0, 0, 0
        if x is None:
            x = (width - b.width * scale) / 2
        tx, ty = x - b.x * scale, y - b.y * scale
        outer = group("Portrait_Block")
        outer.set("data-portrait-block", name or _node(e))
        outer.set("transform", f"translate({tx:.8f} {ty:.8f}) scale({scale:.8f})")
        outer.append(e)
        main.append(outer)
        return b.height * scale, tx, ty

    y = pad
    top = parts["Top_Left_Text"]
    title = next((e for e in top if _node(e) == "Chart_Title"), None)
    if title is not None:
        top.remove(title)
        title_group = group("Portrait_Title")
        title_group.append(title)
        _reflow(title_group, available - 4, 30)
        y += place(title_group, y, name="title")[0] + gap
    column = (available - gap) / 2
    elements = parts.get("Elements_Percentages")
    if elements is not None:
        _reflow(elements, column - 4)
    elements_box = _bounds(elements) if elements is not None else None
    column_left = pad + (column - elements_box.width) / 2 if elements_box is not None else pad
    content_width = width - pad - column_left
    _reflow(top, content_width - 4)
    y += place(top, y, x=column_left, name="location")[0] + gap
    header_height = 0.0
    for i, name in enumerate(("Elements_Percentages", "Qualities_Percentages")):
        panel = parts.get(name)
        if panel is not None:
            _reflow(panel, column - 4)
            b = _bounds(panel)
            if b is not None:
                x = pad + i * (column + gap) + (column - b.width) / 2
                header_height = max(header_height, place(panel, y, x=x, name=name)[0])
    y += header_height + gap
    wheel = parts["Full_Wheel"]
    scale = available / wheel_bounds.width
    h, tx, ty = place(wheel, y, scale=scale, bounds=wheel_bounds, name="wheel")
    for point in wheel.iter():
        if _node(point) == "ChartPoint":
            for key, offset in (("cx", tx), ("cy", ty)):
                attr = f"{{{KR}}}{key}"
                if attr in point.attrib:
                    point.set(attr, str(float(point.get(attr, "0")) * scale + offset))
    y += h + gap

    def caption(panel: ET.Element, y: float) -> float:
        """Center a wide table heading separately from its narrower data rows."""
        title_group = group("Portrait_Table_Title")
        for parent in list(panel.iter()):
            for text in list(parent):
                size = re.search(r"font-size\s*:\s*([\d.]+)", text.get("style", ""))
                if (
                    text.tag == f"{{{SVG}}}text"
                    and size
                    and float(size.group(1)) >= 12
                    and "".join(text.itertext()).strip()
                ):
                    parent.remove(text)
                    text.attrib.pop("text-anchor", None)
                    title_group.append(text)
        if not list(title_group):
            return y
        _reflow(title_group, available - 4, 22)
        return y + place(title_group, y, name="table-title")[0] + gap / 2

    tables = parts.get("Houses_And_Planets_Grid")
    if tables is not None:
        children = {_node(e): e for e in tables}
        consumed.add(tables)
        for owner in ("Main", "Secondary"):
            row = [children.get(f"{owner}_Planet_Grid"), children.get(f"{owner}_Houses_Grid")]
            row = [e for e in row if e is not None and _bounds(e) is not None]
            if not row:
                continue
            for panel in row:
                y = caption(panel, y)
            row = [e for e in row if _bounds(e) is not None]
            if not row:
                continue
            boxes = [_bounds(e) for e in row]
            total = sum(b.width * 1.8 for b in boxes if b is not None) + gap * (len(row) - 1)
            if total <= available:
                x, height = (width - total) / 2, 0.0
                for e, b in zip(row, boxes):
                    assert b is not None
                    height = max(height, place(e, y, x=x, scale=1.8)[0])
                    x += b.width * 1.8 + gap
                y += height + gap
            else:
                for e, b in zip(row, boxes):
                    assert b is not None
                    y += place(e, y, scale=min(1.8, available / b.width))[0] + gap
        # Pair reciprocal comparisons, but start a new row at a new heading
        # so house and cusp tables never get paired with each other.
        for child in tables:
            if child in consumed:
                continue
            sections = list(child) if _node(child) == "House_Comparison_Table" else [child]
            rows: list[list[ET.Element]] = []
            pair: list[ET.Element] = []
            for section in sections:
                heading = any(
                    e.tag == f"{{{SVG}}}text"
                    and "".join(e.itertext()).strip()
                    and (size := re.search(r"font-size\s*:\s*([\d.]+)", e.get("style", "")))
                    and float(size.group(1)) >= 12
                    for e in section.iter()
                )
                if pair and heading:
                    rows.append(pair)
                    pair = []
                pair.append(section)
                if len(pair) == 2:
                    rows.append(pair)
                    pair = []
            if pair:
                rows.append(pair)
            for pair in rows:
                for section in pair:
                    y = caption(section, y)
                measured = [(section, b) for section in pair if (b := _bounds(section)) is not None]
                if not measured:
                    continue
                row_scale = min(1.8, (available - gap * (len(measured) - 1)) / sum(b.width for _, b in measured))
                total = sum(b.width * row_scale for _, b in measured) + gap * (len(measured) - 1)
                x, height = (width - total) / 2, 0.0
                for section, b in measured:
                    height = max(height, place(section, y, x=x, scale=row_scale, name="comparison")[0])
                    x += b.width * row_scale + gap
                y += height + gap

    for name in ("Aspect_Grid", "Aspect_List"):
        panel = parts.get(name)
        if panel is not None:
            b = _bounds(panel)
            if b is not None:
                y += place(panel, y, scale=min(1.6, available / b.width), name="aspects")[0] + gap
            consumed.add(panel)

    # Additional data panels precede the final Moon/info block.
    for name, panel in parts.items():
        if panel in consumed or name in {"Lunar_Phase", "Bottom_Left_Text"}:
            continue
        b = _bounds(panel)
        if b is not None:
            y += place(panel, y, scale=min(1.8, available / b.width))[0] + gap
    info = group("Portrait_Lunar_Info")
    moon = parts.get("Lunar_Phase")
    if moon is not None and list(moon):
        moon.set("transform", "translate(0 0) scale(1.5)")
        info.append(moon)
    bottom = parts.get("Bottom_Left_Text")
    if bottom is not None:
        _reflow(bottom, content_width - 8)
        bottom.set("transform", "translate(0 48)")
        info.append(bottom)
    # Ignore the Moon paths when measuring the text; its canvas is 40x20.
    bottom_box = _bounds(bottom) if bottom is not None else None
    info_box = Bounds(
        bottom_box.x if bottom_box is not None else -2,
        -2,
        max(64, bottom_box.width + 4 if bottom_box else 64),
        max(34, bottom_box.y + bottom_box.height + 2 if bottom_box else 34),
    )
    y += place(info, y, x=column_left, bounds=info_box, name="lunar-info")[0] + pad
    root.set("viewBox", f"0 0 {width:g} {math.ceil(y)}")
    root.set("data-layout", "portrait")
    return _serialize_protected(root)
