"""Complete sol_eclipse_where invocation against the selected pinned SDK."""

import unittest

from eclipse_observer_oracle_support import EclipseObserverOracle

DAY = 2460310.5
SITE = [12.5, 41.9, 0.0]
CASES = [
    ([], {}), ([], {'bad': 0}), ([DAY], {'tjdut': DAY}),
    ([DAY, 2, 0], {}), ([DAY], {'bad': 0}), ([], {'flags': 2}),
    ([], {'tjdut': DAY, 'flags': 2, 'bad': 0}),
    ([None], {}), (['date'], {}), ([[]], {}), ([None, None], {}),
    ([DAY], {'flags': None}), ([DAY], {'flags': 'flags'}), ([DAY], {'flags': 2.5}),
    ([DAY], {'flags': 2**65}), ([DAY], {'flags': 2**31}),
    ([{'kind': 'callback'}], {'bad': 0}),
    ([DAY], {'flags': {'kind': 'callback'}, 'bad': 0}), ([None], {'bad': 0}),
    ([{'kind': 'callback'}], {}), ([DAY], {'flags': {'kind': 'callback'}}),
    ([DAY, 2], {'flags': None}), ([DAY, 2], {'tjdut': None}),
    ([], {'tjdut': DAY, 'flags': 2}), ([DAY], {}), ([DAY], {'flags': 4}),
    ([2460409.28], {'flags': 2}),
]

class OracleSolarWhereInvocationTests(EclipseObserverOracle, unittest.TestCase):
    operation = 'sol_eclipse_where'
    label = 'solar geography'

    def test_selected_leb_invocation(self):
        self.compare_cases('libephemeris', CASES)

    def test_selected_swiss_invocation(self):
        self.compare_cases('swisseph', CASES)


if __name__ == '__main__':
    unittest.main()
