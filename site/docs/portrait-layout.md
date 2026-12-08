# Portrait full-chart SVG

Full-chart rendering can optionally use `layout="portrait"`. The default
`"landscape"` preserves the existing output. This is separate from wheel
`style` and color `theme`; both Classic and Modern wheels work in portrait.

The renderer generates a **different SVG asset**, with its own viewBox. It does
not rearrange a landscape SVG at a CSS breakpoint. Applications can generate
and cache both assets and choose one in their own responsive presentation.

```python
from kerykeion import AstrologicalSubjectFactory, ChartDataFactory, ChartDrawer

subject = AstrologicalSubjectFactory.from_birth_data(
    "Example", 1990, 6, 15, 12, 30,
    lng=-74.006, lat=40.7128, tz_str="America/New_York", online=False,
)
drawer = ChartDrawer(ChartDataFactory.create_natal_chart_data(subject), style="classic")
horizontal = drawer.generate_svg_string()
portrait = drawer.generate_svg_string(layout="portrait")
assert 'data-layout="portrait"' in portrait or "data-layout='portrait'" in portrait
assert drawer.generate_svg_string() == horizontal
```

The layout uses a 600-unit-wide canvas and grows vertically to fit its content:

- Title, then a location block aligned with the left edge of Elements. Elements and qualities
  share the next row in two columns. Native SVG text wraps using the existing
  text-width metrics.
- An undistorted wheel, with root-space `kr:cx`/`kr:cy` coordinates rebased to
  its new position and uniform scale.
- Centered planet/house tables, pairing columns when they fit and stacking
  them otherwise. Table headings are centered separately from narrower rows.
- Reciprocal house comparisons share a six-column row; reciprocal cusp
  comparisons share a four-column row. Each pair scales uniformly to fit.
- Aspect matrix/list in its own row, followed by lunar/general information
  aligned with the same Elements column.

The output is one self-contained SVG, without HTML tables, `foreignObject`,
JavaScript, browser measurement or a new runtime dependency. Rendering does not
recompute astronomical data. Very dense aspect matrices can still require
zooming: vertical composition cannot make unlimited information readable at
phone width. Existing data/label formatting rules still apply.

`save_svg(..., layout="portrait")` accepts the same option and adds
` - Portrait` to the default filename, so it does not replace a standard export.
An explicit `filename` remains the caller's choice. The wheel-only and
aspect-grid-only exports remain unchanged and do not accept `layout`.
