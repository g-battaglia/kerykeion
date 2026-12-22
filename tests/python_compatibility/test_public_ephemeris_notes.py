"""Opt-in SVG notes use existing chart data and preserve the default output."""

import unittest
import xml.etree.ElementTree as ET
from types import SimpleNamespace

from kerykeion import ChartDataFactory, ChartDrawer
from kerykeion.charts.ephemeris_notes import collect_ephemeris_notes
from kerykeion.schemas import EphemerisWarningModel

from installed_charts_support import chart


def note_group(svg):
    root = ET.fromstring(svg)
    groups = [
        node for node in root.iter()
        if any(key.endswith("}node") and value == "Ephemeris_Notes" for key, value in node.attrib.items())
    ]
    return root, groups


class EphemerisNotesTests(unittest.TestCase):
    def setUp(self):
        self.chart = chart()
        subject = self.chart.subject
        subject.ephemeris_warnings = [EphemerisWarningModel(
            code="out_of_coverage", point_name="Chiron", body_id=15,
            requested_jd=subject.julian_day, message="Synthetic coverage warning",
        )]
        subject.moon.precision_class = "approximate"

    def test_default_and_explicit_disable_produce_the_same_svg(self):
        default = ChartDrawer(self.chart).generate_svg_string()
        disabled = ChartDrawer(self.chart, show_ephemeris_notes=False).generate_svg_string()
        self.assertEqual(default, disabled)
        self.assertEqual(note_group(default)[1], [])

    def test_notes_are_localized_and_escaped_in_each_svg_export(self):
        methods = ("generate_svg_string", "generate_wheel_only_svg_string", "generate_aspect_grid_only_svg_string")
        enabled = ChartDrawer(
            self.chart, chart_language="IT", show_ephemeris_notes=True,
            language_pack={"ephemeris_omitted_points": "Manca & non disponibile"},
        )
        disabled = ChartDrawer(self.chart, chart_language="IT")
        for method in methods:
            with self.subTest(method=method):
                default_root, _ = note_group(getattr(disabled, method)())
                root, groups = note_group(getattr(enabled, method)())
                self.assertEqual(len(groups), 1)
                notes = " ".join(text.strip() for text in groups[0].itertext() if text.strip())
                self.assertIn("Manual <Name> & Co", notes)
                self.assertIn("Manca & non disponibile", notes)
                self.assertIn("Chirone", notes)
                self.assertIn("Luna", notes)
                before = [float(value) for value in default_root.attrib["viewBox"].split()]
                after = [float(value) for value in root.attrib["viewBox"].split()]
                self.assertEqual(after[:3], before[:3])
                self.assertGreater(after[3], before[3])

    def test_footer_overrides_are_validated_even_when_disabled(self):
        with self.assertRaises(ValueError):
            ChartDrawer(self.chart, language_pack={"ephemeris_omitted_points": 42})

    def test_synastry_notes_deduplicate_shared_subjects_by_identity(self):
        subject = self.chart.subject
        for second, expected in ((subject, 1), (subject.model_copy(deep=True), 2)):
            with self.subTest(shared=second is subject):
                data = ChartDataFactory.create_synastry_chart_data(
                    subject, second, include_relationship_score=False,
                )
                self.assertIs(data.first_subject, subject)
                self.assertIs(data.second_subject, second)
                svg = ChartDrawer(data, show_ephemeris_notes=True).generate_svg_string()
                _, groups = note_group(svg)
                self.assertEqual(len(groups), 1)
                notes = " ".join(groups[0].itertext())
                self.assertEqual(notes.count("Unavailable points: Chiron."), expected)
                self.assertEqual(notes.count("Approximate positions: Moon."), expected)

    def test_collect_notes_translates_before_advancing_subject_iterator(self):
        events = []

        def subjects():
            events.append("yield:first")
            yield SimpleNamespace(name="First", ephemeris_warnings=[SimpleNamespace(point_name="Chiron")])
            name = "Translated" if events[-1] == "celestial_points.Chiron" else "Untranslated"
            events.append("yield:second")
            yield SimpleNamespace(name=name, ephemeris_warnings=[SimpleNamespace(point_name="Ceres")])

        def translate(key, fallback):
            events.append(key)
            return fallback

        self.assertEqual(collect_ephemeris_notes(subjects(), translate), [
            "First — Unavailable points: Chiron.",
            "Translated — Unavailable points: Ceres.",
        ])
        self.assertEqual(events, ["yield:first", "celestial_points.Chiron", "yield:second", "celestial_points.Ceres"])


if __name__ == "__main__":
    unittest.main()
