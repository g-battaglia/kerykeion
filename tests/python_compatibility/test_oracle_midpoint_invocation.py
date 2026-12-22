"""Original midpoint and difference calls against the selected SDK."""

import unittest

from angular_invocation_sdk_support import compare, sdk

CASES=[([0.0,1.0],{}),([],{"x":0.0,"y":1.0}),([],{"x1":0.0,"x2":1.0}),([],{"bad":1.0}),([],{}),([0.0],{}),([0.0,1.0,2.0],{}),([],{"y":1.0}),([],{"x":0.0}),([0.0],{"bad":1.0}),([0.0,1.0],{"bad":1.0}),([0.0],{"x":1.0}),([0.0],{"x":1.0,"y":2.0}),([],{"x":0.0,"y":1.0,"bad":2.0}),([],{"x":0.0,"bad":1.0}),([0.0],{"y":1.0})]
CASES += [([None],{}),(['1'],{}),([],{"x":None}),([],{"x":'1'}),([None,0.0],{}),([],{"x":0.0,"y":None}),([],{"x":0.0,"y":'1'}),([],{"x":{'kind':'huge_int'},"y":0.0})]

class OracleMidpointInvocationTests(unittest.TestCase):
    def test_backend_specific_keywords_and_complete_errors(self):
        for operation, names in (("rad_midp", ("x", "y")), ("deg_midp", ("x1", "x2")),
                                 ("difdegn", ("p1", "p2")), ("difdeg2n", ("p1", "p2")),
                                 ("difrad2n", ("p1", "p2"))):
            rename = dict(zip(("x", "y"), names, strict=True))
            calls = [(args, {rename.get(key, key): value for key, value in kwargs.items()})
                     for args, kwargs in CASES]
            if operation != "rad_midp":
                calls[2] = ([], {"x": 0.0, "y": 1.0})
            compare(self, sdk.ENGINE, operation, calls)


if __name__ == "__main__":
    unittest.main()
