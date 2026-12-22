"""Original degree and radian scalar cases against their pinned SDKs."""

import math
import unittest

from angular_invocation_sdk_support import compare, sdk

SCALARS=[0.0,-0.0,45.0,-45.0,370.0,-370.0,360.0,-360.0,720.0,-720.0,359.99999999999994,-1e-12,1e-14,-1e-14,5e-14,-5e-14,1e-13,-1e-13,math.nextafter(1e-13,0.0),-math.nextafter(1e-13,0.0),math.nextafter(1e-13,math.inf),-math.nextafter(1e-13,math.inf),math.inf,-math.inf,math.nan,10**80,-10**80,10**1000,{'kind':'decimal','value':'1e-20'},{'kind':'decimal','value':'1'},'45',None,True,False,{'kind':'fraction'}, {'kind':'complex'}, {'kind':'decimal','value':'Infinity'}]
INVOCATIONS=[([45.0],{}),([],{"x":45.0}),([],{"bad":45.0}),([],{}),([45.0,10.0],{}),([None],{}),(['1'],{}),([],{"x":None}),([45.0],{"x":10.0}),([45.0],{"bad":10.0}),([],{"x":45.0,"bad":10.0}),([],{"y":10.0}),([45.0],{"y":10.0}),([],{"x":10**1000}),([],{"x1":0.0}),([],{"x":'1'})]

class OracleDegreeNormalizationTests(unittest.TestCase):
    def test_selected_scalar_native_and_operand_rules(self):
        for operation in ("degnorm", "radnorm"):
            compare(self, sdk.ENGINE, operation, [([value], {}) for value in SCALARS])

    def test_selected_single_angle_invocation(self):
        for operation in ("degnorm", "radnorm"):
            compare(self, sdk.ENGINE, operation, INVOCATIONS)


if __name__ == "__main__":
    unittest.main()
