"""Complete global lunar invocation against the selected pinned SDK."""

import unittest

from test_oracle_solar_global_invocation import GlobalInvocationOracle

DAY = 2460310.5
CASES = [
    ([], {}), ([], {'bad': 0}), ([2451545.0], {'tjdut': 2451545.0}),
    ([2451545.0, 2, 0, False, 0], {}), ([2451545.0], {'bad': 0}),
    ([], {'flags': 2}), ([], {'tjdut': None, 'bad': 0}),
    ([None], {}), (['date'], {}),
    ([None], {'flags': None}), ([DAY], {'flags': None}),
    ([DAY], {'flags': 'flags'}), ([DAY], {'flags': 2.5}),
    ([DAY], {'ecltype': None}), ([DAY], {'ecltype': 'mask'}),
    ([DAY], {'ecltype': 2.5}),
    ([DAY], {'ecltype': 8}), ([DAY], {'ecltype': 32}),
    ([DAY], {'backwards': None}),
    ([DAY], {'backwards': []}),
    ([DAY], {'backwards': {'kind': 'callback'}}),
    ([{'kind': 'callback'}], {'bad': 0}),
    ([DAY], {'flags': {'kind': 'callback'}, 'bad': 0}),
    ([DAY], {'ecltype': {'kind': 'callback'}, 'bad': 0}),
    ([DAY], {'flags': 2**65}), ([DAY], {'flags': 2**31}),
    ([DAY], {'ecltype': 2**65}), ([DAY], {'ecltype': -2**31-1}),
    ([DAY], {'backwards': {'kind': 'exit'}}),
    ([], {'tjdut': DAY, 'flags': 2, 'ecltype': 0, 'backwards': False, 'bad': 0}),
    ([], {'tjdut': DAY}),
    ([], {'tjdut': DAY, 'flags': 2, 'ecltype': 64, 'backwards': False}),
    ([DAY], {'flags': 2, 'backwards': True}),
]

class OracleLunarGlobalInvocationTests(GlobalInvocationOracle, unittest.TestCase):
    operation = 'lun_eclipse_when'
    cases = CASES
    filter_errors = (16, 17)

    def test_selected_leb_invocation(self):
        self.compare_cases('libephemeris')

    def test_selected_swiss_invocation(self):
        self.compare_cases('swisseph')


if __name__ == '__main__':
    unittest.main()
