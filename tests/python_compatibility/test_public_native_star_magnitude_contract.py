"""Compare native Lib catalog-only magnitude reads with the pinned SDK."""

import inspect
import json
import struct
import unittest

from compatibility_paths import SOURCE_PYTHON, real_backend, select_real_backend
from failures import qualified_exception_class
from kerykeion.ephemeris_backend import backend
from utc_sdk_support import LIB_PYTHON, run_lib_oracle


QUERIES = (
    "Sirius", "Dog Star", "Siri", "Sirius%", "Spica", ",alCMa", "wrong,alCMa",
    "1", "1suffix", "0", "", "unknown%", "²",
)
OPERATIONS = ("fixstar_mag", "fixstar2_mag")

def observe(call, query):
    try:
        magnitude, name = call(query)
    except Exception as error:
        return ["error", qualified_exception_class(type(error)),
                getattr(error, "star_id", None), getattr(error, "search_type", None)]
    return ["value", struct.pack(">d", magnitude).hex(), name]

SDK_WORKER = """
import struct
operations, queries = json.loads(sys.argv[2])
""" + inspect.getsource(observe) + """
print(json.dumps([
    [observe(getattr(ephe, name), query) for query in queries] for name in operations
]))
"""


@unittest.skipUnless(real_backend() == "libephemeris", "Lib catalog-only contract")
class PublicNativeStarMagnitudeTests(unittest.TestCase):
    def test_exact_catalog_values_and_errors_with_open_and_closed_owner(self):
        ephe = backend.ephe
        select_real_backend(ephe)
        self.addCleanup(ephe.reopen)
        expected = run_lib_oracle(
            LIB_PYTHON or str(SOURCE_PYTHON), SDK_WORKER, json.dumps((OPERATIONS, QUERIES)), timeout=45,
        )
        for closed in (False, True):
            if closed:
                ephe.close()
            for name, observations in zip(OPERATIONS, expected, strict=True):
                for query, reference in zip(QUERIES, observations, strict=True):
                    with self.subTest(closed=closed, operation=name, query=query):
                        self.assertEqual(observe(getattr(ephe, name), query), reference)
