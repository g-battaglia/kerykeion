"""Exact selected SDK house-name selectors and diagnostics."""

import unittest

from house_sdk_support import compare

from test_oracle_house_name import CASES

INVOCATIONS=[([('bytes','P')],{}),([],{'hsys':('bytes','P')}),([],{}),([],{'bad':1}),([('bytes','P'),('bytes','K')],{}),([None],{}),([80],{}),([('bytes','PP')],{}),([('bytes','P')],{'hsys':('bytes','K')}),([('bytes','P')],{'bad':1}),([],{ 'hsys':('bytes','P'),'bad':1}),([],{'x':1}),([('bytes','P')],{'x':1}),([],{'hsys':None}),([],{'hsys':('str','P')}),([('bytes_hex','df')],{})]


class OracleSwissHouseNameTests(unittest.TestCase):
    def test_selected_scalar_metadata(self):
        compare(self, "swisseph", "house_name", [([case], {}) for case in CASES])

    def test_selected_invocation(self):
        compare(self, "swisseph", "house_name", INVOCATIONS)


if __name__ == "__main__":
    unittest.main()
