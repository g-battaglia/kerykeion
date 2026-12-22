"""Compare raw occultation exceptions without changing the SDK operands."""

import math
import struct

from eclipse_observer_oracle_support import EclipseObserverOracle
from utc_sdk_support import backend


class OccultInvocationOracle(EclipseObserverOracle):
    def lib_exception_classes(self, args, kwargs):
        body = args[1] if len(args) >= 2 else None
        if not kwargs and len(args) >= 2 and type(args[0]) in (int, float):
            if body == 1 or (body == "Sirius" and self.operation.endswith("_loc")):
                return backend.Error, "libephemeris.exceptions.Error"
            if body in (99999, 10001):
                return backend.IllegalBodyError, "libephemeris.exceptions.UnknownBodyError"
        positional_flags = (not kwargs and len(args) >= 4 and type(args[2]) is int
                            and -(1 << 31) <= args[2] < (1 << 31))
        if self.operation == "lun_occult_when_glob" and (positional_flags or kwargs == {"ecltype": 17}):
            mask = kwargs.get("ecltype", args[3] if len(args) > 3 else 0)
            if mask == 17 or (mask in (8, 32) and body not in (0, None)):
                return backend.Error, "libephemeris.exceptions.Error"
        return None

    def swiss_diagnostic(self, args, kwargs, actual, reference):
        if self.operation != 'lun_occult_where' or args != [2451545.0, 1] or kwargs:
            return False
        self.assertEqual(actual, {"error": "_native.NativeCalculationError", "warnings": []})
        self.assertEqual(reference['warnings'], [])
        kind, geography, attributes = reference['value'][1]
        self.assertEqual(kind, ['int', 0])
        for row, indexes in ((geography, [0, 1]), (attributes, [3, 4, 5, 6, 7])):
            self.assertEqual(
                [index for index, (_, word) in enumerate(row[1])
                 if not math.isfinite(struct.unpack('>d', bytes.fromhex(word))[0])],
                indexes,
            )
        return True
