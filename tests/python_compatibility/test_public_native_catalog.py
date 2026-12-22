"""Selected native catalogue listing, data errors and stable cached models."""
import tempfile
import unittest
from compatibility_paths import EPHE_DIR, real_backend, select_real_backend
from kerykeion import _native
from kerykeion.ephemeris_backend import backend
from kerykeion.fixed_stars.catalog import FixedStarCatalog


class NativeCatalogTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe, analytical=True)
        backend.ephe.set_ephe_path(EPHE_DIR)

    def tearDown(self):
        backend.ephe.set_ephe_path(None)
        select_real_backend(backend.ephe, analytical=True)

    def test_native_owner_preserves_catalog_order_and_magnitudes(self):
        if real_backend() == "libephemeris":
            entries = FixedStarCatalog.list_all()
            self.assertTrue(entries)
            self.assertEqual(len(entries), FixedStarCatalog.count())
            self.assertTrue(all(entry.name and entry.slug for entry in entries))
            self.assertEqual(entries, FixedStarCatalog.list_all())
            return
        owner = _native.MoshierSession()
        owner.set_ephe_path(EPHE_DIR)
        entries = owner.fixed_star_catalog()
        self.assertEqual(len(entries), 1141)
        self.assertTrue(all(type(name) is str and type(magnitude) is float
                            and type(diagnostic) is str
                            for name, magnitude, diagnostic in entries))
        self.assertEqual(entries, owner.fixed_star_catalog())

    def test_public_metadata_is_independent_of_positional_data_selection(self):
        entries = FixedStarCatalog.list_all()
        self.assertTrue(entries)
        self.assertEqual(len(entries), FixedStarCatalog.count())
        self.assertIs(entries[0], FixedStarCatalog.list_all()[0])
        self.assertIsNot(entries, FixedStarCatalog.list_all())
        with tempfile.TemporaryDirectory() as empty:
            backend.ephe.set_ephe_path(empty)
            self.assertEqual(entries, FixedStarCatalog.list_all())
        backend.ephe.set_ephe_path(EPHE_DIR)
        self.assertEqual(entries, FixedStarCatalog.list_all())


if __name__ == '__main__':
    unittest.main()
