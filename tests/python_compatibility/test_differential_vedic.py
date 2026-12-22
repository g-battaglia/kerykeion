"""Public Vedic helpers and mutable public mansion data, without astronomy."""

import inspect
import json
import math
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from installed_charts_support import differential


def snapshot():
    import kerykeion.vedic as public
    from kerykeion.vedic import nakshatra_data as data, nakshatra_utils as utils

    result = {'public/declarations': {
        'exports': public.__all__,
        'callable_alias': public.calculate_nakshatra is utils.calculate_nakshatra,
        'table_alias': utils.NAKSHATRAS is data.NAKSHATRAS,
        'lord_alias': utils.get_dasha_lord is data.get_dasha_lord,
        'table': data.NAKSHATRAS,
        'spans': [data.NAKSHATRA_SPAN, data.PADA_SPAN],
        'signatures': [str(inspect.signature(data.get_dasha_lord)),
                       str(inspect.signature(utils.calculate_nakshatra))],
        'docs': [data.get_dasha_lord.__doc__, utils.calculate_nakshatra.__doc__],
    }}

    def placement(label, longitude):
        value = utils.calculate_nakshatra(longitude)
        result[label] = {'value': value, 'keys': list(value),
                         'types': [type(item).__name__ for item in value.values()]}

    for index in (-9223372036854775808, -1000, -28, -27, -10, -9, -1, 0, 1, 8, 9, 26, 27,
                  1000, 9223372036854775807):
        result['lord/' + str(index)] = data.get_dasha_lord(index)
    for value in (-370.0, -1e-16, -0.0, 0, 20.0, 45.0, 359.999, 360.0, 720.0, True):
        placement('longitude/' + repr(value), value)
    for quarter in range(108):
        degree = quarter * 360.0 / 108.0
        for label, value in [('boundary', degree), ('below', math.nextafter(degree, -math.inf)),
                             ('above', math.nextafter(degree, math.inf)),
                             ('middle', (quarter + 0.5) * 360.0 / 108.0)]:
            placement('quarter/' + str(quarter) + '/' + label, value)

    table = utils.NAKSHATRAS
    saved = list(table)
    try:
        table[0] = ('Mutable <&> mansion', 'Public deity')
        placement('table/mutated-first', 1.0)
        table[0] = ('Second public value', 'Different deity')
        placement('table/mutated-between-calls', 1.0)
        table[-1] = ('Mutable last mansion', 'Last deity')
        placement('table/mutated-last', 359.0)
    finally:
        table[:] = saved
    replacement = [('Replacement ' + str(index), deity)
                   for index, (_name, deity) in enumerate(saved)]
    with patch.object(utils, 'NAKSHATRAS', replacement):
        placement('table/replaced-consumed-alias', 1.0)
        placement('table/replaced-last', 359.0)
    with patch.object(data, 'NAKSHATRAS', replacement):
        placement('table/replaced-export-keeps-imported-alias', 1.0)
    for rows, longitude in (([], 0.0), (saved[:1], 1.0), (saved[:1], 359.0)):
        with patch.object(utils, 'NAKSHATRAS', rows):
            label = 'table/short/' + repr((len(rows), longitude))
            try:
                result[label] = utils.calculate_nakshatra(longitude)
            except Exception as error:
                result[label] = {'error': qualified_exception_class(type(error))}
    return result


class PublicVedicDifferential(unittest.TestCase):
    def test_typed_helpers_and_public_table_match_reference(self):
        def table_differences(reference):
            def placement(longitude, name=None):
                default = reference["longitude/0"] if longitude == 1.0 else reference["longitude/359.999"]
                if name is None:
                    return default
                return {**default, "value": {**default["value"], "nakshatra": name}}

            mutated_names = (
                ("mutated-first", 1.0, "Mutable <&> mansion"),
                ("mutated-between-calls", 1.0, "Second public value"),
                ("mutated-last", 359.0, "Mutable last mansion"),
                ("replaced-consumed-alias", 1.0, "Replacement 0"),
                ("replaced-last", 359.0, "Replacement 26"),
            )
            differences = {
                "table/" + label: (placement(longitude, name), placement(longitude))
                for label, longitude, name in mutated_names
            }
            for size, longitude in ((0, 0.0), (1, 359.0)):
                differences["table/short/" + repr((size, longitude))] = (
                    {"error": "builtins.IndexError"},
                    placement(1.0 if longitude == 0.0 else longitude)["value"],
                )
            return differences

        differential(self, Path(__file__), expected_differences=table_differences)


if __name__ == '__main__':
    if '--snapshot' in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        print(json.dumps(snapshot(), ensure_ascii=True))
    else:
        unittest.main()
