"""Raw horizon/event outputs against pinned Source Swiss, retained only in RAM."""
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
        for site in ((12.5,41.9,0.0),(-70.0,-33.0,1200.0)):
            for body in (0,1):
                for flags in (2,4):
                    for event in (1,2,4,8,1|256|512):
                        label=repr(('rise',day,site,body,flags,event))
                        results[label]=backend.ephe.rise_trans(day,body,event,site,900.0,-5.0,flags)
                    for method in range(6):
                        label=repr(('gauquelin',day,site,body,flags,method))
                        results[label]=backend.ephe.gauquelin_sector(day,body,method,site,900.0,-5.0,flags)
            for flag in (0,1,7):
                for pressure,temperature in ((0.0,0.0),(900.0,-5.0)):
                    label=repr(('azalt',day,site,flag,pressure,temperature))
                    results[label]=backend.ephe.azalt(day,flag,site,pressure,temperature,(270.0,10.0,1.0))
    # Active named/USER modes and raw setters must apply to the same sector call.
    for mode in ('LAHIRI','USER'):
        options={'zodiac_type':'Sidereal','sidereal_mode':mode}
        if mode=='USER':options.update(custom_ayanamsa_t0=2451545.0,custom_ayanamsa_ayan_t0=23.5)
        with backend.ephemeris_session(ephe_path=DATA,**options):
            results['sidereal/'+mode]=backend.ephe.gauquelin_sector(2451545.0,1,0,(12.5,41.9,1200.0),900.0,-5.0,32770|65536)
    # Real circumpolar status retains all native sentinel words, not a guessed event.
    results['absence']=backend.ephe.rise_trans(2451545.0,0,1,(12.5,89.0,0.0),0.0,0.0,2)
    return results


class EpheHorizonDifferential(unittest.TestCase):
    def test_all_raw_words_and_scoped_modes_match_source_swiss(self):
        sys.path.insert(0,str(ROOT))
        from tools.rust_core.differential import run_children
        source_python=SOURCE_PYTHON
        output=run_children({'source':[str(source_python),'-I','-B',str(Path(__file__).resolve()),'--snapshot',str(SOURCE)],
                             'candidate':[sys.executable,'-I','-B',str(Path(__file__).resolve()),'--snapshot']},
                            dict(os.environ,KERYKEION_BACKEND=real_backend(),KERYKEION_EPHE_PATH=DATA,SWISSEPH_EPHE_DIR=DATA),parallel=False)
        expected,actual=(json.loads(output[name]) for name in ('source','candidate'))
        self.assertEqual(set(expected),set(actual))
        self.assertEqual(len(expected),203)
        def same(left,right):
            if isinstance(left,list):return isinstance(right,list) and len(left)==len(right) and all(same(a,b) for a,b in zip(left,right))
            if isinstance(left,float):return isinstance(right,float) and ((math.isnan(left) and math.isnan(right)) or left.hex()==right.hex())
            return type(left) is type(right) and left==right
        for label in expected:
            with self.subTest(case=label):
                self.assertTrue(same(expected[label],actual[label]),'raw horizon component mismatch: '+label)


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
