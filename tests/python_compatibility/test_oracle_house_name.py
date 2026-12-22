"""Exact selected SDK house-name selectors and diagnostics."""

import unittest

from house_sdk_support import compare

CODES = "PKORCEAWMBTUGVXHFSLQNYDIiJ"
CASES = [(kind, ord(code) if kind == "int" else code)
         for code in CODES for kind in ("int", "str", "bytes")]
CASES += [("str", code.lower()) for code in CODES]
CASES += [("int", value) for value in (-1, 0, 2**80, 1114112, 55296, 999)]
CASES += [("str", value) for value in ("?", "ß", "ſ", "\ud800", "", "PP", "None")]
CASES += [("bytes_hex", value) for value in ("df", "ff", "", "5050")]
CASES += [("other", value) for value in (None, 1.5, True, False)]




class OracleHouseNameTests(unittest.TestCase):
    def test_catalogue_aliases_coercion_unknowns_and_errors(self):
        compare(self, "libephemeris", "house_name", [([case], {}) for case in CASES])


if __name__ == "__main__":
    unittest.main()
