"""Compare the public subject factory on matched pinned LEB inputs."""

import math
import os
from pathlib import Path
import unittest
from unittest.mock import patch

from compatibility_paths import LIB_SDK_BY_FACADE, sdk_backend_source_digest
from configuration_setter_sdk_support import SUBJECT_IMPORT, leb_reference, sdk
from kerykeion import AstrologicalSubjectFactory
from kerykeion.schemas.exceptions import KerykeionException


BIRTH = dict(name="Contract", year=2023, month=6, day=15, hour=14, minute=30,
             lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False,
             active_points=["Sun", "Moon"])

#: Wide case reuses the same instant without the two-body restriction so the
#: remaining base_core bodies resolve on both sides.
BIRTH_WIDE = dict(name="Contract", year=2023, month=6, day=15, hour=14,
                  minute=30, lng=12.5, lat=41.9, tz_str="Europe/Rome",
                  online=False)

#: Second instant: western hemisphere, summer noon (EDT, no DST fold), to
#: prove the wide differential is not tied to one civil instant or location.
BIRTH_WIDE_2 = dict(name="Contract", year=2010, month=7, day=4, hour=12,
                    minute=0, lng=-74.006, lat=40.714,
                    tz_str="America/New_York", online=False)

#: Sub-milliarcsecond gate; the served path agrees exactly, the gate guards
#: against silent drift without blessing a tolerance as acceptance.
MAX_DELTA_DEG = 1e-9

#: Wide differential scope: the Base core bodies, true node and all cusps.
WIDE_SNAKE = {"Sun": "sun", "Moon": "moon", "Mercury": "mercury",
              "Venus": "venus", "Mars": "mars", "Jupiter": "jupiter",
              "Saturn": "saturn", "Uranus": "uranus", "Neptune": "neptune",
              "Pluto": "pluto",
              "True_North_Lunar_Node": "true_north_lunar_node"}
WIDE_HOUSES = ("first_house", "second_house", "third_house", "fourth_house",
               "fifth_house", "sixth_house", "seventh_house", "eighth_house",
               "ninth_house", "tenth_house", "eleventh_house", "twelfth_house")

PROJECT = """
def project(subject, points, houses):
    output = {}
    for key, attribute in points.items():
        point = getattr(subject, attribute)
        assert point is not None, key
        output[key] = {
            'abs_pos': point.abs_pos, 'house': point.house, 'sign': str(point.sign),
        }
    output.update((house, getattr(subject, house).abs_pos) for house in houses)
    return output
"""
DRIVER = PROJECT + SUBJECT_IMPORT + """
birth, points, houses, mode = json.loads(sys.argv[2])
ephe.set_calc_mode('leb')
ephe.set_network_policy('sealed')
if mode != 'setup':
    ephe.set_precision_tier('base')
select_images(mode != 'file')
tier = ephe.get_precision_tier()
subject = AstrologicalSubjectFactory.from_birth_data(**birth)
print(json.dumps({
    'backend': BACKEND_NAME, 'libephemeris': ephe.__version__,
    'precision_tier': tier, 'factory_file': factory.__file__,
    'result': project(subject, points, houses),
}))
"""
_projection = {}
exec(PROJECT, _projection)
project = _projection['project']


class OracleLebParityTests(unittest.TestCase):
    def reference(self, birth, points, houses, mode):
        return leb_reference(self, (birth, points, houses, mode), DRIVER, timeout=300)

    def compare_subject(self, birth, points, houses, mode='file'):
        owner, oracle = self.reference(birth, points, houses, mode)
        resource = Path(os.environ.get('KERYKEION_LEB_FILE', str(sdk.DATA)))
        if mode == 'setup':
            owner.select_leb_setup(resource.parent, cache_bytes=0)
        elif mode == 'grouped':
            owner.select_leb_directory(resource.parent, 'base')
        self.assertEqual(owner.get_precision_tier(), oracle['precision_tier'])

        result = project(AstrologicalSubjectFactory.from_birth_data(**birth), points, houses)
        expected = oracle['result']
        self.assertEqual(list(result), list(expected))
        deltas = {}
        for key in result:
            with self.subTest(channel=key):
                actual, target = result[key], expected[key]
                if key in points:
                    self.assertEqual(actual['house'], target['house'])
                    self.assertEqual(actual['sign'], target['sign'])
                    actual, target = actual['abs_pos'], target['abs_pos']
                delta = abs(actual - target)
                deltas[key] = delta
                self.assertTrue(math.isfinite(delta))
                self.assertLessEqual(delta, MAX_DELTA_DEG)
        self.assertIsNone(owner.current_config)
        print(f'LEB {mode} year={birth["year"]}: coordinates={len(deltas)}, '
              f'max_delta_deg={max(deltas.values())}, '
              f'true_node_delta_deg={deltas.get("True_North_Lunar_Node")}')

    def test_oracle_identity(self):
        _, oracle = self.reference(BIRTH, {'Sun': 'sun', 'Moon': 'moon'}, (), 'file')
        self.assertEqual(oracle['backend'], 'libephemeris')
        self.assertEqual(oracle['libephemeris'], LIB_SDK_BY_FACADE[sdk_backend_source_digest(sdk.SOURCE)])
        self.assertEqual(Path(oracle['factory_file']).resolve(),
                         Path(sdk.SOURCE).resolve() / 'kerykeion/astrological_subject/factory.py')
        self.assertEqual(oracle['precision_tier'], 'base')

    def test_sun_moon_cusps_match_oracle(self):
        self.compare_subject(BIRTH, {'Sun': 'sun', 'Moon': 'moon'}, ('first_house', 'tenth_house'))

    def test_wide_bodies_all_cusps_match_oracle(self):
        self.compare_subject(BIRTH_WIDE, WIDE_SNAKE, WIDE_HOUSES)

    def test_second_instant_wide_bodies_all_cusps_match_oracle(self):
        self.compare_subject(BIRTH_WIDE_2, WIDE_SNAKE, WIDE_HOUSES)

    def test_file_only_chiron_selection_keeps_explicit_refusals(self):
        owner = sdk.backend.ephe
        self.addCleanup(sdk.backend.reset_ephemeris_session)
        self.addCleanup(owner.select_leb, os.environ.get('KERYKEION_LEB_FILE', str(sdk.DATA)))
        directory = Path(os.environ.get('KERYKEION_LEB_FILE', str(sdk.DATA))).parent
        owner.select_leb(str(directory / 'base_exotics.leb2'))
        with self.assertRaisesRegex(KerykeionException,
                                    r'^Cannot calculate Sun for JD 2460111\.0208333335: .*UnknownBody \{ body_id: 0 \}'):
            AstrologicalSubjectFactory.from_birth_data(**BIRTH_WIDE)
        with self.assertRaisesRegex(Exception, 'Is a directory'):
            owner.select_leb(str(directory))

    def test_grouped_base_chiron_matches_sealed_oracle(self):
        self.compare_subject(BIRTH_WIDE, {'Sun': 'sun', 'Moon': 'moon', 'Chiron': 'chiron'}, (), 'grouped')

    def test_discovered_cumulative_setup_matches_sealed_oracle(self):
        with patch.dict(os.environ):
            for key in ('LIBEPHEMERIS_PRECISION', 'LIBEPHEMERIS_DATA_DIR', 'KERYKEION_LEB_CONFIG'):
                os.environ.pop(key, None)
            self.compare_subject(BIRTH_WIDE, {'Sun': 'sun', 'Moon': 'moon', 'Chiron': 'chiron'},
                                 WIDE_HOUSES, 'setup')


if __name__ == '__main__':
    unittest.main(verbosity=2)
