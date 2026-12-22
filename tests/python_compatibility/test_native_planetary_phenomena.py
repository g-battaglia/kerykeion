"""Typed phenomena use canonical models and the public captured ephe seam."""
import unittest
from kerykeion.planetary_phenomena.factory import PlanetaryPhenomenaFactory, classify_solar_phase
from kerykeion.schemas.models import AstrologicalSubjectModel, SolarPhaseThresholdsModel
from tests.python_compatibility.test_differential_planetary_events import PlanetaryEphe, planetary_provider


class PhenomenaTests(unittest.TestCase):
    def test_canonical_rows_threshold_identity_fieldsets_and_mutability(self):
        thresholds = SolarPhaseThresholdsModel()
        provider = PlanetaryEphe()
        with planetary_provider(provider):
            result = PlanetaryPhenomenaFactory.from_julian_day(2451545.0, ['Venus', 'Moon', 'Venus'], thresholds)
        self.assertEqual([row.name for row in result.phenomena], ['Moon', 'Venus'])
        self.assertIs(result.solar_phase_thresholds, thresholds)
        self.assertEqual(result.model_fields_set, {'iso_datetime', 'julian_day', 'phenomena', 'solar_phase_thresholds'})
        self.assertEqual(result.phenomena[0].model_fields_set,
                         {'name', 'phase_angle', 'phase', 'elongation', 'apparent_diameter',
                          'apparent_magnitude', 'is_morning_star', 'is_evening_star', 'solar_phase'})
        self.assertEqual(result.phenomena[0].elongation, 0.2833)
        self.assertEqual(result.phenomena[0].solar_phase, 'combust')
        self.assertEqual(result.phenomena[1].solar_phase, 'free')
        result.phenomena[0].name = 'mutable Moon'
        self.assertEqual(result.model_dump()['phenomena'][0]['name'], 'mutable Moon')
        self.assertEqual(provider.cleaned, 1)

    def test_ordinary_failure_warns_and_preserves_successful_rows(self):
        provider = PlanetaryEphe('partial')
        with planetary_provider(provider), self.assertLogs('kerykeion.planetary_phenomena.factory', level='WARNING') as logs:
            result = PlanetaryPhenomenaFactory.from_julian_day(2451545.0, ['Venus', 'Mars'])
        self.assertEqual([row.name for row in result.phenomena], ['Venus'])
        self.assertEqual(logs.records[0].getMessage(), 'Could not calculate phenomena for Mars: supplied planetary calculation unavailable')
        self.assertEqual(provider.cleaned, 1)

    def test_cancellation_is_original_and_cleanup_is_not_skipped(self):
        provider = PlanetaryEphe('cancel')
        with planetary_provider(provider), self.assertRaises(KeyboardInterrupt) as caught:
            PlanetaryPhenomenaFactory.from_julian_day(2451545.0, ['Moon'])
        self.assertIs(caught.exception, provider.error)
        self.assertEqual(provider.cleaned, 1)

    def test_missing_day_and_empty_selection_are_distinct_public_cases(self):
        from kerykeion.schemas.exceptions import KerykeionException
        provider = PlanetaryEphe()
        with planetary_provider(provider):
            with self.assertRaises(KerykeionException) as caught:
                PlanetaryPhenomenaFactory.from_subject(AstrologicalSubjectModel.model_construct(julian_day=None))
            self.assertEqual(str(caught.exception), 'Subject is missing Julian Day — cannot compute planetary phenomena (composite subjects are not supported here).')
            result = PlanetaryPhenomenaFactory.from_julian_day(2451545.0, [])
        self.assertEqual(result.phenomena, [])
        self.assertEqual(provider.cleaned, 1)

    def test_canonical_thresholds_and_strict_boundaries(self):
        thresholds = SolarPhaseThresholdsModel()
        for value, expected in [(0.1, 'cazimi'), (0.2833, 'combust'), (8.5, 'under_the_beams'), (17.0, 'free')]:
            self.assertEqual(classify_solar_phase(value, thresholds), expected)
        thresholds.cazimi_deg = 10.0
        provider = PlanetaryEphe()
        with planetary_provider(provider), self.assertRaises(ValueError):
            PlanetaryPhenomenaFactory.from_julian_day(2451545.0, ['Mars'], thresholds)
        self.assertEqual(provider.cleaned, 1)


if __name__ == '__main__':
    unittest.main()
