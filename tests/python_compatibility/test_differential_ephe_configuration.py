"""Raw observer/sidereal outputs against pinned Source Swiss, retained only in RAM."""
from __future__ import annotations
import contextlib
import io
import json
import math
import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import prepare_differential_candidate, real_backend, select_real_backend, EPHE_DIR, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

ROOT=Path(__file__).resolve().parents[2]
SOURCE=SOURCE_ROOT
DATA=EPHE_DIR


def snapshot():
    from kerykeion.ephemeris_backend import backend
    if len(sys.argv)==2:
        select_real_backend(backend.ephe)
    backend.ephe.set_ephe_path(DATA)
    results={}
    for day in (2451545.0,2460310.5):
        for site in ((12.5,41.9,100.0),(-70.0,-33.0,1200.0)):
            for mode,epoch,offset in ((0,0.0,0.0),(1,0.0,0.0),(255,2451545.0,23.5)):
                backend.ephe.set_topo(*site)
                backend.ephe.set_sid_mode(mode,epoch,offset)
                for flags in (2|256,2|256|65536,2|256|65536|32768):
                    label=repr((day,site,mode,epoch,offset,flags))
                    results[label]=backend.ephe.calc_ut(day,1,flags)
    # These are separate public calls within an ordinary active context.
    with backend.ephemeris_session(ephe_path=DATA,zodiac_type='Sidereal',sidereal_mode='LAHIRI'):
        backend.ephe.set_sid_mode(0)
        results['manual-after-enter']=backend.ephe.calc_ut(2451545.0,1,2|256|65536)
    backend.ephe.set_sid_mode(0)
    with backend.ephemeris_session(ephe_path=DATA,zodiac_type='Sidereal',sidereal_mode='LAHIRI'):
        results['setup-after-prior-manual']=backend.ephe.calc_ut(2451545.0,1,2|256|65536)
    with backend.ephemeris_session(ephe_path=DATA,perspective_type='Topocentric',topo=(12.5,41.9,100.0)):
        backend.ephe.set_topo(-70.0,-33.0,1200.0)
        results['observer-after-enter']=backend.ephe.calc_ut(2451545.0,1,2|256|32768)
    backend.ephe.set_topo(-70.0,-33.0,1200.0)
    with backend.ephemeris_session(ephe_path=DATA,perspective_type='Topocentric',topo=(12.5,41.9,100.0)):
        results['observer-setup-after-prior-manual']=backend.ephe.calc_ut(2451545.0,1,2|256|32768)
    backend.reset_ephemeris_session()
    return results


class EpheConfigurationDifferential(unittest.TestCase):
    def test_raw_configuration_preserves_actual_source_swiss_results(self):
        sys.path.insert(0,str(ROOT))
        from tools.rust_core.differential import run_children
        source_python=SOURCE_PYTHON
        output=run_children({'source':[str(source_python),'-I','-B',str(Path(__file__).resolve()),'--snapshot',str(SOURCE)],
                             'candidate':[sys.executable,'-I','-B',str(Path(__file__).resolve()),'--snapshot']},
                            dict(os.environ,KERYKEION_BACKEND=real_backend(),KERYKEION_EPHE_PATH=DATA,SWISSEPH_EPHE_DIR=DATA),parallel=False)
        expected,actual=(json.loads(output[name]) for name in ('source','candidate'))
        self.assertEqual(set(expected),set(actual))
        self.assertEqual(len(expected),40)
        def same(left,right):
            if isinstance(left,list):return isinstance(right,list) and len(left)==len(right) and all(same(a,b) for a,b in zip(left,right))
            if isinstance(left,float):return isinstance(right,float) and left.hex()==right.hex()
            return type(left) is type(right) and left==right
        for label in expected:
            with self.subTest(case=label):
                self.assertTrue(same(expected[label],actual[label]),'raw configuration mismatch: '+label)


if __name__=='__main__':
    if len(sys.argv)>1 and sys.argv[1]=='--snapshot':
        sys.path.insert(0,str(ROOT))
        from tools.rust_core.differential import verify_source
        source=Path(sys.argv[2]) if len(sys.argv)>2 else None
        if source is not None:
            verify_source(source,SOURCE_REPOSITORY);sys.path.insert(0,str(source))
        else:
            prepare_differential_candidate()
        with contextlib.redirect_stdout(io.StringIO()),contextlib.redirect_stderr(io.StringIO()):result=snapshot()
        if source is not None:verify_source(source,SOURCE_REPOSITORY)
        print(json.dumps(result))
    else:unittest.main()
