"""Midpoint outputs, public settings, diagnostics and geometry versus pinned Source."""
from __future__ import annotations
import contextlib
import io
import json
import logging
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import real_backend, EPHE_DIR, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT
from installed_differential import installed_observations

ROOT=Path(__file__).resolve().parents[2]
def snapshot():
    from kerykeion.midpoints import factory
    from kerykeion.predictive import utils
    from kerykeion.aspects import utils as geometry_helpers
    from kerykeion.ephemeris_backend import backend
    from kerykeion.schemas.models import AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel
    fields=json.loads((ROOT/'validation/references/reference-chartdata/first_subject.json').read_text())
    groups={key:{} for key in ('pairs','activations','active','helpers','settings','errors','callbacks','identity')}
    def subject():
        model=AstrologicalSubjectModel.model_validate(fields)
        model.active_points=['Sun','Moon','Mars','True_North_Lunar_Node']
        for field,degree in [('sun',350.0),('moon',10.0),('mars',0.0),('true_north_lunar_node',90.0)]:
            getattr(model,field).abs_pos=degree
        return model
    def canonical(value):
        if hasattr(type(value),'model_fields'):
            return {'type':type(value).__module__+'.'+type(value).__name__,'fields':{name:canonical(getattr(value,name)) for name in type(value).model_fields},'fields_set':sorted(value.model_fields_set)}
        if isinstance(value,(list,tuple)):return [canonical(item) for item in value]
        if isinstance(value,dict):return {key:canonical(item) for key,item in value.items()}
        return value
    def observe(group,case,call):
        records=[]
        class Capture(logging.Handler):
            def emit(self,record):records.append([record.name,record.levelname,record.getMessage()])
        logger,handler=logging.getLogger(),Capture();level=logger.level
        logger.setLevel(logging.DEBUG);logger.addHandler(handler)
        try:
            try:result={'value':canonical(call())}
            except Exception as error:result={'error':qualified_exception_class(type(error))}
            result['logs']=records;groups[group][case]=result
        finally:logger.removeHandler(handler);logger.setLevel(level)
    for names in (None,[],['Sun'],['Moon','Sun','Moon'],['sun','SUN','moon','NoSuchPoint'],['Sun','Moon','Mars'],['True_North_Lunar_Node','Sun']):
        for enabled in (False,True):
            observe('pairs',f'{names}/{enabled}',lambda names=names,enabled=enabled:factory.MidpointFactory.compute(subject(),active_points=names,compute_aspects=enabled))
    for orb in (0.0,1.0,30.0):
        for aspects in (None,[],['conjunction'],['square','conjunction'],['not-an-aspect']):
            observe('activations',f'{orb}/{aspects}',lambda orb=orb,aspects=aspects:factory.MidpointFactory.compute(subject(),active_points=['Sun','Moon','Mars'],aspect_orb=orb,aspects=aspects))
    for positions in ((10.0,190.0),(350.0,10.0),(10.0,80.0)):
        model=subject();model.sun.abs_pos,model.moon.abs_pos=positions
        observe('pairs',str(positions),lambda model=model:factory.MidpointFactory.compute(model,active_points=['Sun','Moon'],compute_aspects=False))
    for pairs in ([],['Sun_Moon'],['Sun_Moon','Moon_Sun','Sun_Moon'],['Sun_True_North_Lunar_Node','True_North_Lunar_Node_Sun'],['No_Such','Sun_Moon','Sun_Sun']):
        observe('active',str(pairs),lambda pairs=pairs:factory.MidpointFactory.compute_active_midpoint_points(subject(),pairs))
    def repeated_actual_names():
        model=subject();model.sun.name=model.moon.name='A';model.mars.name='B_C'
        return factory.MidpointFactory.compute_active_midpoint_points(model,['A_B_C','B_C_A']),factory.MidpointFactory.compute(model,active_points=['Sun','Moon','Mars'])
    observe('active','actual-names-last-wins',repeated_actual_names)
    def coincident_houses():
        model=subject()
        for name in factory.HOUSE_FIELD_NAMES:getattr(model,name).abs_pos=0.0
        model.sun.abs_pos=10.;model.moon.abs_pos=80.
        return factory.MidpointFactory.compute_active_midpoint_points(model,['Sun_Moon'])
    observe('active','house-value-error',coincident_houses)
    for names in (None,[],['sun','SUN','moon'],['NoSuchPoint'],['first_house','Sun']):
        observe('helpers','points/'+str(names),lambda names=names:utils.gather_active_points(subject(),names))
    for names in (None,[],['square','conjunction'],['missing']):
        observe('helpers','aspects/'+str(names),lambda names=names:utils.build_aspect_settings(2.5,names))
    for kind in (CompositeSubjectModel,PlanetReturnModel):
        data=subject().model_dump()
        if kind is CompositeSubjectModel:data.update(first_subject=subject(),second_subject=subject(),composite_chart_type='Midpoint')
        else:data['return_type']='Solar'
        model=kind.model_validate(data)
        observe('pairs',kind.__name__,lambda model=model:factory.MidpointFactory.compute(model,active_points=['Sun','Moon','Mars']))
    def defaults():
        with patch.object(utils,'DEFAULT_PREDICTIVE_POINTS',('Moon','Sun','Mars')):
            return factory.MidpointFactory.compute(subject()),utils.gather_active_points(subject(),None)
    observe('settings','predictive-points',defaults)
    def table():
        with patch.object(utils,'DEFAULT_CHART_ASPECTS_SETTINGS',[{'name':'owned-opposition','degree':180},{'name':'owned-conjunction','degree':0}]):
            return factory.MidpointFactory.compute(subject(),aspect_orb=30.),utils.build_aspect_settings(2.,None)
    observe('settings','aspect-table-rebinding',table)
    def signs():
        with patch.object(factory,'SIGN_CODES',tuple(reversed(factory.SIGN_CODES))):
            return factory.MidpointFactory.compute(subject(),compute_aspects=False)
    observe('settings','sign-codes',signs)
    def house_order():
        with patch.object(factory,'HOUSE_FIELD_NAMES',tuple(reversed(factory.HOUSE_FIELD_NAMES))):
            return factory.MidpointFactory.compute_active_midpoint_points(subject(),['Sun_Moon'])
    observe('settings','house-fields',house_order)
    for active in ('Sun',['Sun',7],b'Sun'):
        observe('errors','active/'+repr(active),lambda active=active:factory.MidpointFactory.compute(subject(),active_points=active))
        observe('errors','gather/'+repr(active),lambda active=active:utils.gather_active_points(subject(),active))
    for orb in (-1.,float('nan'),float('inf')):
        observe('errors','orb/'+str(orb),lambda orb=orb:factory.MidpointFactory.compute(subject(),aspect_orb=orb))
    observe('errors','filter',lambda:factory.MidpointFactory.compute(subject(),aspects='square'))
    observe('errors','filter-before-orb',lambda:utils.build_aspect_settings(-1.,'square'))
    for names,enabled in (([],True),(['Sun'],True),(['Sun','Moon'],False)):
        observe('errors','unused/'+str((names,enabled)),lambda names=names,enabled=enabled:factory.MidpointFactory.compute(subject(),active_points=names,compute_aspects=enabled,aspect_orb=-1.,aspects='square'))
    class OwnedError(Exception):pass
    class Provider:
        def __init__(self,fail=False):self.calls=[];self.fail=fail
        def difdeg2n(self,first,second):
            self.calls.append([first,second])
            if self.fail:raise OwnedError('owned midpoint geometry')
            return (first-second+180.)%360.-180.
    def callbacks(fail=False):
        provider=Provider(fail)
        with patch.object(backend,'ephe',provider),patch.object(geometry_helpers,'difdeg2n',provider.difdeg2n):
            try:result={'value':canonical(factory.MidpointFactory.compute(subject(),active_points=['Sun','Moon','Mars']))}
            except Exception as error:result={'error':qualified_exception_class(type(error))}
        return result,provider.calls
    observe('callbacks','ordered-geometry',callbacks)
    observe('callbacks','actual-error',lambda:callbacks(True))
    def identity():
        model=subject();before=canonical(model)
        first=factory.MidpointFactory.compute(model);second=factory.MidpointFactory.compute(model)
        first[0].aspects_to_midpoint.append(factory.MidpointAspectModel(point_name='Owned',point_abs_pos=0.,aspect='conjunction',aspect_degrees=0,orb=0.))
        return before==canonical(model),len(first[0].aspects_to_midpoint)-len(second[0].aspects_to_midpoint),first[0] is second[0]
    observe('identity','independent-results',identity)
    return groups

class MidpointDifferential(unittest.TestCase):
    def compare(self, group):
        cls = type(self)
        if "source" not in vars(cls):
            cls.source, cls.candidate = self.observations()
        self.assertEqual(set(self.source[group]),set(self.candidate[group]))
        for case,value in self.source[group].items():
            with self.subTest(case=case):self.assertTrue(value==self.candidate[group][case],f'Public midpoint mismatch: {group}/{case}')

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
        output = run_children(commands, dict(os.environ, **environment), parallel=False)
        verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)
        return json.loads(output["source"]), json.loads(output["candidate"])

    def test_pair_order_shorter_arc_and_base_models(self):self.compare('pairs')
    def test_aspect_filters_orbs_and_third_points(self):self.compare('activations')
    def test_active_names_duplicates_and_houses(self):self.compare('active')
    def test_shared_predictive_helpers(self):self.compare('helpers')
    def test_public_mutable_configuration(self):self.compare('settings')
    def test_kerykeion_errors_and_empty_order(self):self.compare('errors')
    def test_capture_geometry_and_original_callback_error(self):self.compare('callbacks')
    def test_results_are_independent_and_inputs_unchanged(self):self.compare('identity')

if __name__=='__main__':
    if len(sys.argv)>1 and sys.argv[1]=='--snapshot':
        library = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else ROOT / "python"
        sys.path.insert(0, str(library))
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion

            assert Path(kerykeion.__file__).resolve().is_relative_to(library)
            result = snapshot()
        print(json.dumps(result, ensure_ascii=False))
    else:unittest.main()
