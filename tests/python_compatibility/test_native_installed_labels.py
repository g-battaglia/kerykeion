"""Installed chart labels are validated once per public model declaration."""
import unittest
from unittest.mock import patch

from native_cases import birth_input

from kerykeion import AstrologicalSubjectFactory, ChartDataFactory, ChartDrawer
from kerykeion.schemas import settings_models


class NativeInstalledLabels(unittest.TestCase):
    def setUp(self):
        self.data = ChartDataFactory.create_natal_chart_data(
            AstrologicalSubjectFactory.from_birth_data(**birth_input()))

    def labels(self, **options):
        return ChartDrawer(self.data, **options).language_settings

    def test_drawers_never_share_mutable_labels(self):
        first = self.labels(chart_language="IT")
        expected = first["celestial_points"]["Sun"]
        first["celestial_points"]["Sun"] = "changed"
        self.assertEqual(self.labels(chart_language="IT")["celestial_points"]["Sun"], expected)
        pack = {"celestial_points": {"Sun": "override"}}
        self.assertEqual(
            self.labels(chart_language="IT", language_pack=pack)["celestial_points"]["Sun"], "override")
        self.assertEqual(self.labels(chart_language="IT")["celestial_points"]["Sun"], expected)
        self.assertNotEqual(self.labels(chart_language="EN"), self.labels(chart_language="IT"))

    def test_replaced_model_or_constructor_is_consulted_again(self):
        original = settings_models.KerykeionLanguageModel
        expected = self.labels()

        class Renamed(original):
            """Public subclass changing one accepted label."""

            def __init__(self, **fields):
                super().__init__(**{**fields, "info": "renamed"})

        with patch.object(settings_models, "KerykeionLanguageModel", Renamed):
            for _ in range(2):
                self.assertEqual(self.labels()["info"], "renamed")
        self.assertEqual(self.labels(), expected)
        refusal = RuntimeError("labels refused")

        def refuse(self, **fields):
            raise refusal

        with patch.object(original, "__init__", refuse):
            with self.assertRaises(RuntimeError) as raised:
                self.labels()
            self.assertIs(raised.exception, refusal)
        self.assertEqual(self.labels(), expected)


if __name__ == "__main__":
    unittest.main()
