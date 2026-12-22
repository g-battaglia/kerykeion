"""Read and render ephemeris coverage notes."""

from collections.abc import Callable, Iterable, Mapping
from typing import Any

from kerykeion import _native

NOTE_KEYS = _native.CHART_NOTE_KEYS
NOTE_LABELS = _native.chart_note_labels()


def note_label_overrides(language_pack: Mapping[str, Any] | None) -> dict[str, str] | None:
    """Copy explicit footer labels, leaving the default path allocation-free."""
    return _native.chart_note_label_overrides(language_pack=language_pack)


def collect_ephemeris_notes(
    subjects: Iterable[Any], translate: Callable[[str, str], str], *,
    language: str = "EN", overrides: Mapping[str, str] | None = None,
) -> list[str]:
    """Describe omitted and approximate points without changing their models.

    Args:
        subjects: Subjects represented by the chart, including composite parents.
        translate: The drawer's point-name lookup with an English fallback.
        language: Chart language; unknown custom languages fall back to English.
        overrides: Explicit footer labels from the chart's language pack.

    Returns:
        Ordered, subject-labelled notes. Unknown precision classes imply nothing.
    """
    return _native.chart_collect_ephemeris_notes(subjects=subjects, translate=translate, language=language, overrides=overrides)


def append_ephemeris_notes(
    svg: str, notes: list[str], fill: str = "var(--kerykeion-chart-color-paper-0)"
) -> str:
    """Append an accessible footer while preserving every original drawing element.

    Args:
        svg: A complete, unminified SVG emitted by a chart renderer.
        notes: Plain-text provenance notes; an empty list leaves the bytes intact.
        fill: Configured chart text color, escaped before use as an SVG attribute.

    Returns:
        SVG with a taller viewBox, a footer and an expanded accessible description.
        Font size follows the viewBox scale, including the modern 100-unit wheel.
    """
    return _native.chart_append_ephemeris_notes(svg=svg, notes=notes, fill=fill)
