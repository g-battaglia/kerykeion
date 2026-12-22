"""Compare complete public heliacal search models using the pinned Lib SDK."""

import unittest

from compatibility_paths import HELIACAL_FACTORY_BY_FACADE
from configuration_setter_sdk_support import CONFIGURE, reference as run_reference, sdk
from kerykeion.heliacal.factory import HeliacalFactory


CASES = [('Venus', 1), ('Mercury', 2)]
# Bind the application module to the same release as the admitted SDK facade.
FACTORY_IMPORT = f"factory_by_facade = {HELIACAL_FACTORY_BY_FACADE!r}\n" + """
source = Path(sys.argv[1]).resolve(strict=True)
factory_source = source / 'kerykeion/heliacal/factory.py'
if hashlib.sha256(factory_source.read_bytes()).hexdigest() != factory_by_facade[facade]:
    raise ValueError('Heliacal factory does not match the reference facade')
sys.path.insert(0, str(source))
import kerykeion.heliacal.factory as factory
from kerykeion.heliacal.factory import HeliacalFactory
assert Path(factory.__file__).resolve(strict=True) == factory_source
assert HeliacalFactory is factory.HeliacalFactory
"""
SEARCH = """
def models(factory, cases):
    for name, event in cases:
        model, = factory.search_events(
            2460310.5, (12.5, 41.9, 0.0), count=1, planets=[name], event_types=[event],
        )
        yield model.model_dump(mode='json')
"""
DRIVER = sdk.DRIVER + CONFIGURE + FACTORY_IMPORT + SEARCH + """
print(json.dumps(list(models(HeliacalFactory(), json.loads(sys.argv[2])))))
"""


class OracleHeliacalRawFactoryTests(unittest.TestCase):
    def test_two_complete_raw_models(self):
        _, expected = run_reference(self, 'libephemeris', CASES, DRIVER)
        namespace = {}
        exec(SEARCH, namespace)
        actual = namespace['models'](HeliacalFactory(), CASES)
        fields = floats = 0
        maximum = 0.0
        for model, reference in zip(actual, expected, strict=True):
            self.assertEqual(set(model), set(reference), 'canonical model schema mismatch')
            for key, original in reference.items():
                fields += 1
                self.assertIs(type(model[key]), type(original), 'field type mismatch: ' + key)
                if type(original) is float:
                    floats += 1
                    maximum = max(maximum, abs(model[key] - original))
                    self.assertLessEqual(abs(model[key] - original), 1e-9, 'strict model mismatch: ' + key)
                else:
                    self.assertEqual(model[key], original, 'field mismatch: ' + key)
        print(f'heliacal raw models={len(CASES)} scalar_fields={fields} float_words={floats} maximum_delta={maximum:.6e}')


if __name__ == '__main__':
    unittest.main()
