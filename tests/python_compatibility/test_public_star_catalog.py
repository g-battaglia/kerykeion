"""Real installed catalog ingress and source frozen/cache identity, without stubs."""
import importlib.abc
import sys
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError(f'forbidden Python engine import: {fullname}')
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.fixed_stars.catalog import FixedStarCatalog, FixedStarMetadataModel  # noqa: E402
from pydantic import ValidationError  # noqa: E402
from compatibility_paths import EPHE_DIR, select_real_backend  # noqa: E402


class NativeCatalogTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe)
        backend.ephe.set_ephe_path(EPHE_DIR)

    def tearDown(self):
        backend.ephe.reopen()

    def test_real_native_catalog_without_image_or_python_engine(self):
        backend.ephe.close()
        entries = FixedStarCatalog.list_all()
        self.assertTrue(entries)
        self.assertEqual(FixedStarCatalog.count(), len(entries))
        self.assertTrue(all(type(entry) is FixedStarMetadataModel for entry in entries))
        self.assertTrue(all(entry.name and entry.slug for entry in entries))

    def test_fresh_shallow_list_cached_source_frozen_models_and_search(self):
        first, second = FixedStarCatalog.list_all(), FixedStarCatalog.list_all()
        self.assertIsNot(first, second)
        self.assertTrue(all(a is b for a, b in zip(first, second)))
        count = len(second)
        first.pop()
        self.assertEqual(FixedStarCatalog.count(), count)
        with self.assertRaises(ValidationError):
            second[0].name = 'changed'
        self.assertEqual(len(FixedStarCatalog.list_all()), count)
        entry = next(entry for entry in second if entry.name == "Vindemiatrix")
        self.assertIs(FixedStarCatalog.find(entry.name.lower()), entry)
        self.assertIs(FixedStarCatalog.find(entry.slug), entry)
        self.assertTrue(FixedStarCatalog.is_known_name(entry.name.upper()))
        self.assertEqual(FixedStarCatalog.known_slugs(), frozenset(row.slug for row in second))
        self.assertIsNone(FixedStarCatalog.find("unknown-catalog-test-star"))
        self.assertFalse(FixedStarCatalog.is_known_name("unknown-catalog-test-star"))

    def test_real_entry_reaches_discovery_without_catalog_replacement_data(self):
        from kerykeion import AstrologicalSubjectFactory
        from kerykeion.fixed_stars import FixedStarDiscoveryFactory
        entries = FixedStarCatalog.list_all()
        entry = next(e for e in entries if e.name == 'Sirius')
        subject = AstrologicalSubjectFactory.from_birth_data(name='Catalog', year=2023,
            month=6, day=15, hour=14, minute=30, lng=12.5, lat=41.9,
            tz_str='Europe/Rome', online=False, active_points=['Sun', 'Moon'])
        points = FixedStarDiscoveryFactory.find_prominent_stars(subject, orb=180.0)
        self.assertTrue(any(point.name == entry.name for point in points))


if __name__ == '__main__':
    unittest.main()
