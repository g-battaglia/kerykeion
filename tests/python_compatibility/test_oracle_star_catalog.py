"""Compare native real-catalog metadata, order and cache behavior only in RAM."""

import unittest

# Install the shared Python astronomy import guard before loading the candidate.
from utc_sdk_support import LIB_PYTHON, run_lib_oracle
from kerykeion.fixed_stars.catalog import FixedStarCatalog
from pydantic import ValidationError

DRIVER = """
sys.path.insert(0, str(source))
from kerykeion.fixed_stars import catalog
assert Path(catalog.__file__).resolve() == (source / 'kerykeion/fixed_stars/catalog.py').resolve()
first = catalog.FixedStarCatalog.list_all()
second = catalog.FixedStarCatalog.list_all()
cache = [first is not second, all(a is b for a, b in zip(first, second, strict=True)),
         catalog.FixedStarCatalog.count()]
try:
    first[0].name = 'changed'
    frozen = False
except Exception as exc:
    frozen = type(exc).__name__ == 'ValidationError'
rows = [entry.model_dump(mode='json') for entry in second]
print(json.dumps([rows, cache, frozen]))
"""


class CatalogOracle(unittest.TestCase):
    def test_all_metadata_fields_order_and_cache_frozen_protocol_exact(self):
        expected, cache, frozen = run_lib_oracle(LIB_PYTHON, DRIVER, "", timeout=120)
        first = FixedStarCatalog.list_all()
        second = FixedStarCatalog.list_all()
        actual = [entry.model_dump(mode="json") for entry in second]
        cache_actual = [first is not second, all(a is b for a, b in zip(first, second, strict=True)),
                        FixedStarCatalog.count()]
        self.assertEqual(cache_actual, cache, "catalog list/model cache protocol differs")
        with self.assertRaises(ValidationError):
            first[0].name = "changed"
        self.assertTrue(frozen)
        self.assertEqual(len(actual), len(expected))
        mismatches = sum(list(a.items()) != list(b.items()) for a, b in zip(actual, expected, strict=True))
        print(f"native catalog: actual_count={len(actual)}, source_count={len(expected)}, "
              f"row_mismatches={mismatches}, field_count={sum(len(e) for e in actual)}", flush=True)
        self.assertEqual(mismatches, 0, "catalog metadata/order differs")


if __name__ == "__main__":
    unittest.main()
