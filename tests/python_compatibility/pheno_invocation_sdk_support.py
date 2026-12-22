"""Full phenomena results and diagnostics with matched configuration."""

import math
import struct
import warnings

from ayanamsa_sdk_support import OBSERVE
from configuration_setter_sdk_support import CONFIGURE, reference, sdk

PROTOCOL = OBSERVE.replace("return 2", "return 1").replace(
    'return ["float", struct.pack(">d", value).hex()]',
    'return ["float", "nan" if math.isnan(value) else struct.pack(">d", value).hex()]',
)
DRIVER = sdk.DRIVER + CONFIGURE + "import math, struct\n" + PROTOCOL + """
print(json.dumps([observe(ephe, sys.argv[6], args, kwargs)
                  for args, kwargs in json.loads(sys.argv[2])]))
"""
_context = {
    "math": math,
    "struct": struct,
    "warnings": warnings,
    "qualified_exception_class": sdk.qualified_exception_class,
}
exec(PROTOCOL, _context)
observe = _context["observe"]


def compare(test, engine, operation, cases):
    owner, records = reference(test, engine, cases, DRIVER, operation, analytical=False)
    for (args, kwargs), expected in zip(cases, records, strict=True):
        with test.subTest(engine=engine, operation=operation, args=args, kwargs=kwargs):
            actual = observe(owner, operation, args, kwargs)
            if "value" in expected:
                kind, words = expected["value"]
                test.assertEqual(kind, "tuple")
                test.assertEqual(len(words), 20)
                test.assertTrue(all(kind == "float" for kind, _ in words))
            test.assertEqual(actual, expected)
    print(f"{engine} {operation} cases={len(cases)}")
