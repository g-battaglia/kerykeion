"""Canonical public settings data and helpers against independent pinned Source."""
from __future__ import annotations
import ast
import contextlib
import importlib
import io
import json
import os
from pathlib import Path
import sys
import unittest
import warnings
from types import SimpleNamespace
from typing import get_args,get_origin
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import real_backend, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

ROOT=Path(__file__).resolve().parents[2]


def data(value):
    if isinstance(value,dict):return {'dict':[[data(key),data(item)] for key,item in value.items()]}
    if isinstance(value,list):return {'list':[data(item) for item in value]}
    if isinstance(value,tuple):return {'tuple':[data(item) for item in value]}
    if isinstance(value,(set,frozenset)):return {type(value).__name__:sorted(data(item) for item in value)}
    if get_origin(value) is not None:return {'origin':str(get_origin(value)),'args':[data(item) for item in get_args(value)]}
    return value


def snapshot():
    from kerykeion.settings import config_constants as constants,chart_defaults as charts,translations,loader
    from kerykeion.schemas import literals
    result={name:{} for name in ('declarations','builders','rules','translations')}
    for module in (constants,charts,literals):
        # Select public data names, not imported modules/types or private helpers.
        source=SOURCE_ROOT/Path('kerykeion')/Path(*module.__name__.split('.')[1:]).with_suffix('.py')
        for node in ast.parse(source.read_text()).body:
            targets=node.targets if isinstance(node,ast.Assign) else [node.target] if isinstance(node,ast.AnnAssign) else []
            for target in targets:
                if isinstance(target,ast.Name) and not target.id.startswith('_'):
                    result['declarations'][module.__name__+'.'+target.id]=data(getattr(module,target.id))
    result['declarations']['point-map-independent']=constants.STANDARD_PLANETS is not constants.POINT_NUMBER_MAP
    def observe(group,name,operation):
        with warnings.catch_warnings(record=True) as records:
            warnings.simplefilter('always')
            try:value={'result':data(operation())}
            except Exception as error:value={'error':qualified_exception_class(type(error))}
        value['warnings']=[[type(record.message).__name__,str(record.message)] for record in records]
        result[group][name]=value
    for name in ['Sun','Midpoint','Sun_Moon_Midpoint','Alpha_Star','\ud800_星']:
        observe('builders','glyph/'+ascii(name),lambda name=name:charts.resolve_glyph_id(name))
    with patch.object(charts,'KNOWN_GLYPH_NAMES',frozenset({'Custom','\ud800'})):
        for name in ['Sun','Custom','\ud800','Moon_Sun_Midpoint']:
            observe('builders','glyph-mutation/'+ascii(name),lambda name=name:charts.resolve_glyph_id(name))
    for kind,builder,names,base_name,color_name in [
        ('stars',charts.build_dynamic_fixed_star_settings,['Sun','Alpha_Star','Alpha_Star','\ud800_星'],'DYNAMIC_FIXED_STAR_SETTING_ID_BASE','DEFAULT_FIXED_STAR_COLOR'),
        ('midpoints',charts.build_dynamic_midpoint_settings,['Sun','Sun_Moon_Midpoint','Midpoint','\ud800_星_Midpoint'],'DYNAMIC_MIDPOINT_SETTING_ID_BASE','DEFAULT_MIDPOINT_COLOR')]:
        observe('builders',kind,lambda builder=builder,names=names:builder(names,[{'name':'Sun'}]))
        with patch.object(charts,base_name,3100),patch.object(charts,color_name,'custom ink'):
            observe('builders',kind+'/mutated',lambda builder=builder,names=names:builder(names,({'name':'Sun'},)))
    for text in ['', ' \t\n','\x1c\x1d\x1e\x1f','\u200b\u200d\u2060\ufeff','\u0301','\u20dd','\u00ad','\x00\x7f','\ue000','\u0378','\ud800','\u0903','\u115f','é星','\u0301Visible']:
        observe('rules','visible/'+ascii(text),lambda text=text:constants.has_visible_text(text))
    for kind in ['Solar','Lunar','Heliocentric','Lunar_Node_Crossing','unknown','',None]:
        observe('rules','return/'+str(kind),lambda kind=kind:constants.return_label_keys(SimpleNamespace(return_type=kind)))
    observe('rules','return/missing',lambda:constants.return_label_keys(object()))
    for perspective in ['Apparent Geocentric','True Geocentric','Topocentric','Heliocentric','unknown',None]:
        for value in [None,False,True]:
            observe('rules','diurnal/'+repr((perspective,value)),lambda perspective=perspective,value=value:
                constants.subject_states_a_diurnality(SimpleNamespace(perspective_type=perspective,is_diurnal=value)))
    with patch.object(constants,'EARTH_CENTRED_PERSPECTIVES',frozenset({'Custom'})):
        observe('rules','diurnal/mutated',lambda:constants.subject_states_a_diurnality(SimpleNamespace(perspective_type='Custom',is_diurnal=False)))
    custom = {'EN': {'first': 1, 'nested': {'x': 1, 'y': 2}, 'tuple': ([1], 2)},
              'XX': {'first': None, 'nested': {'x': 3}}}
    for index, overrides in enumerate([
        None,
        {},
        custom,
        {'EN': {'nested': {'x': 4, 'z': 5}, 'last': 6}},
        {'language_settings': {'XX': {'first': False}}},
    ]):
        observe('translations', f'load/{index}',
                lambda overrides=overrides: translations.load_language_settings(overrides))
        observe('translations', f'loader/{index}',
                lambda overrides=overrides: loader.load_settings_mapping(overrides))
        for language in ('EN', 'XX', 'unknown', ''):
            observe('translations', 'pair/' + repr((index, language)),
                    lambda language=language, overrides=overrides:
                        translations.load_language_pair(language, overrides))
    for value in (False, 0, '', [], {}, [1], {'k': 'v'}, '\ud800'):
        def identity(value=value):
            default = object()
            return [
                translations.get_translations('leaf', default, language_dict={'leaf': value}) is value,
                translations.get_translations('missing', default, language_dict={}) is default,
            ]
        observe('translations', 'lookup-identity/' + ascii(value), identity)
    observe('translations', 'fallback/none', lambda: translations.get_translations('info', '?', language='XX'))
    observe('translations', 'fallback/false',
            lambda: translations.get_translations('info', '?', language='XX', fallback_dict={'info': False}))
    observe('translations', 'fallback/empty',
            lambda: translations.get_translations('info', '?', language='XX', fallback_dict={'info': ''}))

    def independent():
        selected, english = translations.load_language_pair('unknown', custom)
        flags = [selected is not english, selected['nested'] is not english['nested'],
                 isinstance(selected['tuple'], tuple)]
        selected['tuple'][0].append(9)
        return flags + [english['tuple'][0] == [1], custom['EN']['tuple'][0] == [1]]

    observe('translations', 'copy/independent', independent)
    return result


class SettingsDifferential(unittest.TestCase):
    def compare(self,group):
        sys.path.insert(0,str(ROOT))
        from tools.rust_core.differential import run_children
        source_python=SOURCE_PYTHON
        outputs=run_children({'source':[str(source_python),'-B',str(Path(__file__).resolve()),'--snapshot',str(SOURCE_ROOT)],
            'candidate':[sys.executable,'-B',str(Path(__file__).resolve()),'--snapshot']},dict(os.environ,KERYKEION_BACKEND=real_backend()),parallel=False)
        source,candidate=[json.loads(outputs[name])[group] for name in ('source','candidate')]
        self.assertEqual(set(source),set(candidate))
        for name in source:
            with self.subTest(case=name):self.assertEqual(source[name],candidate[name])
    def test_public_tables_literals_values_and_order(self):self.compare('declarations')
    def test_public_dynamic_builders_and_mutable_defaults(self):self.compare('builders')
    def test_public_text_return_and_diurnality_rules(self):self.compare('rules')
    def test_public_translation_copies_aliases_and_fallback(self):self.compare('translations')


if __name__=='__main__':
    if len(sys.argv)>1 and sys.argv[1]=='--snapshot':
        if len(sys.argv)>2:
            sys.path.insert(0,str(ROOT))
            from tools.rust_core.differential import verify_source
            verify_source(Path(sys.argv[2]),SOURCE_REPOSITORY)
            sys.path.insert(0,sys.argv[2])
        with contextlib.redirect_stdout(io.StringIO()),contextlib.redirect_stderr(io.StringIO()):
            import kerykeion
            if len(sys.argv)==2:
                sys.path.insert(0, str(ROOT))
                from tools.run_python_tests import installed_native
                if installed_native() is None:
                    assert Path(kerykeion.__file__).resolve().is_relative_to(ROOT/'python')
            value=snapshot()
        if len(sys.argv)>2:verify_source(Path(sys.argv[2]),SOURCE_REPOSITORY)
        print(json.dumps(value,ensure_ascii=True))
    else:unittest.main()
