"""Complete lun_eclipse_when_loc invocation against the selected pinned SDK."""

import unittest

from eclipse_observer_oracle_support import EclipseObserverOracle

DAY = 2460310.5
SITE = [12.5, 41.9, 0.0]
CASES = [
    ([], {}), ([2451545.0], {}),
    ([2451545.0, [0.0, 0.0, 0.0]], {'tjdut': 2451545.0}),
    ([2451545.0, [0.0, 0.0, 0.0], 2, False, 0], {}),
    ([2451545.0, [0.0, 0.0, 0.0]], {'bad': 0}),
    ([], {'flags': 2}), ([None], {}), ([], {'geopos': SITE}),
    ([], {'tjdut': DAY, 'geopos': SITE, 'flags': 2, 'backwards': False, 'bad': 0}),
    ([None, None, None, None], {}), ([None, SITE], {}), (['date', SITE], {}),
    ([DAY, None], {}), ([DAY, []], {}), ([DAY, SITE[:2]], {}),
    ([DAY, 'site'], {}), ([DAY, {'kind': 'mapping'}], {}),
    ([DAY, [None, 41.9, 0.0]], {}), ([DAY, ['12.5', 41.9, 0.0]], {}),
    ([DAY, [12.5, 41.9, {'kind': 'callback'}]], {}),
    ([DAY, SITE], {'flags': None}), ([DAY, SITE], {'flags': 'flags'}),
    ([DAY, SITE], {'flags': 2.5}),
    ([DAY, SITE], {'flags': 2**65}), ([DAY, SITE], {'flags': 2**31}),
    ([DAY, SITE], {'backwards': None}), ([DAY, SITE], {'backwards': []}),
    ([DAY, SITE], {'backwards': 'sideways'}),
    ([DAY, SITE], {'backwards': {'kind': 'exit'}}),
    ([{'kind': 'callback'}, SITE], {'bad': 0}),
    ([DAY, SITE], {'flags': {'kind': 'callback'}, 'bad': 0}),
    ([DAY, {'kind': 'len'}], {'bad': 0}), ([DAY, {'kind': 'len'}], {}),
    ([DAY, {'kind': 'item'}], {}),
    ([DAY, SITE], {'geopos': None}),
    ([DAY, None], {'flags': None}), ([None, None], {'bad': 0}),
    ([DAY, SITE + [999.0]], {}),
    ([], {'tjdut': DAY, 'geopos': [-96.797, 32.7767, 0.0], 'flags': 2, 'backwards': False}),
    ([DAY, SITE], {'flags': 2, 'backwards': True}),
]
SWISS_CASES = CASES + [([DAY, SITE], {'flags': 1})]

class OracleLunarLocalInvocationTests(EclipseObserverOracle, unittest.TestCase):
    operation = 'lun_eclipse_when_loc'
    label = 'local lunar'

    def test_selected_leb_invocation(self):
        self.compare_cases('libephemeris', CASES)

    def test_selected_swiss_invocation(self):
        self.compare_cases('swisseph', SWISS_CASES)


if __name__ == '__main__':
    unittest.main()
