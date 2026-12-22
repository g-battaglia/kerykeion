"""Public return policy with the same supplied typed ephemeris on both sides.

Only the existing Swiss calendar primitives are real. Crossing times, positions
and houses are synthetic; observations stay in child pipes and memory.
"""
from __future__ import annotations
import contextlib
import importlib
import io
import json
import logging
import math
import os
from pathlib import Path
import sys
import unittest
import warnings
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import prepare_differential_candidate, real_backend, EPHE_DIR, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

ROOT=Path(__file__).resolve().parents[2]

def snapshot():
    sys.path.insert(0,str(Path(__file__).resolve().parent))
    from test_differential_subjects import SubjectEphe,subject_provider
    from kerykeion import AstrologicalSubjectFactory,PlanetaryReturnFactory
    from kerykeion.ephemeris_backend import backend
    from kerykeion.planetary_returns import factory as returns
    import kerykeion.astrological_subject.factory as subjects
    calendar_forward,calendar_reverse=backend.ephe.julday,backend.ephe.revjul
    groups={name:{} for name in ('constructor','solar_lunar','heliocentric','nodes','dates','errors','settings','callbacks')}

    class Provider(SubjectEphe):
        def __init__(self,*,crossing_error=None,stuck=False,**state):
            super().__init__(**state)
            self.crossing_error=crossing_error;self.stuck=stuck
        def julday(self,*args):return calendar_forward(*args)
        def revjul(self,*args):return calendar_reverse(*args)
        def rate(self,body):return 1.0 if body==0 else 13.0 if body==1 else 0.5
        def calc_ut(self,jd,body,flags=2):
            if self.fail:raise RuntimeError('supplied return position failure')
            if body==-1:return (23.4,23.4,0.,0.,0.,0.),flags
            longitude=((jd-2451544.5)*self.rate(body)+body*37.0)%360.0
            latitude=math.sin((jd-2451544.5)*math.pi/10.0) if body==1 else 0.0
            return (longitude,latitude,1.25,self.rate(body),0.0,0.0),flags
        def crossing(self,body,target,start,flags,backwards):
            if self.crossing_error is not None:raise self.crossing_error('supplied return crossing failure')
            if self.stuck:return start
            current=self.calc_ut(start,body,flags)[0][0]
            distance=((current-target) if backwards else (target-current))%360.0
            return start+(-1.0 if backwards else 1.0)*distance/self.rate(body)
        def solcross_ut(self,target,start,flags=2,backwards=False):return self.crossing(0,target,start,flags,backwards)
        def mooncross_ut(self,target,start,flags=2,backwards=False):return self.crossing(1,target,start,flags,backwards)
        def helio_cross_ut(self,body,target,start,flags=2,backwards=False):return self.crossing(body,target,start,flags,backwards)
        def mooncross_node_ut(self,start,flags=2,backwards=False):
            if self.crossing_error is not None:raise self.crossing_error('supplied return crossing failure')
            distance=(start-2451544.5)%10.0
            result=start-distance if backwards else start+((10.0-distance)%10.0)
            return result,self.calc_ut(result,1,flags)[0][0],0.0

    def canonical(value):
        if hasattr(type(value),'model_fields'):
            return {'type':type(value).__module__+'.'+type(value).__name__,
                    'fields':{name:canonical(getattr(value,name)) for name in type(value).model_fields},
                    'fields_set':sorted(value.model_fields_set)}
        if isinstance(value,(list,tuple)):return [canonical(item) for item in value]
        if isinstance(value,dict):return {key:canonical(item) for key,item in value.items()}
        return value

    def birth(**options):
        arguments=dict(name='Return natal',year=2000,month=1,day=3,hour=12,minute=30,seconds=17,
                       city='Manual',nation='XX',lng=12.5,lat=41.9,tz_str='UTC',online=False,
                       active_points=['Sun','Moon','Mercury','Ascendant','Medium_Coeli'])
        arguments.update(options)
        return AstrologicalSubjectFactory.from_birth_data(**arguments)

    def factory(subject=None,**options):
        arguments=dict(lng=8.0,lat=45.0,tz_str='Europe/Rome',online=False)
        arguments.update(options)
        return PlanetaryReturnFactory(birth() if subject is None else subject,**arguments)

    def state(instance):
        return {name:canonical(getattr(instance,name)) for name in ('subject','online','cache_expire_after_days','altitude',
            'custom_ayanamsa_t0','custom_ayanamsa_ayan_t0','active_fixed_stars','calculate_dignities','calculate_nakshatra',
            'nakshatra_ayanamsa','calculate_gauquelin','calculate_nutation','calculate_local_space','geonames_username','city','nation','lng','lat','tz_str')}

    def observe(group,case,call,**settings):
        records=[]
        class Capture(logging.Handler):
            def emit(self,record):records.append([record.name,record.levelname,record.getMessage()])
        logger,handler=logging.getLogger(),Capture();previous=logger.level
        logger.setLevel(logging.WARNING);logger.addHandler(handler)
        try:
            provider=Provider(**settings)
            with contextlib.ExitStack() as cleanup,subject_provider(provider),warnings.catch_warnings(record=True) as emitted:
                for name in ('solcross_ut','mooncross_ut','helio_cross_ut','mooncross_node_ut'):
                    cleanup.enter_context(patch.object(backend.ephe,name,getattr(provider,name)))
                warnings.simplefilter('always')
                try:result={'value':canonical(call())}
                except Exception as error:result={'error':qualified_exception_class(type(error))}
            result['logs']=records;result['warnings']=[[type(item.message).__name__,str(item.message)] for item in emitted]
            groups[group][case]=result
        finally:logger.removeHandler(handler);logger.setLevel(previous)

    observe('constructor','ordinary',lambda:state(factory()))
    for options in ({'calculate_dignities':True},{'calculate_nakshatra':True},
                    {'calculate_nutation':True},{'calculate_local_space':True},
                    {'nakshatra_ayanamsa':None},{'nakshatra_ayanamsa':'RAMAN'},
                    {'active_fixed_stars':[]},{'cache_expire_after_days':-1}):
        observe('constructor',repr(options),lambda options=options:state(factory(**options)))
    for options in ({'calculate_dignities':True},{'calculate_nakshatra':True},
                    {'calculate_nutation':True},{'calculate_local_space':True}):
        observe('constructor','inherit/'+repr(options),lambda options=options:state(factory(birth(**options))))
    for kind in ('Solar','Lunar'):
        for backwards in (False,True):
            observe('solar_lunar',f'date/{kind}/{backwards}',lambda kind=kind,backwards=backwards:factory().next_return_from_date(2002,6,1,return_type=kind,backwards=backwards))
        observe('solar_lunar','year/'+kind,lambda kind=kind:factory().next_return_from_year(2002,kind))
        observe('solar_lunar','month/'+kind,lambda kind=kind:factory().next_return_from_month_and_year(2002,6,kind))
        def repeated(kind=kind):
            instance=factory();one=instance.next_return_from_iso_formatted_time('2002-06-01T12:34:56Z',kind)
            two=instance.next_return_from_iso_formatted_time(one.iso_formatted_utc_datetime,kind)
            return one,two,two.julian_day>one.julian_day
        observe('solar_lunar','reported-seed/'+kind,repeated)
    for natal_options in ({'zodiac_type':'Sidereal','sidereal_mode':'LAHIRI'},
                          {'perspective_type':'True Geocentric'},
                          {'perspective_type':'Topocentric','altitude':1200.0},
                          {'calculate_dignities':True},{'calculate_local_space':True}):
        observe('settings',repr(natal_options),lambda natal_options=natal_options:factory(birth(**natal_options)).next_return_from_date(2002,1,1,return_type='Solar'))
    for name in ('Mercury','Mars'):
        observe('heliocentric',name+'/date',lambda name=name:factory().next_heliocentric_return_from_date(name,2002,1,1))
        observe('heliocentric',name+'/year',lambda name=name:factory().next_heliocentric_return_from_year(name,2002))
        observe('heliocentric',name+'/iso',lambda name=name:factory().next_heliocentric_return_from_iso_formatted_time(name,'2002-01-01T00:00:00Z'))
        observe('heliocentric',name+'/direct',lambda name=name:factory().next_heliocentric_return(name,2452400.0,True))
    for label,operation in (
        ('direct',lambda instance:instance.next_lunar_node_crossing(2452400.0)),
        ('backward',lambda instance:instance.next_lunar_node_crossing(2452400.0,True)),
        ('date',lambda instance:instance.next_lunar_node_crossing_from_date(2002,1,1)),
        ('year',lambda instance:instance.next_lunar_node_crossing_from_year(2002)),
        ('iso',lambda instance:instance.next_lunar_node_crossing_from_iso_formatted_time('2002-01-01T00:00:00Z'))):
        observe('nodes',label,lambda operation=operation:operation(factory()))
    for value in ('2002-01-01','2002-01-01T00:00:00Z','2002-01-01T01:30:00+01:30','2002-01-01T00:00:00.999999Z',
                  'not-a-date','2002-02-30T00:00:00Z','0001-01-01T00:00:00+14:00','9999-12-31T23:59:59Z'):
        observe('dates',value,lambda value=value:factory().next_return_from_iso_formatted_time(value,'Solar'))
    for options in ({'online':False,'lng':None},{'online':False,'tz_str':''},
                    {'online':True,'city':None,'nation':'XX'},
                    {'online':True,'city':'Manual','nation':None},
                    {'nakshatra_ayanamsa':'wrong'},
                    {'nakshatra_ayanamsa':'USER','calculate_nakshatra':True}):
        observe('errors','constructor/'+repr(options),lambda options=options:factory(**options))
    for date in ((0,1,1),(2002,13,1),(2002,2,30),(2002,1,0)):
        observe('errors','date/'+repr(date),lambda date=date:factory().next_return_from_date(*date,return_type='Solar'))
    for name in ('Unknown','Sun','Moon'):
        observe('errors','heliocentric/'+name,lambda name=name:factory().next_heliocentric_return(name,2452400.0))
    for perspective in ('Heliocentric','Barycentric'):
        observe('errors',perspective,lambda perspective=perspective:factory(birth(perspective_type=perspective)).next_return_from_date(2002,1,1,return_type='Solar'))
    def sunless():
        natal=birth();natal.sun=None
        return factory(natal).next_return_from_date(2002,1,1,return_type='Solar')
    observe('errors','missing-sun',sunless)
    observe('errors','invalid-kind',lambda:factory().next_return_from_date(2002,1,1,return_type='wrong'))
    for error in (RuntimeError,ValueError,TypeError):
        for kind in ('Solar','Lunar'):
            observe('callbacks',f'{error.__name__}/{kind}',lambda kind=kind:factory().next_return_from_date(2002,1,1,return_type=kind),crossing_error=error)
    def rebound_table():
        with patch.object(subjects,'STANDARD_PLANETS',dict(subjects.STANDARD_PLANETS, Mars=2)):
            return factory().next_heliocentric_return_from_date('Mars',2002,1,1)
    observe('settings','public-body-table',rebound_table)
    def changed_receiver():
        instance=factory();instance.subject.name='Changed natal';instance.lng=-74.0
        instance.lat=40.7;instance.tz_str='America/New_York';instance.calculate_dignities=True
        return instance.next_return_from_date(2002,1,1,return_type='Solar')
    observe('settings','public-factory-fields',changed_receiver)
    return groups


class ReturnsDifferential(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        from tools.rust_core.differential import run_children
        commands={'source':[str(SOURCE_PYTHON),'-I','-B',str(Path(__file__).resolve()),'--snapshot',str(SOURCE_ROOT)],
                  'candidate':[sys.executable,'-I','-B',str(Path(__file__).resolve()),'--snapshot']}
        output=run_children(commands,dict(os.environ,KERYKEION_BACKEND=real_backend(),KERYKEION_EPHE_PATH=EPHE_DIR,SWISSEPH_EPHE_DIR=EPHE_DIR),parallel=False)
        cls.source,cls.candidate=(json.loads(output[name]) for name in ('source','candidate'))
    def compare(self,group):
        self.assertEqual(set(self.source[group]),set(self.candidate[group]))
        for case,value in self.source[group].items():
            with self.subTest(case=case):self.assertTrue(self.candidate[group][case]==value,f'Public return mismatch: {group}/{case}')
    def test_constructor_defaults_and_inheritance(self):self.compare('constructor')
    def test_solar_lunar_and_reported_seeds(self):self.compare('solar_lunar')
    def test_heliocentric_wrappers(self):self.compare('heliocentric')
    def test_lunar_node_wrappers(self):self.compare('nodes')
    def test_civil_seed_normalization(self):self.compare('dates')
    def test_kerykeion_errors(self):self.compare('errors')
    def test_public_mutable_settings_and_state(self):self.compare('settings')
    def test_captured_extension_errors(self):self.compare('callbacks')

if __name__=='__main__':
    if len(sys.argv)>1 and sys.argv[1]=='--snapshot':
        sys.path.insert(0,str(ROOT));source=Path(sys.argv[2]) if len(sys.argv)>2 else None
        if source is not None:
            from tools.rust_core.differential import verify_source
            verify_source(source,SOURCE_REPOSITORY);sys.path.insert(0,str(source))
        else:
            prepare_differential_candidate()
        with contextlib.redirect_stdout(io.StringIO()),contextlib.redirect_stderr(io.StringIO()):result=snapshot()
        if source is not None:verify_source(source,SOURCE_REPOSITORY)
        print(json.dumps(result,ensure_ascii=False))
    else:unittest.main()
