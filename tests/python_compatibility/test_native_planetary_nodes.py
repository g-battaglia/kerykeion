"""Typed public nodes preserve model fields, aliases and captured raw inputs."""
import unittest
from kerykeion.planetary_nodes.factory import PlanetaryNodeModel, PlanetaryNodesFactory
from kerykeion.schemas.models import AstrologicalSubjectModel
from tests.python_compatibility.test_differential_planetary_events import PlanetaryEphe, planetary_provider


class NodesTests(unittest.TestCase):
    def test_canonical_aliases_are_live_and_all_producer_fields_are_set(self):
        with planetary_provider(PlanetaryEphe()):
            result = PlanetaryNodesFactory.from_julian_day(2451545.0, planets=['Mars', 'Moon', 'Mars'])
        self.assertEqual([row.planet_name for row in result.nodes], ['Moon', 'Mars'])
        self.assertEqual(result.model_fields_set, {'iso_datetime', 'julian_day', 'method', 'nodes'})
        for row in result.nodes:
            self.assertIs(row.periapsis, row.perihelion)
            self.assertIs(row.apoapsis, row.aphelion)
            self.assertEqual(row.model_fields_set, {'planet_name', 'ascending_node', 'descending_node',
                                                   'perihelion', 'aphelion', 'periapsis', 'apoapsis', 'apsis_kind'})
            self.assertTrue({'speed', 'declination', 'magnitude', 'ecliptic_latitude'} <= row.periapsis.model_fields_set)
            row.periapsis.name = 'mutable apsis'
            self.assertEqual(row.perihelion.name, 'mutable apsis')
        self.assertEqual(result.nodes[0].apsis_kind, 'geocentric')
        self.assertEqual(result.nodes[1].apsis_kind, 'heliocentric')

    def test_model_derives_only_omitted_fields_and_preserves_explicit_values(self):
        with planetary_provider(PlanetaryEphe()):
            row = PlanetaryNodesFactory.from_julian_day(2451545.0, planets=['Moon']).nodes[0]
        fields = dict(planet_name='Moon', ascending_node=row.ascending_node, descending_node=row.descending_node,
                      perihelion=row.perihelion, aphelion=row.aphelion)
        result = PlanetaryNodeModel.model_validate(fields)
        self.assertIs(result.periapsis, fields['perihelion'])
        self.assertIs(result.apoapsis, fields['aphelion'])
        self.assertNotIn('periapsis', fields)
        explicit = PlanetaryNodeModel.model_validate(dict(fields, periapsis=row.ascending_node, apsis_kind='heliocentric'))
        self.assertIs(explicit.periapsis, row.ascending_node)
        self.assertEqual(explicit.apsis_kind, 'heliocentric')
        with self.assertRaises(ValueError):
            PlanetaryNodeModel.model_validate(dict(fields, periapsis=None))

    def test_sidereal_subject_rotates_raw_tropical_nodes_with_actual_flags(self):
        subject = AstrologicalSubjectModel.model_construct(julian_day=2451545.0,
            iso_formatted_utc_datetime='2000-01-01T12:00:00+00:00', zodiac_type='Sidereal', sidereal_mode='LAHIRI',
            custom_ayanamsa_t0=None, custom_ayanamsa_ayan_t0=None)
        provider = PlanetaryEphe()
        with planetary_provider(provider):
            result = PlanetaryNodesFactory.from_subject(subject, planets=['Moon'])
        self.assertEqual(result.nodes[0].ascending_node.abs_pos, (-360.0 + 1 + 1 - 24.7) % 360)
        self.assertEqual(provider.flags, {258, 258 | 65536})
        self.assertEqual(provider.cleaned, 1)

    def test_partial_failure_keeps_other_rows_and_original_cancellation_escapes(self):
        provider = PlanetaryEphe('partial')
        with planetary_provider(provider), self.assertLogs('kerykeion.planetary_nodes.factory', level='WARNING') as logs:
            result = PlanetaryNodesFactory.from_julian_day(2451545.0, planets=['Moon', 'Mars'])
        self.assertEqual([row.planet_name for row in result.nodes], ['Moon'])
        self.assertEqual(logs.records[0].getMessage(), 'Could not calculate nodes for Mars: supplied planetary calculation unavailable')
        provider = PlanetaryEphe('cancel')
        with planetary_provider(provider), self.assertRaises(KeyboardInterrupt) as caught:
            PlanetaryNodesFactory.from_julian_day(2451545.0, planets=['Moon'])
        self.assertIs(caught.exception, provider.error)
        self.assertEqual(provider.cleaned, 1)

    def test_method_sun_unknown_and_missing_moment_refusals(self):
        from kerykeion.schemas.exceptions import KerykeionException
        with self.assertRaisesRegex(KerykeionException, 'Invalid nodes method'):
            PlanetaryNodesFactory.from_julian_day(2451545.0, 'Mean', ['Sun'])
        with self.assertRaisesRegex(KerykeionException, 'no geocentric orbital nodes'):
            PlanetaryNodesFactory.from_julian_day(2451545.0, planets=['Unknown', 'Sun'])
        with self.assertRaisesRegex(ValueError, 'Unknown planets: Unknown, Z'):
            PlanetaryNodesFactory.from_julian_day(2451545.0, planets=['Z', 'Unknown', 'Z'])
        with self.assertRaisesRegex(KerykeionException, 'missing Julian Day'):
            PlanetaryNodesFactory.from_subject(AstrologicalSubjectModel.model_construct(julian_day=None))


if __name__ == '__main__':
    unittest.main()
