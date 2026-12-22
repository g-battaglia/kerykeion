"""Typed GeoNames constructor/configuration and real loopback query boundaries."""
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from kerykeion.geonames.fetcher import FetchGeonames, GEONAMES_CACHE_ENV_VAR
from tests.differential.test_geonames_transport import Peer


class GeonamesBoundaryTests(unittest.TestCase):
    def test_cache_precedence_does_not_admit_an_unused_default(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            class Configured(FetchGeonames):
                default_cache_name = object()
            with patch.dict(os.environ, {GEONAMES_CACHE_ENV_VAR: str(root / 'environment' / 'cache')}):
                with Configured('Rome', 'IT', cache_name=root / 'explicit' / 'cache') as client:
                    self.assertEqual(client.city_name, 'Rome')
                    self.assertEqual(client.country_code, 'IT')
                    self.assertEqual(client.username, 'century.boy')
                self.assertTrue((root / 'explicit').is_dir())
                self.assertFalse((root / 'environment').exists())
                with Configured('Rome', 'IT'):
                    pass
                self.assertTrue((root / 'environment').is_dir())

    def test_public_default_assignment_subclass_scope_and_close(self):
        original = FetchGeonames.default_cache_name
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            class Configured(FetchGeonames):
                default_cache_name = root / 'subclass' / 'cache'
            try:
                FetchGeonames.default_cache_name = root / 'parent' / 'cache'
                with patch.dict(os.environ, {GEONAMES_CACHE_ENV_VAR: ''}):
                    client = Configured('Rome', 'IT', username='owned-user')
                    self.assertIs(client.__enter__(), client)
                    self.assertIsNone(client.__exit__(None, None, None))
                    self.assertIsNone(client.close())
                    self.assertTrue((root / 'subclass').is_dir())
                    self.assertFalse((root / 'parent').exists())
                    Configured.set_default_cache_name(root / 'changed' / 'cache')
                    self.assertEqual(Configured.default_cache_name, root / 'changed' / 'cache')
                    self.assertEqual(FetchGeonames.default_cache_name, root / 'parent' / 'cache')
                    with Configured('Rome', 'IT'):
                        pass
                    self.assertTrue((root / 'changed').is_dir())
            finally:
                FetchGeonames.default_cache_name = original

    def test_typed_coordinate_text_reaches_the_existing_http_query(self):
        with tempfile.TemporaryDirectory() as directory, Peer() as peer:
            with peer.client(FetchGeonames, Path(directory) / 'cache', days=0) as client:
                for value, text in [(-0.0, '-0.0'), (0, '0'), (180.0, '180.0'),
                                    (True, 'True'), ('1_0', '1_0'), (-(2**63), str(-(2**63)))]:
                    with self.subTest(value=value):
                        result = client.get_timezone_for_coordinates(value, '10.5')
                        self.assertEqual(result, {'timezonestr': 'Europe/Rome', 'from_tz_cache': False})
                        self.assertEqual(peer.rows[-1][0], '/timezoneJSON')
                        self.assertEqual(peer.rows[-1][1], {'lat': [text], 'lng': ['10.5'], 'username': ['owned-user']})
                count = len(peer.rows)
                with self.assertRaisesRegex(TypeError, 'coordinates must be strings, integers or floats'):
                    client.get_timezone_for_coordinates(object(), 10)
                self.assertEqual(len(peer.rows), count)


if __name__ == '__main__':
    unittest.main()
