"""Public progression routes use explicit typed native arguments."""
import inspect
import unittest
from unittest.mock import patch
from kerykeion import _native
from kerykeion.secondary_progressions import factory,solar_arc

class NativeProgressions(unittest.TestCase):
    def test_public_routes_are_registered(self):
        for name in ('secondary_progression_compute','secondary_progression_full','solar_arc_compute','solar_arc_directed'):
            self.assertTrue(callable(getattr(_native,name)))
    def test_factory_delegates_keep_explicit_arguments(self):
        subject=object();token=object()
        with patch.object(_native,'secondary_progression_compute',return_value=token) as call:
            self.assertIs(factory.SecondaryProgressionFactory.compute(subject,target_year=2026),token)
            call.assert_called_once_with(natal=subject, iso=None, year=2026, name=None,
                                         days=factory.DAYS_PER_TROPICAL_YEAR)
    def test_solar_directed_keeps_both_public_year_owners(self):
        subject=object();token=object()
        with patch.object(_native,'solar_arc_directed',return_value=token) as call:
            self.assertIs(solar_arc.SolarArcFactory.compute_directed_subject(subject,target_year=2026),token)
            call.assert_called_once_with(natal=subject, iso=None, year=2026,
                                         mapping_days=factory.DAYS_PER_TROPICAL_YEAR,
                                         speed_days=solar_arc.DAYS_PER_TROPICAL_YEAR)
    def test_public_signature_defaults(self):
        parameters=inspect.signature(factory.SecondaryProgressionFactory.compute_full).parameters
        self.assertEqual(parameters['aspect_orb'].default,3.0)
        self.assertTrue(parameters['compute_aspects'].default)
        self.assertEqual(parameters['point_orb_adjustment_strategy'].default,'max_explicit')

if __name__=='__main__':unittest.main()
