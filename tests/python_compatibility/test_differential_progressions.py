"""Public progression/solar-arc policy with the same supplied ephemeris on both sides.

Only scalar Swiss calendar services are real; positions and houses are invented
by the shared subject provider. Results stay in child pipes and RAM.
"""
from __future__ import annotations
import contextlib
import importlib
import io
import json
import logging
import os
from pathlib import Path
import sys
import unittest
import warnings
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import real_backend, EPHE_DIR, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

from installed_differential import installed_observations

ROOT = Path(__file__).resolve().parents[2]

def snapshot():
    sys.path.insert(0,str(Path(__file__).resolve().parent))
    from test_differential_subjects import SubjectEphe,subject_provider
    from kerykeion import AstrologicalSubjectFactory,SecondaryProgressionFactory,SolarArcFactory
    from kerykeion.ephemeris_backend import backend
    from kerykeion.secondary_progressions import factory,solar_arc
    import kerykeion.predictive.utils as predictive
    from kerykeion.schemas.models import KerykeionPointModel
    groups={key:{} for key in ('secondary','solar','directed','options','targets','errors','settings','callbacks')}
    calendar_forward,calendar_reverse=backend.ephe.julday,backend.ephe.revjul

    class Provider(SubjectEphe):
        def julday(self,*args):return calendar_forward(*args)
        def revjul(self,*args):return calendar_reverse(*args)
        def calc_ut(self,jd,body,flags=2):
            if self.fail:raise RuntimeError('supplied progression position failure')
            if body==-1:return (23.4,23.4,0.,0.,0.,0.),flags
            position=((jd-2451544.5)*(0.9 if body==0 else 2.0)+body*37.0)%360
            return (position,0.,1.25,0.9 if body==0 else 2.0,0.,0.),flags

    def canonical(value):
        if hasattr(type(value),'model_fields'):
            return {'type':type(value).__module__+'.'+type(value).__name__,
                    'fields':{name:canonical(getattr(value,name)) for name in type(value).model_fields},
                    'fields_set':sorted(value.model_fields_set)}
        if isinstance(value,(list,tuple)):return [canonical(item) for item in value]
        if isinstance(value,dict):return {key:canonical(item) for key,item in value.items()}
        return value

    def birth(**overrides):
        options=dict(name='Predictive',year=2000,month=1,day=3,hour=12,minute=30,seconds=17,
                     city='Manual',nation='XX',lng=12.5,lat=41.9,tz_str='Europe/Rome',online=False,
                     active_points=['Sun','Moon','Mercury','Ascendant','Medium_Coeli'])
        options.update(overrides)
        return AstrologicalSubjectFactory.from_birth_data(**options)

    def observe(group,case,call,**state):
        records=[]
        class Capture(logging.Handler):
            def emit(self,record):records.append([record.name,record.levelname,record.getMessage()])
        logger,handler=logging.getLogger(),Capture();old=logger.level
        logger.setLevel(logging.WARNING);logger.addHandler(handler)
        try:
            with subject_provider(Provider(**state)),warnings.catch_warnings(record=True) as emitted:
                warnings.simplefilter('always')
                try:result={'value':canonical(call())}
                except Exception as error:result={'error':qualified_exception_class(type(error))}
            result['logs']=records;result['warnings']=[[type(item.message).__name__,str(item.message)] for item in emitted]
            groups[group][case]=result
        finally:logger.removeHandler(handler);logger.setLevel(old)

    def compute(**options):return SecondaryProgressionFactory.compute(birth(),target_year=2026,**options)
    def full(**options):return SecondaryProgressionFactory.compute_full(birth(),target_year=2026,**options)
    def solar(**options):return SolarArcFactory.compute(birth(),target_year=2026,**options)
    observe('secondary','ordinary',compute)
    observe('secondary','named',lambda:compute(progressed_subject_name='Custom progression'))
    observe('secondary','full',full)
    for year in (-550,0,1,2000):
        for full_result in (False,True):
            method=SecondaryProgressionFactory.compute_full if full_result else SecondaryProgressionFactory.compute
            observe('secondary',f'calendar/{year}/{full_result}',lambda year=year,method=method:method(birth(year=year,tz_str='UTC'),target_year=year+20))
    for options in ({'zodiac_type':'Sidereal','sidereal_mode':'LAHIRI'},
                    {'active_points':['Ascendant'],'calculate_nakshatra':True},
                    {'calculate_dignities':True},{'calculate_local_space':True},
                    {'lng':-74.0,'tz_str':'America/New_York'}):
        observe('secondary','settings/'+repr(options),lambda options=options:SecondaryProgressionFactory.compute(birth(**options),target_year=2026))
    observe('solar','ordinary',solar)
    for active in (None,[],['Moon','Sun','Moon'],['Ascendant','Sun']):
        for enabled in (False,True):
            for operation in (full,solar):
                observe('options',f'{operation.__qualname__}/{active}/{enabled}',lambda operation=operation,active=active,enabled=enabled:operation(active_points=active,compute_aspects=enabled,aspects=['square','conjunction']))
    for strategy in ('max_explicit','min_explicit','sum','none'):
        for adjustments in ({'Sun':1.0,'Moon':-0.5},{'Sun':{'*':1.0,'conjunction':-0.5},'Moon':{'square':0.5}}):
            for operation in (full,solar):
                observe('options',f'{operation.__qualname__}/{strategy}/{adjustments}',lambda operation=operation,strategy=strategy,adjustments=adjustments:operation(point_orb_adjustments=adjustments,point_orb_adjustment_strategy=strategy))
    def directed():
        natal=birth(calculate_dignities=True,calculate_local_space=True)
        from kerykeion import MidpointFactory
        natal.active_midpoints=MidpointFactory.compute_active_midpoint_points(natal,['Sun_Moon'])
        before=canonical(natal)
        result=SolarArcFactory.compute_directed_subject(natal,target_year=2026)
        return [result,[result is not natal,result.sun is not natal.sun,canonical(natal)==before]]
    observe('directed','copy-fields-enrichment-midpoints',directed)
    observe('directed','retrograde-speed',lambda:SolarArcFactory.compute_directed_subject(birth(),target_year=1999))
    for target in ('2026-01-01T00:00:00Z','2026-01-01T01:30:00+01:30','-0500-01-01T12:34:17Z','0000-01-01T00:00:00Z','+12000-02-28T23:59:59+0130'):
        observe('targets',target,lambda target=target:SecondaryProgressionFactory.compute(birth(),target_iso_utc_datetime=target))
    for target in ('not-a-date','2026-01-01','2026-02-30T00:00:00Z','-0500-13-01T00:00:00Z'):
        observe('errors',target,lambda target=target:SecondaryProgressionFactory.compute(birth(),target_iso_utc_datetime=target))
    for operation in (SecondaryProgressionFactory.compute,SecondaryProgressionFactory.compute_full,SolarArcFactory.compute,SolarArcFactory.compute_directed_subject):
        for target in ({},{'target_year':2026,'target_iso_utc_datetime':'2026-01-01T00:00:00Z'}):
            observe('errors',operation.__qualname__+repr(target),lambda operation=operation,target=target:operation(birth(),**target))
    def missing(field,operation):
        natal=birth();setattr(natal,field,None)
        return operation(natal,target_year=2026)
    for field in ('julian_day','lng','lat','sun'):
        for operation in (SecondaryProgressionFactory.compute,SolarArcFactory.compute):
            observe('errors',f'{operation.__qualname__}/missing/{field}',lambda field=field,operation=operation:missing(field,operation))
    for operation in (full,solar):
        for options in ({'aspect_orb':-1.0},{'active_points':'Sun'},{'aspects':'conjunction'},
                        {'point_orb_adjustments':{'Unknown':{'square':1.0}}},
                        {'point_orb_adjustments':{'Sun':{'square':'wrong'}}},
                        {'point_orb_adjustments':{'Sun':1.0},'point_orb_adjustment_strategy':'wrong'}):
            observe('errors',operation.__qualname__+repr(options),lambda operation=operation,options=options:operation(**options))
        observe('options',operation.__qualname__+'/disabled-invalid-aspects',lambda operation=operation:operation(compute_aspects=False,active_points=[],aspects='conjunction',aspect_orb=-1.0,point_orb_adjustment_strategy='wrong'))
    def changed_settings():
        with patch.object(factory,'DAYS_PER_TROPICAL_YEAR',360.0),patch.object(predictive,'DEFAULT_PREDICTIVE_POINTS',['Moon','Sun']),patch.object(predictive,'DEFAULT_CHART_ASPECTS_SETTINGS',[{'name':'conjunction','degree':0,'orb':0.0},{'name':'square','degree':90,'orb':0.0}]):
            return [full(aspect_orb=4.0),solar(aspect_orb=4.0),SolarArcFactory.compute_directed_subject(birth(),target_year=2026)]
    observe('settings','public-tables',changed_settings)
    observe('callbacks','position-error',compute,fail=True)
    def calendar_failure():
        def failure(*_args):raise RuntimeError('supplied calendar failure')
        natal=birth()
        with patch.object(backend.ephe,'julday',failure):return SecondaryProgressionFactory.compute(natal,target_year=2026)
    observe('callbacks','calendar-error',calendar_failure)
    return groups


class ProgressionsDifferential(unittest.TestCase):
    def observations(self):
        file = Path(__file__).resolve()
        environment = dict(KERYKEION_BACKEND=real_backend(), KERYKEION_EPHE_PATH=EPHE_DIR,
                           SWISSEPH_EPHE_DIR=EPHE_DIR)
        with patch.dict(os.environ, environment):
            installed = installed_observations(self, file)
        if installed is not None:
            return installed

        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children, verify_source

        commands = {
            "source": [str(SOURCE_PYTHON), "-I", "-B", str(file), "--snapshot", str(SOURCE_ROOT)],
            "candidate": [sys.executable, "-I", "-B", str(file), "--snapshot"],
        }
        verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)
        observations = run_children(commands, dict(os.environ, **environment), parallel=False)
        verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)
        return json.loads(observations["source"]), json.loads(observations["candidate"])

    def compare(self, group):
        cls = type(self)
        if "source" not in vars(cls):
            cls.source, cls.candidate = self.observations()
        self.assertEqual(set(self.source[group]),set(self.candidate[group]))
        for case,value in self.source[group].items():
            with self.subTest(case=case):self.assertTrue(self.candidate[group][case]==value,f'Public progressions mismatch: {group}/{case}')
    def test_secondary_models_and_recasts(self):self.compare('secondary')
    def test_solar_arc_models(self):self.compare('solar')
    def test_directed_copy_and_declared_writes(self):self.compare('directed')
    def test_orbs_restrictions_and_disabled_options(self):self.compare('options')
    def test_civil_target_normalization(self):self.compare('targets')
    def test_kerykeion_errors(self):self.compare('errors')
    def test_public_mutable_settings(self):self.compare('settings')
    def test_captured_extension_failures(self):self.compare('callbacks')

if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--snapshot":
        library = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else ROOT / "python"
        sys.path.insert(0, str(library))
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion

            assert Path(kerykeion.__file__).resolve().is_relative_to(library)
            result = snapshot()
        print(json.dumps(result, ensure_ascii=False))
    else:
        unittest.main()
