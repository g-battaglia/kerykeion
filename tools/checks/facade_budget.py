"""Check facade delegation and keyword names without importing Kerykeion.

Python uses its AST. Rust uses comment/string-aware lexical item boundaries;
this is a static regression gate, not a Rust type checker or a runtime callback
counter. Core inventory entries name the actual opaque host interfaces and
their generic consumers; an unrelated generic backend/renderer is not a hit.
"""

from __future__ import annotations

import argparse
import ast
from copy import copy
from collections import Counter, defaultdict
from pathlib import Path
import re
import json
import os
import sys
import sysconfig

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.checks.facade_signatures import scan_native

ROOT = Path(__file__).resolve().parents[2]

# A future exception must identify ONE path/symbol/rule and its exact executable AST.
# Nothing in the existing host-object implementation is grandfathered in.
# Values: {"reason": nonempty str, "template": one complete Python statement}.
ALLOWLIST: dict[tuple[str, str, str], dict[str, str]] = {
    ('python/kerykeion/ephemeris_backend/coverage.py', 'clear_coverage_cache', 'not_native_delegate'): {
        "reason": "The public compatibility hook is a no-op because the facade keeps no cache.",
        "template": "def clear_coverage_cache() -> None:\n    'Compatibility hook.'",
    },
    ('python/kerykeion/ephemeris_backend/coverage.py', 'get_body_coverage', 'not_native_delegate'): {
        "reason": "Call the documented backend adapter inside its shared configuration lock.",
        "template": "def get_body_coverage(body_id: int, jd: float):\n    with EPHEMERIS_LOCK:\n        return ephe.get_body_coverage(body_id, jd)",
    },
    ('python/kerykeion/charts/drawer.py', 'BaseChartRenderer.setup_wheel', 'not_native_delegate'): {
        "reason": 'Call the public circles override before emitting the native classic wheel geometry.',
        "template": 'def setup_wheel(self, template_dict: dict) -> None:\n    self.setup_circles(template_dict)\n    return _native.drawer_render_wheel(drawer=self.drawer, fields=template_dict)',
    },
    ('python/kerykeion/settings/translation_strings.py', '<module>', 'python_control_or_state'): {
        "reason": "Expose only the existing translations table in the public module.",
        "template": "del _native",
    },
    ('python/kerykeion/schemas/models.py', 'SubscriptableBaseModel.__getitem__', 'not_native_delegate'): {
        "reason": "Keep canonical Python field behavior and return the validated model.",
        "template": 'def __getitem__(self, key):\n    return getattr(self, key)',
    },
    ('python/kerykeion/schemas/models.py', 'SubscriptableBaseModel.__setitem__', 'not_native_delegate'): {
        "reason": "Keep canonical Python field behavior and return the validated model.",
        "template": 'def __setitem__(self, key, value):\n    setattr(self, key, value)',
    },
    ('python/kerykeion/schemas/models.py', 'SubscriptableBaseModel.__delitem__', 'not_native_delegate'): {
        "reason": "Keep canonical Python field behavior and return the validated model.",
        "template": 'def __delitem__(self, key):\n    delattr(self, key)',
    },
    ('python/kerykeion/schemas/models.py', 'SubscriptableBaseModel.get', 'not_native_delegate'): {
        "reason": "Keep canonical Python field behavior and return the validated model.",
        "template": 'def get(self, key, default=None):\n    return getattr(self, key, default)',
    },
    ('python/kerykeion/schemas/models.py', 'VoidOfCourseAspectModel._validate_voc_aspect_degrees', 'not_native_delegate'): {
        "reason": "Keep canonical Python field behavior and return the validated model.",
        "template": "@model_validator(mode='after')\ndef _validate_voc_aspect_degrees(self) -> 'VoidOfCourseAspectModel':\n    _native.model_void_aspect(aspect=self.aspect, aspect_degrees=self.aspect_degrees)\n    return self",
    },
    ('python/kerykeion/schemas/models.py', 'AstrologicalBaseModel._validate_user_ayanamsa', 'not_native_delegate'): {
        "reason": "Keep canonical Python field behavior and return the validated model.",
        "template": "@model_validator(mode='after')\ndef _validate_user_ayanamsa(self) -> 'AstrologicalBaseModel':\n    _native.model_ayanamsa(zodiac_type=self.zodiac_type, sidereal_mode=self.sidereal_mode, custom_ayanamsa_t0=self.custom_ayanamsa_t0, custom_ayanamsa_ayan_t0=self.custom_ayanamsa_ayan_t0)\n    return self",
    },
    ('python/kerykeion/schemas/models.py', 'CompositeSubjectModel._davison_charts_carry_no_house_frame', 'not_native_delegate'): {
        "reason": "Keep canonical Python field behavior and return the validated model.",
        "template": "@model_validator(mode='after')\ndef _davison_charts_carry_no_house_frame(self) -> 'CompositeSubjectModel':\n    _native.model_composite_frame(composite_chart_type=self.composite_chart_type, house_anchor=self.house_anchor, house_frame=self.house_frame)\n    return self",
    },
    ('python/kerykeion/schemas/models.py', 'SolarPhaseThresholdsModel._thresholds_must_widen_outwards', 'not_native_delegate'): {
        "reason": "Keep canonical Python field behavior and return the validated model.",
        "template": "@model_validator(mode='after')\ndef _thresholds_must_widen_outwards(self) -> 'SolarPhaseThresholdsModel':\n    _native.model_solar_thresholds(cazimi_deg=self.cazimi_deg, combust_deg=self.combust_deg, under_beams_deg=self.under_beams_deg)\n    return self",
    },
    ('python/kerykeion/composite_subject/factory.py', 'CompositeSubjectFactory.__init__', 'not_native_delegate'): {
        "reason": "Keep the declared composite object contract or project native calculation fields.",
        "template": "def __init__(self, first_subject: AstrologicalSubjectModel, second_subject: AstrologicalSubjectModel, chart_name: Union[str, None]=None, house_anchor: CompositeHouseAnchor='auto'):\n    update = _native.composite_init_typed(first=first_subject, second=second_subject, name=chart_name, house_anchor=house_anchor)\n    self.__dict__.update(update.fields)\n    return update.finish()",
    },
    ('python/kerykeion/composite_subject/factory.py', 'CompositeSubjectFactory._composite_inputs', 'not_native_delegate'): {
        "reason": "Keep the declared composite object contract or project native calculation fields.",
        "template": "def _composite_inputs(self):\n    return {'first': self.first_subject, 'second': self.second_subject, 'name': self.name, 'active_points': self.active_points, 'chart_type': self.composite_chart_type, 'house_anchor': self.house_anchor, 'configuration': {'zodiac_type': self.zodiac_type, 'sidereal_mode': self.sidereal_mode, 'custom_ayanamsa_t0': self.custom_ayanamsa_t0, 'custom_ayanamsa_ayan_t0': self.custom_ayanamsa_ayan_t0, 'houses_system_identifier': self.houses_system_identifier, 'houses_system_name': self.houses_system_name, 'perspective_type': self.perspective_type, 'houses_names_list': self.houses_names_list}}",
    },
    ('python/kerykeion/composite_subject/factory.py', 'CompositeSubjectFactory._composite_inputs', 'private_function'): {
        "reason": "Keep the declared composite object contract or project native calculation fields.",
        "template": "def _composite_inputs(self):\n    return {'first': self.first_subject, 'second': self.second_subject, 'name': self.name, 'active_points': self.active_points, 'chart_type': self.composite_chart_type, 'house_anchor': self.house_anchor, 'configuration': {'zodiac_type': self.zodiac_type, 'sidereal_mode': self.sidereal_mode, 'custom_ayanamsa_t0': self.custom_ayanamsa_t0, 'custom_ayanamsa_ayan_t0': self.custom_ayanamsa_ayan_t0, 'houses_system_identifier': self.houses_system_identifier, 'houses_system_name': self.houses_system_name, 'perspective_type': self.perspective_type, 'houses_names_list': self.houses_names_list}}",
    },
    ('python/kerykeion/composite_subject/factory.py', 'CompositeSubjectFactory.__str__', 'not_native_delegate'): {
        "reason": "Keep the declared composite object contract or project native calculation fields.",
        "template": "def __str__(self):\n    return f'Composite Chart Data for {self.name}'",
    },
    ('python/kerykeion/composite_subject/factory.py', 'CompositeSubjectFactory.__repr__', 'not_native_delegate'): {
        "reason": "Keep the declared composite object contract or project native calculation fields.",
        "template": "def __repr__(self):\n    return f'Composite Chart Data for {self.name}'",
    },
    ('python/kerykeion/composite_subject/factory.py', 'CompositeSubjectFactory.__eq__', 'not_native_delegate'): {
        "reason": "Keep the declared composite object contract or project native calculation fields.",
        "template": 'def __eq__(self, other):\n    if not isinstance(other, CompositeSubjectFactory):\n        return NotImplemented\n    return _native.composite_eq_typed(left=(self.first_subject, self.second_subject, self.name, self.house_anchor), right=(other.first_subject, other.second_subject, other.name, other.house_anchor))',
    },
    ('python/kerykeion/composite_subject/factory.py', 'CompositeSubjectFactory.__hash__', 'not_native_delegate'): {
        "reason": "Keep the declared composite object contract or project native calculation fields.",
        "template": 'def __hash__(self):\n    return hash((self.first_subject.name, self.first_subject.julian_day, self.second_subject.name, self.second_subject.julian_day, self.name, self.house_anchor))',
    },
    ('python/kerykeion/composite_subject/factory.py', 'CompositeSubjectFactory.__copy__', 'not_native_delegate'): {
        "reason": "Keep the declared composite object contract or project native calculation fields.",
        "template": 'def __copy__(self):\n    return CompositeSubjectFactory(self.first_subject, self.second_subject, self.name, house_anchor=self.house_anchor)',
    },
    ('python/kerykeion/composite_subject/factory.py', 'CompositeSubjectFactory.__setitem__', 'not_native_delegate'): {
        "reason": "Keep the declared composite object contract or project native calculation fields.",
        "template": 'def __setitem__(self, key, value):\n    setattr(self, key, value)',
    },
    ('python/kerykeion/composite_subject/factory.py', 'CompositeSubjectFactory.__getitem__', 'not_native_delegate'): {
        "reason": "Keep the declared composite object contract or project native calculation fields.",
        "template": 'def __getitem__(self, key):\n    return getattr(self, key)',
    },
    ('python/kerykeion/composite_subject/factory.py', 'CompositeSubjectFactory.get_midpoint_composite_subject_model', 'not_native_delegate'): {
        "reason": "Keep the declared composite object contract or project native calculation fields.",
        "template": 'def get_midpoint_composite_subject_model(self):\n    calculation = _native.composite_midpoint_typed(inputs=self._composite_inputs())\n    self.__dict__.update(calculation.fields)\n    return calculation.finish()',
    },
    ('python/kerykeion/relationship_score/factory.py', 'RelationshipScoreFactoryV1._SubjectField', 'private_class'): {
        "reason": "Expose the same readable and writable native subject descriptors.",
        "template": 'class _SubjectField:\n\n    def __init__(self, field):\n        self.field = field\n\n    def __get__(self, factory, owner=None):\n        if factory is None:\n            return self\n        return getattr(factory._state, self.field)\n\n    def __set__(self, factory, subject):\n        setattr(factory._state, self.field, subject)',
    },
    ('python/kerykeion/relationship_score/factory.py', 'RelationshipScoreFactoryV1._SubjectField.__init__', 'not_native_delegate'): {
        "reason": "Expose the same readable and writable native subject descriptors.",
        "template": 'def __init__(self, field):\n    self.field = field',
    },
    ('python/kerykeion/relationship_score/factory.py', 'RelationshipScoreFactoryV1._SubjectField.__get__', 'not_native_delegate'): {
        "reason": "Expose the same readable and writable native subject descriptors.",
        "template": 'def __get__(self, factory, owner=None):\n    if factory is None:\n        return self\n    return getattr(factory._state, self.field)',
    },
    ('python/kerykeion/relationship_score/factory.py', 'RelationshipScoreFactoryV1._SubjectField.__set__', 'not_native_delegate'): {
        "reason": "Expose the same readable and writable native subject descriptors.",
        "template": 'def __set__(self, factory, subject):\n    setattr(factory._state, self.field, subject)',
    },
    ('python/kerykeion/relationship_score/factory.py', 'RelationshipScoreFactoryV1.first_subject', 'initialization_logic'): {
        "reason": "Expose the same readable and writable native subject descriptors.",
        "template": "first_subject = _SubjectField('first_subject')",
    },
    ('python/kerykeion/relationship_score/factory.py', 'RelationshipScoreFactoryV1.second_subject', 'initialization_logic'): {
        "reason": "Expose the same readable and writable native subject descriptors.",
        "template": "second_subject = _SubjectField('second_subject')",
    },
    ('python/kerykeion/relationship_score/factory.py', 'RelationshipScoreFactoryV1.get_relationship_score', 'computed_native_argument'): {
        "reason": "Forward prepared state and the named mutable V1 settings to the score binding.",
        "template": 'def get_relationship_score(self):\n    return _native.relationship_score_compute(factory=self, state=self._state, major=self.use_only_major_aspects, major_aspects=self.MAJOR_ASPECTS, score_mapping=self.SCORE_MAPPING, destiny_sign_points=DESTINY_SIGN_POINTS, high_precision_orbit_threshold=HIGH_PRECISION_ORBIT_THRESHOLD, major_points_high_precision=MAJOR_ASPECT_POINTS_HIGH_PRECISION, major_points_standard=MAJOR_ASPECT_POINTS_STANDARD, minor_points=MINOR_ASPECT_POINTS, sun_ascendant_points=SUN_ASCENDANT_ASPECT_POINTS, moon_ascendant_points=MOON_ASCENDANT_ASPECT_POINTS, venus_mars_points=VENUS_MARS_ASPECT_POINTS)',
    },
    ('python/kerykeion/relationship_score/factory.py', 'RelationshipScoreFactory.get_relationship_score', 'computed_native_argument'): {
        "reason": "Forward prepared state and the named mutable V1 settings to the score binding.",
        "template": 'def get_relationship_score(self):\n    return _native.relationship_score_compute_selected(factory=self, state=self._state, major_aspects=self.MAJOR_ASPECTS, score_mapping=self.SCORE_MAPPING, settings=(DESTINY_SIGN_POINTS, HIGH_PRECISION_ORBIT_THRESHOLD, MAJOR_ASPECT_POINTS_HIGH_PRECISION, MAJOR_ASPECT_POINTS_STANDARD, MINOR_ASPECT_POINTS, SUN_ASCENDANT_ASPECT_POINTS, MOON_ASCENDANT_ASPECT_POINTS, VENUS_MARS_ASPECT_POINTS))',
    },
    ('python/kerykeion/ephemeris_backend/backend.py', 'ConfigurationError.__init__', 'not_native_delegate'): {
        "reason": "Keep the declared exception fields and their public representation.",
        "template": 'def __init__(self, message: str, missing_config: Optional[str]=None, suggestion: Optional[str]=None):\n    Exception.__init__(self, message)\n    self.message = message\n    self.missing_config = missing_config\n    self.suggestion = suggestion',
    },
    ('python/kerykeion/ephemeris_backend/backend.py', 'ConfigurationError.__str__', 'not_native_delegate'): {
        "reason": "Keep the declared exception fields and their public representation.",
        "template": 'def __str__(self) -> str:\n    return self.message',
    },
    ('python/kerykeion/ephemeris_backend/backend.py', 'ConfigurationError.__repr__', 'not_native_delegate'): {
        "reason": "Keep the declared exception fields and their public representation.",
        "template": "def __repr__(self) -> str:\n    return f'{type(self).__name__}({self.message!r}, missing_config={self.missing_config!r}, suggestion={self.suggestion!r})'",
    },
    ('python/kerykeion/ephemeris_backend/backend.py', 'SPKRequiredError.__init__', 'not_native_delegate'): {
        "reason": "Keep the declared exception fields and their public representation.",
        "template": 'def __init__(self, message: str, body_id: Optional[int]=None, body_name: Optional[str]=None):\n    message, body_id, body_name = _native.ephe_spk_error_fields(message=message, body_id=body_id, body_name=body_name)\n    Exception.__init__(self, message)\n    self.message = message\n    self.body_id = body_id\n    self.body_name = body_name',
    },
    ('python/kerykeion/ephemeris_backend/backend.py', 'UnknownBodyError.__init__', 'not_native_delegate'): {
        "reason": "Keep the declared exception fields and their public representation.",
        "template": 'def __init__(self, message: str, body_id: Any=None):\n    Exception.__init__(self, message)\n    self.body_id = body_id\n    self.message = message',
    },
    ('python/kerykeion/ephemeris_backend/backend.py', 'UnknownBodyError.__str__', 'not_native_delegate'): {
        "reason": "Keep the declared exception fields and their public representation.",
        "template": 'def __str__(self) -> str:\n    return self.message',
    },
    ('python/kerykeion/ephemeris_backend/backend.py', 'UnknownBodyError.__repr__', 'not_native_delegate'): {
        "reason": "Keep the declared exception fields and their public representation.",
        "template": "def __repr__(self) -> str:\n    return f'{type(self).__name__}({self.message!r}, body_id={self.body_id!s})'",
    },
    ('python/kerykeion/ephemeris_backend/backend.py', 'StarNotFoundError.__init__', 'not_native_delegate'): {
        "reason": "Keep the declared exception fields and their public representation.",
        "template": 'def __init__(self, message: str, star_id: Any=None, search_type: Any=None):\n    Exception.__init__(self, message)\n    self.message = message\n    self.star_id = star_id\n    self.search_type = search_type',
    },
    ('python/kerykeion/ephemeris_backend/backend.py', 'StarNotFoundError.__str__', 'not_native_delegate'): {
        "reason": "Keep the declared exception fields and their public representation.",
        "template": 'def __str__(self) -> str:\n    return self.message',
    },
    ('python/kerykeion/ephemeris_backend/backend.py', 'StarNotFoundError.__repr__', 'not_native_delegate'): {
        "reason": "Keep the declared exception fields and their public representation.",
        "template": "def __repr__(self) -> str:\n    return f'{type(self).__name__}({self.message!r}, star_id={self.star_id!r}, search_type={self.search_type!r})'",
    },
    ('python/kerykeion/ephemeris_backend/backend.py', 'CoordinateError.__init__', 'not_native_delegate'): {
        "reason": "Keep the declared exception fields and their public representation.",
        "template": 'def __init__(self, message: str, coordinate_name: Any=None, value: Any=None, min_value: Any=None, max_value: Any=None):\n    Exception.__init__(self, message)\n    self.message = message\n    self.coordinate_name = coordinate_name\n    self.value = value\n    self.min_value = min_value\n    self.max_value = max_value',
    },
    ('python/kerykeion/ephemeris_backend/backend.py', 'CoordinateError.__str__', 'not_native_delegate'): {
        "reason": "Keep the declared exception fields and their public representation.",
        "template": 'def __str__(self) -> str:\n    return self.message',
    },
    ('python/kerykeion/ephemeris_backend/backend.py', 'CoordinateError.__repr__', 'not_native_delegate'): {
        "reason": "Keep the declared exception fields and their public representation.",
        "template": "def __repr__(self) -> str:\n    return f'{type(self).__name__}({self.message!r}, coordinate_name={self.coordinate_name!r}, value={self.value!s}, min_value={self.min_value!s}, max_value={self.max_value!s})'",
    },
    ('python/kerykeion/schemas/exceptions.py', 'KerykeionException.__init__', 'not_native_delegate'): {
        "reason": "Keep the declared exception fields and their public representation.",
        "template": 'def __init__(self, message):\n    Exception.__init__(self, message)',
    },
    ('python/kerykeion/astrological_subject/factory.py', 'LocationData.fetch_from_geonames', 'not_native_delegate'): {
        "reason": "Publish typed field updates, including those made before a validation failure.",
        "template": 'def fetch_from_geonames(self, username: str, cache_expire_after_days: int) -> None:\n    update = _native.subject_location_fetch_typed(city=self.city, nation=self.nation, username=username, days=cache_expire_after_days, default_cache=FetchGeonames.default_cache_name)\n    self.__dict__.update(update.fields)\n    return update.check()',
    },
    ('python/kerykeion/astrological_subject/factory.py', 'LocationData.prepare_for_calculation', 'not_native_delegate'): {
        "reason": "Publish typed field updates, including those made before a validation failure.",
        "template": 'def prepare_for_calculation(self) -> None:\n    self.lat, self.lng = _native.subject_location_prepare_typed(latitude=self.lat, longitude=self.lng)',
    },
    ('python/kerykeion/astrological_subject/factory.py', 'ChartConfiguration.__post_init__', 'not_native_delegate'): {
        "reason": "Publish typed field updates, including those made before a validation failure.",
        "template": "def __post_init__(self) -> None:\n    update = _native.subject_configuration_validate_typed(fields={'zodiac_type': self.zodiac_type, 'sidereal_mode': self.sidereal_mode, 'houses_system_identifier': self.houses_system_identifier, 'perspective_type': self.perspective_type, 'custom_ayanamsa_t0': self.custom_ayanamsa_t0, 'custom_ayanamsa_ayan_t0': self.custom_ayanamsa_ayan_t0, 'calculate_nakshatra': self.calculate_nakshatra, 'nakshatra_ayanamsa': self.nakshatra_ayanamsa})\n    self.__dict__.update(update.fields)\n    return update.check()",
    },
    ('python/kerykeion/astrological_subject/factory.py', 'ChartConfiguration.validate', 'not_native_delegate'): {
        "reason": "Publish typed field updates, including those made before a validation failure.",
        "template": "def validate(self) -> None:\n    update = _native.subject_configuration_validate_typed(fields={'zodiac_type': self.zodiac_type, 'sidereal_mode': self.sidereal_mode, 'houses_system_identifier': self.houses_system_identifier, 'perspective_type': self.perspective_type, 'custom_ayanamsa_t0': self.custom_ayanamsa_t0, 'custom_ayanamsa_ayan_t0': self.custom_ayanamsa_ayan_t0, 'calculate_nakshatra': self.calculate_nakshatra, 'nakshatra_ayanamsa': self.nakshatra_ayanamsa})\n    self.__dict__.update(update.fields)\n    return update.check()",
    },
    ('python/kerykeion/planetary_returns/factory.py', 'PlanetaryReturnFactory.__init__', 'not_native_delegate'): {
        "reason": 'Publish the validated mutable configuration returned by Rust.',
        "template": 'def __init__(self, subject: AstrologicalSubjectModel, city: Union[str, None]=None, nation: Union[str, None]=None, lng: Union[int, float, None]=None, lat: Union[int, float, None]=None, tz_str: Union[str, None]=None, online: bool=True, geonames_username: Union[str, None]=None, *, cache_expire_after_days: int=DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS, altitude: Union[float, int, None]=None, custom_ayanamsa_t0: Union[float, None]=None, custom_ayanamsa_ayan_t0: Union[float, None]=None, active_fixed_stars: Union[List[str], None]=None, calculate_dignities: bool=False, calculate_nakshatra: bool=False, nakshatra_ayanamsa: Union[Optional[SiderealMode], object]=_UNSET, calculate_gauquelin: bool=False, calculate_nutation: bool=False, calculate_local_space: bool=False):\n    self.__dict__.update(_native.planetary_return_initialize(subject=subject, city=city, nation=nation, lng=lng, lat=lat, tz_str=tz_str, online=online, username=geonames_username, cache_days=cache_expire_after_days, altitude=altitude, custom_t0=custom_ayanamsa_t0, custom_angle=custom_ayanamsa_ayan_t0, stars=active_fixed_stars, dignities=calculate_dignities, nakshatra=calculate_nakshatra, ayanamsa=nakshatra_ayanamsa, gauquelin=calculate_gauquelin, nutation=calculate_nutation, local_space=calculate_local_space, unset=_UNSET, default_ayanamsa=DEFAULT_NAKSHATRA_AYANAMSA, default_username=DEFAULT_GEONAMES_USERNAME, username_warning=GEONAMES_DEFAULT_USERNAME_WARNING))',
    },
    ('python/kerykeion/planetary_returns/factory.py', 'PlanetaryReturnFactory._return_inputs', 'private_function'): {
        "reason": 'List the public mutable operands for a return calculation.',
        "template": "def _return_inputs(self):\n    return {'subject': self.subject, 'lng': self.lng, 'lat': self.lat, 'tz_str': self.tz_str, 'city': self.city, 'nation': self.nation, 'altitude': self.altitude, 'active_fixed_stars': self.active_fixed_stars, 'calculate_dignities': self.calculate_dignities, 'calculate_nakshatra': self.calculate_nakshatra, 'calculate_gauquelin': self.calculate_gauquelin, 'calculate_nutation': self.calculate_nutation, 'calculate_local_space': self.calculate_local_space, 'nakshatra_ayanamsa': self.nakshatra_ayanamsa, 'custom_ayanamsa_t0': self.custom_ayanamsa_t0, 'custom_ayanamsa_ayan_t0': self.custom_ayanamsa_ayan_t0}",
    },
    ('python/kerykeion/planetary_returns/factory.py', 'PlanetaryReturnFactory._return_inputs', 'not_native_delegate'): {
        "reason": 'List the public mutable operands for a return calculation.',
        "template": "def _return_inputs(self):\n    return {'subject': self.subject, 'lng': self.lng, 'lat': self.lat, 'tz_str': self.tz_str, 'city': self.city, 'nation': self.nation, 'altitude': self.altitude, 'active_fixed_stars': self.active_fixed_stars, 'calculate_dignities': self.calculate_dignities, 'calculate_nakshatra': self.calculate_nakshatra, 'calculate_gauquelin': self.calculate_gauquelin, 'calculate_nutation': self.calculate_nutation, 'calculate_local_space': self.calculate_local_space, 'nakshatra_ayanamsa': self.nakshatra_ayanamsa, 'custom_ayanamsa_t0': self.custom_ayanamsa_t0, 'custom_ayanamsa_ayan_t0': self.custom_ayanamsa_ayan_t0}",
    },
    ('python/kerykeion/heliacal/factory.py', 'HeliacalFactory.__init__', 'not_native_delegate'): {
        "reason": "Retain the native heliacal state without reading or mutating the provider.",
        "template": 'def __init__(self, ephe_path: Optional[str]=None) -> None:\n    self._state = _native.heliacal_state(ephe_path=ephe_path)',
    },
    ('python/kerykeion/charts/drawer.py', 'get_chart_renderer', 'not_native_delegate'): {
        "reason": 'Instantiate the renderer registered through the public extension point.',
        "template": "def get_chart_renderer(chart_type: str, drawer: 'ChartDrawer') -> BaseChartRenderer:\n    return _native.drawer_renderer_class(chart_type=chart_type, registry=CHART_RENDERERS)(drawer)",
    },
    ('python/kerykeion/charts/drawer.py', 'ChartDrawer.set_up_theme', 'not_native_delegate'): {
        "reason": 'Publish the returned CSS after selecting the native theme.',
        "template": 'def set_up_theme(self, theme: Union[KerykeionChartTheme, None]=None) -> None:\n    self.color_style_tag = _native.drawer_typed_theme(state=self._state, theme=theme)',
    },
    ('python/kerykeion/charts/drawer.py', 'ChartDrawer.save_svg', 'not_native_delegate'): {
        "reason": 'Publish the generated template before attempting I/O.',
        "template": "def save_svg(self, output_path: Union[str, Path, None]=None, filename: Union[str, None]=None, minify: bool=False, remove_css_variables=False, *, custom_title: Union[str, None]=None, style: 'Union[KerykeionChartStyle, object]'=_native.DRAWER_UNSET, show_zodiac_background_ring: 'Union[bool, object]'=_native.DRAWER_UNSET, glyph_size: 'Union[KerykeionGlyphSize, object]'=_native.DRAWER_UNSET):\n    rendered = _native.drawer_typed_save(inputs=self, variant='full', output_path=output_path, filename=filename, minify=minify, remove_css_variables=remove_css_variables, custom_title=custom_title, style=style, ring=show_zodiac_background_ring, glyph=glyph_size)\n    self.template = rendered.svg\n    return rendered.write()",
    },
    ('python/kerykeion/charts/drawer.py', 'ChartDrawer.save_wheel_only_svg_file', 'not_native_delegate'): {
        "reason": 'Write the wheel without changing the last full-chart template.',
        "template": "def save_wheel_only_svg_file(self, output_path: Union[str, Path, None]=None, filename: Union[str, None]=None, minify: bool=False, remove_css_variables=False, *, style: 'Union[KerykeionChartStyle, object]'=_native.DRAWER_UNSET, show_zodiac_background_ring: 'Union[bool, object]'=_native.DRAWER_UNSET, glyph_size: 'Union[KerykeionGlyphSize, object]'=_native.DRAWER_UNSET):\n    rendered = _native.drawer_typed_save(inputs=self, variant='wheel', output_path=output_path, filename=filename, minify=minify, remove_css_variables=remove_css_variables, custom_title=None, style=style, ring=show_zodiac_background_ring, glyph=glyph_size)\n    return rendered.write()",
    },
    ('python/kerykeion/charts/drawer.py', 'ChartDrawer.save_aspect_grid_only_svg_file', 'not_native_delegate'): {
        "reason": 'Write the grid without changing the last full-chart template.',
        "template": "def save_aspect_grid_only_svg_file(self, output_path: Union[str, Path, None]=None, filename: Union[str, None]=None, minify: bool=False, remove_css_variables=False):\n    rendered = _native.drawer_typed_save(inputs=self, variant='grid', output_path=output_path, filename=filename, minify=minify, remove_css_variables=remove_css_variables, custom_title=None, style=None, ring=None, glyph=None)\n    return rendered.write()",
    },
    ('python/kerykeion/charts/drawer.py', 'BaseChartRenderer.is_dual_wheel', 'not_native_delegate'): {
        "reason": "The renderer declares its constant wheel or comparison setting.",
        "template": 'def is_dual_wheel(self) -> bool:\n    return False',
    },
    ('python/kerykeion/charts/drawer.py', 'BaseChartRenderer.get_comparison_point_label', 'not_native_delegate'): {
        "reason": "The renderer declares its constant wheel or comparison setting.",
        "template": "def get_comparison_point_label(self) -> str:\n    return ''",
    },
    ('python/kerykeion/charts/drawer.py', 'BaseChartRenderer.get_comparison_cusp_label', 'not_native_delegate'): {
        "reason": "The renderer declares its constant wheel or comparison setting.",
        "template": "def get_comparison_cusp_label(self) -> str:\n    return ''",
    },
    ('python/kerykeion/charts/drawer.py', 'TransitChartRenderer.is_dual_wheel', 'not_native_delegate'): {
        "reason": "The renderer declares its constant wheel or comparison setting.",
        "template": 'def is_dual_wheel(self) -> bool:\n    return True',
    },
    ('python/kerykeion/charts/drawer.py', 'SynastryChartRenderer.is_dual_wheel', 'not_native_delegate'): {
        "reason": "The renderer declares its constant wheel or comparison setting.",
        "template": 'def is_dual_wheel(self) -> bool:\n    return True',
    },
    ('python/kerykeion/charts/drawer.py', 'SynastryChartRenderer.get_comparison_point_label', 'not_native_delegate'): {
        "reason": "The renderer declares its constant wheel or comparison setting.",
        "template": "def get_comparison_point_label(self) -> str:\n    return ''",
    },
    ('python/kerykeion/charts/drawer.py', 'DualReturnChartRenderer.is_dual_wheel', 'not_native_delegate'): {
        "reason": "The renderer declares its constant wheel or comparison setting.",
        "template": 'def is_dual_wheel(self) -> bool:\n    return True',
    },
    ('python/kerykeion/charts/drawer.py', 'DualReturnChartRenderer.get_comparison_point_label', 'not_native_delegate'): {
        "reason": "The renderer declares its constant wheel or comparison setting.",
        "template": "def get_comparison_point_label(self) -> str:\n    return ''",
    },
    ('python/kerykeion/dominants/base.py', 'BaseDominantStrategy.compute', 'computed_native_argument'): {
        "reason": "Report the concrete class name when a strategy leaves the base method unimplemented.",
        "template": 'def compute(self, subject: AstrologicalSubjectModel, config: DominantsConfig) -> DominantsModel:\n    return _native.dominants_base_compute(class_name=type(self).__name__)',
    },
    ('python/kerykeion/transits/factory.py', 'TransitsTimeRangeFactory.__init__', 'not_native_delegate'): {
        "reason": 'Project native construction onto the public writable transit fields.',
        "template": 'def __init__(self, natal_chart: AstrologicalSubjectModel, ephemeris_data_points: List[AstrologicalSubjectModel], active_points: Optional[List[AstrologicalPoint]]=None, active_aspects: Optional[List[ActiveAspect]]=None, settings_file: Union[Path, KerykeionSettingsModel, dict, None]=None, *, axis_orb_limit: Optional[float]=None):\n    self.__dict__.update(_native.transits_initialize(natal=natal_chart, samples=ephemeris_data_points, points=active_points, aspects=active_aspects, settings_file=settings_file, axis=axis_orb_limit, default_points=DEFAULT_ACTIVE_POINTS, default_aspects=PREDICTIVE_ACTIVE_ASPECTS))',
    },
    ('python/kerykeion/transits/factory.py', 'TransitsTimeRangeFactory.get_transit_moments', 'computed_native_argument'): {
        "reason": 'Pass the declared writable transit configuration values explicitly.',
        "template": "def get_transit_moments(self, include_subjects: bool=False) -> TransitsTimeRangeModel:\n    return _native.transits_moments(inputs={'natal': self.natal_chart, 'samples': self.ephemeris_data_points, 'points': self.active_points, 'aspects': self.active_aspects, 'axis': self.axis_orb_limit}, include=include_subjects, defaults=DEFAULT_ACTIVE_ASPECTS, base=DEFAULT_CHART_ASPECTS_SETTINGS, celestial=DEFAULT_CELESTIAL_POINTS_SETTINGS, axes=AXES_LIST, artifacts=SINGLE_CHART_ARTIFACT_PAIRS)",
    },
    ('python/kerykeion/transits/factory.py', 'TransitsTimeRangeFactory.get_transit_events', 'computed_native_argument'): {
        "reason": 'Pass the declared writable transit configuration values explicitly.',
        "template": "def get_transit_events(self, *, refine_exact_moments: bool=False, refinement_iterations: int=21) -> TransitEventsTimeRangeModel:\n    return _native.transits_events(inputs={'natal': self.natal_chart, 'samples': self.ephemeris_data_points, 'points': self.active_points, 'aspects': self.active_aspects, 'axis': self.axis_orb_limit}, refine=refine_exact_moments, iterations=refinement_iterations, defaults=DEFAULT_ACTIVE_ASPECTS, base=DEFAULT_CHART_ASPECTS_SETTINGS, celestial=DEFAULT_CELESTIAL_POINTS_SETTINGS, axes=AXES_LIST, artifacts=SINGLE_CHART_ARTIFACT_PAIRS)",
    },
    ('python/kerykeion/charts/drawer.py', 'VerticalOffsetsConfig.shift_bottom_anchored_elements', 'not_native_delegate'): {
        "reason": 'Store only the Core-computed public offset changes.',
        "template": "def shift_bottom_anchored_elements(self, delta: float) -> None:\n    self.__dict__.update(_native.drawer_shift_bottom(delta=delta, values={'wheel': self.wheel, 'grid': self.grid, 'aspect_grid': self.aspect_grid, 'aspect_list': self.aspect_list, 'title': self.title, 'elements': self.elements, 'qualities': self.qualities, 'lunar_phase': self.lunar_phase, 'bottom_left': self.bottom_left}))",
    },
    ('python/kerykeion/charts/drawer.py', 'VerticalOffsetsConfig.shift_top_elements', 'not_native_delegate'): {
        "reason": 'Store only the Core-computed public offset changes.',
        "template": "def shift_top_elements(self, shift: float) -> None:\n    self.__dict__.update(_native.drawer_shift_top(shift=shift, values={'wheel': self.wheel, 'grid': self.grid, 'aspect_grid': self.aspect_grid, 'aspect_list': self.aspect_list, 'title': self.title, 'elements': self.elements, 'qualities': self.qualities, 'lunar_phase': self.lunar_phase, 'bottom_left': self.bottom_left}))",
    },
    ('python/kerykeion/charts/drawer.py', 'VerticalOffsetsConfig.to_dict', 'computed_native_argument'): {
        "reason": 'Pass all nine mutable offset values explicitly and retain their output order.',
        "template": "def to_dict(self) -> dict[str, float]:\n    return _native.drawer_get_offsets(values={'wheel': self.wheel, 'grid': self.grid, 'aspect_grid': self.aspect_grid, 'aspect_list': self.aspect_list, 'title': self.title, 'elements': self.elements, 'qualities': self.qualities, 'lunar_phase': self.lunar_phase, 'bottom_left': self.bottom_left})",
    },
    ('python/kerykeion/charts/drawer.py', 'InfoSectionBuilder.__init__', 'not_native_delegate'): {
        "reason": 'Keep the documented drawer reference on the public builder.',
        "template": "def __init__(self, drawer: 'ChartDrawer'):\n    self.drawer = drawer",
    },
    ('python/kerykeion/charts/drawer.py', 'BaseChartRenderer.__init__', 'not_native_delegate'): {
        "reason": 'Keep the documented drawer reference on the public renderer.',
        "template": "def __init__(self, drawer: 'ChartDrawer'):\n    self.drawer = drawer",
    },
    ('python/kerykeion/charts/drawer.py', 'BaseChartRenderer.get_width_without_comparison', 'not_native_delegate'): {
        "reason": "Forward the public initial-width callback exactly once, including subclass overrides.",
        "template": "def get_width_without_comparison(self) -> float:\n    return self.get_initial_width()",
    },
    ('python/kerykeion/charts/drawer.py', 'BaseChartRenderer.render', 'not_native_delegate'): {
        "reason": 'Invoke the documented renderer callbacks in order. Subclasses may override each method.',
        "template": 'def render(self, template_dict: dict, *, include_classic_wheel: bool=True) -> None:\n    if include_classic_wheel:\n        self.setup_wheel(template_dict)\n    self.setup_aspects(template_dict)\n    self.setup_info_sections(template_dict)\n    self.setup_grids(template_dict)\n    self.setup_house_comparison(template_dict)',
    },
    ('python/kerykeion/charts/drawer.py', 'ProgressionChartRenderer.__init__', 'not_native_delegate'): {
        "reason": 'Keep the documented drawer reference on the public renderer.',
        "template": "def __init__(self, drawer: 'ChartDrawer'):\n    self.drawer = drawer",
    },
    ('python/kerykeion/house_comparison/factory.py', 'HouseComparisonFactory.__init__', 'not_native_delegate'): {
        "reason": 'Set public writable subjects and points after typed frame validation.',
        "template": "def __init__(self, first_subject: Union['AstrologicalSubjectModel', 'PlanetReturnModel'], second_subject: Union['AstrologicalSubjectModel', 'PlanetReturnModel'], active_points: list[AstrologicalPoint]=DEFAULT_ACTIVE_POINTS):\n    self.__dict__.update(_native.house_comparison_initialize(first=first_subject, second=second_subject, active=active_points))",
    },
    ('python/kerykeion/house_comparison/factory.py', 'HouseComparisonFactory.get_house_comparison', 'computed_native_argument'): {
        "reason": 'Pass the three writable public comparison fields explicitly.',
        "template": "def get_house_comparison(self) -> 'HouseComparisonModel':\n    return _native.house_comparison_compute(first=self.first_subject, second=self.second_subject, active=self.active_points)",
    },
    ('python/kerykeion/report/generator.py', 'ReportGenerator.__init__', 'not_native_delegate'): {
        "reason": 'Install native report state and project public fields after model admission.',
        "template": 'def __init__(self, model: Union[ChartDataModel, AstrologicalSubjectModel, MoonPhaseOverviewModel, ProfectionsModel, FirdariaModel, HoraryIndicatorsModel, MutualReceptionsModel, DominantsModel, ZodiacalReleasingModel], *, include_aspects: bool=True, max_aspects: Optional[int]=None) -> None:\n    self.__dict__.update(_native.report_initialize(model=model, include_aspects=include_aspects, max_aspects=max_aspects))',
    },
    ('python/kerykeion/report/generator.py', 'ReportGenerator.generate_report', 'computed_native_argument'): {
        "reason": 'Pass public fields explicitly alongside the native presentation state.',
        "template": 'def generate_report(self, *, include_aspects: Optional[bool]=None, max_aspects: Optional[int]=None) -> str:\n    return _native.report_generate(state=self._state, model=self.model, chart_type=self.chart_type, include_aspects=include_aspects, max_aspects=max_aspects, aspect_symbols=ASPECT_SYMBOLS, movement_symbols=MOVEMENT_SYMBOLS, horary_labels=HORARY_CONSIDERATION_LABELS)',
    },
    ('python/kerykeion/report/generator.py', 'ReportGenerator.print_report', 'computed_native_argument'): {
        "reason": 'Pass public fields explicitly alongside the native presentation state.',
        "template": 'def print_report(self, *, include_aspects: Optional[bool]=None, max_aspects: Optional[int]=None) -> None:\n    return _native.report_print(state=self._state, model=self.model, chart_type=self.chart_type, include_aspects=include_aspects, max_aspects=max_aspects, aspect_symbols=ASPECT_SYMBOLS, movement_symbols=MOVEMENT_SYMBOLS, horary_labels=HORARY_CONSIDERATION_LABELS)',
    },
    ('python/kerykeion/ephemeris_data/factory.py', 'EphemerisDataFactory.__init__', 'not_native_delegate'): {
        "reason": 'Project the native request defaults onto the public series object.',
        "template": "def __init__(self, start_datetime: datetime, end_datetime: datetime, step_type: Literal['days', 'hours', 'minutes']='days', step: int=1, lat: float=51.4769, lng: float=0.0005, tz_str: str='Etc/UTC', is_dst: bool=False, zodiac_type: ZodiacType=DEFAULT_ZODIAC_TYPE, sidereal_mode: Optional[SiderealMode]=None, houses_system_identifier: HousesSystemIdentifier=DEFAULT_HOUSES_SYSTEM_IDENTIFIER, perspective_type: PerspectiveType=DEFAULT_PERSPECTIVE_TYPE, max_days: Optional[int]=730, max_hours: Optional[int]=8760, max_minutes: Optional[int]=525600, custom_ayanamsa_t0: Optional[float]=None, custom_ayanamsa_ayan_t0: Optional[float]=None, active_points: Optional[List[AstrologicalPoint]]=None, active_fixed_stars: Optional[List[str]]=None, altitude: Optional[float]=None, calculate_dignities: bool=False):\n    self.__dict__.update(_native.ephemeris_series_initialize(start=start_datetime, end=end_datetime, kind=step_type, step=step, lat=lat, lng=lng, tz_str=tz_str, is_dst=is_dst, zodiac_type=zodiac_type, sidereal_mode=sidereal_mode, houses_system_identifier=houses_system_identifier, perspective_type=perspective_type, max_days=max_days, max_hours=max_hours, max_minutes=max_minutes, custom_ayanamsa_t0=custom_ayanamsa_t0, custom_ayanamsa_ayan_t0=custom_ayanamsa_ayan_t0, active_points=active_points, active_fixed_stars=active_fixed_stars, altitude=altitude, calculate_dignities=calculate_dignities))",
    },
    ('python/kerykeion/geonames/fetcher.py', 'FetchGeonames.__init__', 'not_native_delegate'): {
        "reason": 'Install native session state and public configuration. The class may supply a cache-path override.',
        "template": "def __init__(self, city_name: str, country_code: str, username: str='century.boy', cache_expire_after_days: int=30, cache_name: Optional[Union[str, Path]]=None):\n    self.__dict__.update(_native.geonames_initialize(city=city_name, country=country_code, username=username, days=cache_expire_after_days, cache=cache_name, default=lambda: self.default_cache_name))",
    },
    ('python/kerykeion/geonames/fetcher.py', 'FetchGeonames.close', 'computed_native_argument'): {
        "reason": 'Closing a partially initialized fetcher is safe.',
        "template": "def close(self) -> None:\n    return _native.geonames_close(session=getattr(self, 'session', None))",
    },
    ('python/kerykeion/geonames/fetcher.py', 'FetchGeonames.__enter__', 'not_native_delegate'): {
        "reason": 'Context entry returns the same object and performs no IO.',
        "template": "def __enter__(self) -> 'FetchGeonames':\n    return self",
    },
    ('python/kerykeion/geonames/fetcher.py', 'FetchGeonames.__exit__', 'computed_native_argument'): {
        "reason": 'Close even if construction did not supply a session, preserving exception propagation.',
        "template": "def __exit__(self, *_exc_info: object) -> None:\n    return _native.geonames_close(session=getattr(self, 'session', None))",
    },
    ('python/kerykeion/geonames/fetcher.py', 'FetchGeonames.set_default_cache_name', 'not_native_delegate'): {
        "reason": 'Set the public path after canonical normalization.',
        "template": '@classmethod\ndef set_default_cache_name(cls, cache_name: Union[str, Path]) -> None:\n    cls.default_cache_name = _native.geonames_cache_path(path=cache_name)',
    },
    ("python/kerykeion/schemas/models.py", "DualChartDataModel._admit_relationship_score_version", "private_function"): {
        "reason": "Canonical Pydantic pre-validator for the owner-authorized V2 result union; one native construction delegate prevents silent metadata loss.",
        "template": "@field_validator('relationship_score', mode='before')\n@classmethod\ndef _admit_relationship_score_version(cls, value):\n    return _native.relationship_score_model(value=value)",
    },

    ("python/kerykeion/utilities/core.py", "_tzinfo", "private_import"): {
        "reason": "canonical public datetime.tzinfo annotations",
        "template": "from datetime import datetime, timedelta, timezone, tzinfo as _tzinfo",
    },
    ("python/kerykeion/ephemeris_backend/backend.py", "<module>", "python_control_or_state"): {
        "reason": "Keep the import-time initializer out of the public backend's module namespace.",
        "template": "del _initialize_ephemeris",
    },
    ("python/kerykeion/ephemeris_backend/backend.py", "ephe", "initialization_logic"): {
        "reason": "Construct the shared Python ephemeris handle once at import.",
        "template": "ephe = _initialize_ephemeris(BACKEND_NAME, EPHE_DATA_PATH)",
    },
    ("python/kerykeion/ephemeris_backend/backend.py", "_initialize_ephemeris.publish_optional", "nested_executor"): {
        "reason": "Publish the three native descriptors on their public Python type during import.",
        "template": "def publish_optional(owner, methods):\n"
                    "    owner.get_saros_number, owner.sol_eclipse_max_time, owner.calc_solar_eclipse_duration = methods",
    },
    ("python/kerykeion/ephemeris_backend/backend.py", "_initialize_ephemeris.finish_logging", "nested_executor"): {
        "reason": "Set the public Python logger's propagation during import.",
        "template": "def finish_logging(logger):\n"
                    "    logger.propagate = False",
    },
    **{
        ("python/kerykeion/ephemeris_backend/backend.py", "_initialize_ephemeris", rule): {
            "reason": "Publish the native declarations with temporary Python callbacks and explicit import configuration.",
            "template": """def _initialize_ephemeris(backend, path):
    def publish_optional(owner, methods):
        owner.get_saros_number, owner.sol_eclipse_max_time, owner.calc_solar_eclipse_duration = methods
    def finish_logging(logger):
        logger.propagate = False
    handle = _native.ephe_create(
        backend=backend,
        _path=path,
        publish_optional=publish_optional,
        finish_logging=finish_logging,
    )
    handle.__dict__.update(_native.ephe_declarations())
    return handle
""",
        }
        for rule in ("private_function", "not_native_delegate")
    },
    ("python/kerykeion/swisseph_setup/__main__.py", "<module>", "python_control_or_state"): {
        "reason": "The documented data-setup module launcher forwards argv and public console streams once to typed Core; no Python CLI logic.",
        "template": "if __name__ == '__main__':\n    _native.data_setup_main(argv=sys.argv, default_target=DEFAULT_SWEPH_DOWNLOAD_DIR, input=sys.stdin, output=sys.stdout)",
    },
    ("python/kerykeion/planetary_nodes/factory.py", "PlanetaryNodeModel._derive_generic_apsides", "private_function"): {
        "reason": "Canonical public Pydantic before-validator preserves the Source apsis aliases; its body only delegates explicit arguments to typed Core.",
        "template": "@model_validator(mode='before')\n@classmethod\ndef _derive_generic_apsides(cls, data: Any) -> Any:\n    return _native.nodes_derive_aliases(_class=cls, value=data)",
    },

    ("python/kerykeion/planetary_returns/factory.py", "_UNSET", "private_state"): {
        "reason": "Source public constructor default distinguishes omitted nakshatra configuration from explicit None; identity is admitted once at entry.",
        "template": "_UNSET: Any = object()",
    },
    ("python/kerykeion/planetary_returns/factory.py", "_UNSET", "initialization_logic"): {
        "reason": "Source public constructor sentinel declaration; no calculation or mutable configuration is stored in Python.",
        "template": "_UNSET: Any = object()",
    },
    ("python/kerykeion/aspects/utils.py", "_CelestialPointSetting", "private_import"): {
        "reason": "Source public get_active_points_list annotation names this canonical TypedDict alias; annotation use only.",
        "template": "from kerykeion.settings.chart_defaults import DEFAULT_CELESTIAL_POINTS_SETTINGS, _CelestialPointSetting",
    },
    ("python/kerykeion/charts/draw_modern.py", "GLYPH_SIZE_PROFILES", "initialization_logic"): {
        "reason": "Canonical public glyph-size data table; public dataclass values and constants expose Source configuration.",
        "template": "GLYPH_SIZE_PROFILES: dict[str, dict[str, ClusterProfile]] = {'small': {'natal': ClusterProfile(planet_scale_base=0.163296, degrees_font_size=2.016, sign_scale_base=0.085356, minutes_font_size=1.8648, rx_font_size=1.6128, glyph_y=9.4328, degrees_y=13.0238, sign_y=16.3358, minutes_y=19.9358, rx_y=22.9598, min_separation=6.75, indicator={'start_y': HOUSE_LINE_OUTER_Y, 'tick_length': 0.6675, 'start_tick_length': 1.075, 'arc_radius': 43.752}), 'dual_outer': ClusterProfile(planet_scale_base=0.1188, degrees_font_size=1.908, sign_scale_base=0.051336, minutes_font_size=1.098, rx_font_size=0.918, glyph_y=7.7768, degrees_y=10.8728, sign_y=13.5188, minutes_y=15.8678, rx_y=17.8208, min_separation=5.0, indicator={'start_y': SYN_INDICATOR_OUTER_START_Y, 'tick_length': 0.33, 'start_tick_length': 0.5769, 'arc_radius': 44.022}), 'dual_inner': ClusterProfile(planet_scale_base=0.1188, degrees_font_size=1.908, sign_scale_base=0.051336, minutes_font_size=1.098, rx_font_size=0.918, glyph_y=22.3441, degrees_y=25.4401, sign_y=28.0861, minutes_y=30.4351, rx_y=32.3881, min_separation=8.0, indicator={'start_y': SYN_INDICATOR_INNER_START_Y, 'tick_length': MIN_INDICATOR_TICK, 'arc_radius': 29.23})}, 'medium': {'natal': ClusterProfile(planet_scale_base=PLANET_SCALE_BASE, degrees_font_size=DEGREES_FONT_SIZE, sign_scale_base=SIGN_SCALE_BASE, minutes_font_size=MINUTES_FONT_SIZE, rx_font_size=RX_FONT_SIZE, glyph_y=NATAL_PLANET_GLYPH_Y, degrees_y=NATAL_DEGREES_Y, sign_y=NATAL_SIGN_Y, minutes_y=NATAL_MINUTES_Y, rx_y=NATAL_RX_Y, min_separation=PLANET_MIN_SEPARATION, indicator=None), 'dual_outer': ClusterProfile(planet_scale_base=SYN_PLANET_SCALE, degrees_font_size=SYN_DEGREES_FONT_SIZE, sign_scale_base=SYN_SIGN_SCALE, minutes_font_size=SYN_MINUTES_FONT_SIZE, rx_font_size=SYN_RX_FONT_SIZE, glyph_y=SYN_OUTER_PLANET_GLYPH_Y, degrees_y=SYN_OUTER_DEGREES_Y, sign_y=SYN_OUTER_SIGN_Y, minutes_y=SYN_OUTER_MINUTES_Y, rx_y=SYN_OUTER_RX_Y, min_separation=SYN_OUTER_MIN_SEPARATION, indicator={'start_y': SYN_INDICATOR_OUTER_START_Y, 'tick_length': SYN_INDICATOR_OUTER_TICK, 'arc_radius': SYN_INDICATOR_OUTER_ARC_R}), 'dual_inner': ClusterProfile(planet_scale_base=SYN_PLANET_SCALE_INNER, degrees_font_size=SYN_DEGREES_FONT_SIZE_INNER, sign_scale_base=SYN_SIGN_SCALE, minutes_font_size=SYN_MINUTES_FONT_SIZE, rx_font_size=SYN_RX_FONT_SIZE, glyph_y=SYN_INNER_PLANET_GLYPH_Y, degrees_y=SYN_INNER_DEGREES_Y, sign_y=SYN_INNER_SIGN_Y, minutes_y=SYN_INNER_MINUTES_Y, rx_y=SYN_INNER_RX_Y, min_separation=SYN_INNER_MIN_SEPARATION, indicator={'start_y': SYN_INDICATOR_INNER_START_Y, 'tick_length': SYN_INDICATOR_INNER_TICK, 'arc_radius': SYN_INDICATOR_INNER_ARC_R})}, 'large': {'natal': ClusterProfile(planet_scale_base=1.0 / (ZODIAC_BG_SCALE * MODERN_PAGE_SCALE), degrees_font_size=2.79567, sign_scale_base=0.118367, minutes_font_size=MINUTES_FONT_SIZE, rx_font_size=RX_FONT_SIZE, glyph_y=10.0944, degrees_y=14.6234, sign_y=18.5275, minutes_y=22.3769, rx_y=25.3945, min_separation=9.5, indicator={'start_y': HOUSE_LINE_OUTER_Y, 'tick_length': 0.5173, 'start_tick_length': 1.075, 'arc_radius': 43.8918}), 'dual_outer': ClusterProfile(planet_scale_base=0.8 / (ZODIAC_BG_SCALE * MODERN_PAGE_SCALE), degrees_font_size=SYN_DEGREES_FONT_SIZE, sign_scale_base=SYN_SIGN_SCALE, minutes_font_size=SYN_MINUTES_FONT_SIZE, rx_font_size=SYN_RX_FONT_SIZE, glyph_y=8.6069, degrees_y=12.3693, sign_y=15.0567, minutes_y=17.3886, rx_y=19.3356, min_separation=7.5, indicator={'start_y': SYN_INDICATOR_OUTER_START_Y, 'tick_length': 0.2513, 'start_tick_length': 0.4612, 'arc_radius': 44.1007}), 'dual_inner': ClusterProfile(planet_scale_base=0.8 / (ZODIAC_BG_SCALE * MODERN_PAGE_SCALE), degrees_font_size=SYN_DEGREES_FONT_SIZE_INNER, sign_scale_base=SYN_SIGN_SCALE, minutes_font_size=SYN_MINUTES_FONT_SIZE, rx_font_size=SYN_RX_FONT_SIZE, glyph_y=23.1085, degrees_y=26.8161, sign_y=29.4358, minutes_y=31.6931, rx_y=33.5804, min_separation=11.5, indicator={'start_y': SYN_INDICATOR_INNER_START_Y, 'tick_length': MIN_INDICATOR_TICK, 'arc_radius': 29.2808})}}",
    },
    ("python/kerykeion/charts/drawer.py", "_CelestialPointSetting", "private_import"): {
        "reason": "Source public ChartDrawer annotations name this canonical TypedDict alias.",
        "template": "from kerykeion.settings.chart_defaults import (DEFAULT_CELESTIAL_POINTS_SETTINGS, DEFAULT_CHART_ASPECTS_SETTINGS, DEFAULT_CHART_COLORS, _CelestialPointSetting, _ChartAspectSetting)",
    },
    ("python/kerykeion/charts/drawer.py", "_ChartAspectSetting", "private_import"): {
        "reason": "Source public ChartDrawer annotations name this canonical TypedDict alias.",
        "template": "from kerykeion.settings.chart_defaults import (DEFAULT_CELESTIAL_POINTS_SETTINGS, DEFAULT_CHART_ASPECTS_SETTINGS, DEFAULT_CHART_COLORS, _CelestialPointSetting, _ChartAspectSetting)",
    },
    ("python/kerykeion/charts/drawer.py", "DEFAULT_DIMENSIONS", "initialization_logic"): {
        "reason": "Public canonical Pydantic default value; no application algorithm executes.",
        "template": "DEFAULT_DIMENSIONS = ChartDimensionsConfig()",
    },
    ("python/kerykeion/charts/drawer.py", "DEFAULT_RADII", "initialization_logic"): {
        "reason": "Public canonical Pydantic default value; no application algorithm executes.",
        "template": "DEFAULT_RADII = CircleRadiiConfig()",
    },
    ("python/kerykeion/charts/drawer.py", "DEFAULT_GRID_POSITIONS", "initialization_logic"): {
        "reason": "Public canonical Pydantic default value; no application algorithm executes.",
        "template": "DEFAULT_GRID_POSITIONS = GridPositionsConfig()",
    },
    ('python/kerykeion/settings/chart_defaults.py', '_CelestialPointSettingRequired', 'private_class'): {
        "reason": 'Canonical TypedDict annotation of public chart settings tables; declaration only, with no executable body.',
        "template": 'class _CelestialPointSettingRequired(TypedDict):\n    id: int\n    name: str\n    color: str\n    element_points: int\n    label: str',
    },
    ('python/kerykeion/settings/chart_defaults.py', '_CelestialPointSetting', 'private_class'): {
        "reason": 'Canonical TypedDict annotation of public chart settings tables; declaration only, with no executable body.',
        "template": 'class _CelestialPointSetting(_CelestialPointSettingRequired, total=False):\n    is_active: bool\n    glyph_id: str',
    },
    ('python/kerykeion/settings/chart_defaults.py', '_ChartAspectSettingRequired', 'private_class'): {
        "reason": 'Canonical TypedDict annotation of public chart settings tables; declaration only, with no executable body.',
        "template": 'class _ChartAspectSettingRequired(TypedDict):\n    degree: int\n    name: str\n    is_major: bool\n    color: str',
    },
    ('python/kerykeion/settings/chart_defaults.py', '_ChartAspectSetting', 'private_class'): {
        "reason": 'Canonical TypedDict annotation of public chart settings tables; declaration only, with no executable body.',
        "template": 'class _ChartAspectSetting(_ChartAspectSettingRequired, total=False):\n    orb: float',
    },
    ('python/kerykeion/astrological_subject/factory.py', '_STANDARD_PLANETS_CANONICAL', 'private_import'): {
        "reason": 'Canonical public STANDARD_PLANETS starts as an independent copy of the declared public table; this alias is used only at declaration.',
        "template": 'from kerykeion.settings.config_constants import DEFAULT_ACTIVE_POINTS, STANDARD_PLANETS as _STANDARD_PLANETS_CANONICAL',
    },
    ('python/kerykeion/astrological_subject/factory.py', 'logger', 'initialization_logic'): {
        "reason": 'Public Kerykeion logger declaration preserves the Source logger name; no calculation or mutable algorithm is stored.',
        "template": "logger = logging.getLogger('kerykeion.astrological_subject.factory')",
    },

    ('python/kerykeion/schemas/models.py', 'LunarPhaseModel._derive_major_phase_and_stage', 'private_function'): {
        "reason": "Canonical Source Pydantic validator of a public model; only typed arguments cross the native boundary.",
        "template": "@model_validator(mode='before')\n@classmethod\ndef _derive_major_phase_and_stage(cls, data: Any) -> Any:\n    return _native.model_lunar_input(value=data)",
    },
    ('python/kerykeion/schemas/models.py', 'MoonPhaseSunInfoModel._require_aware', 'private_function'): {
        "reason": "Canonical Source Pydantic validator of a public model; only typed arguments cross the native boundary.",
        "template": "@field_validator('sunrise', 'sunset', 'solar_noon')\n@classmethod\ndef _require_aware(cls, v: Optional[datetime]) -> Optional[datetime]:\n    return _native.model_aware_sun_time(value=v)",
    },
    ('python/kerykeion/schemas/models.py', 'VoidOfCourseAspectModel._validate_voc_aspect_degrees', 'private_function'): {
        "reason": "Canonical Source Pydantic validator of a public model; only typed arguments cross the native boundary.",
        "template": "@model_validator(mode='after')\ndef _validate_voc_aspect_degrees(self) -> 'VoidOfCourseAspectModel':\n    _native.model_void_aspect(aspect=self.aspect, aspect_degrees=self.aspect_degrees)\n    return self",
    },
    ('python/kerykeion/schemas/models.py', 'AstrologicalBaseModel._validate_user_ayanamsa', 'private_function'): {
        "reason": "Canonical Source Pydantic validator of a public model; only typed arguments cross the native boundary.",
        "template": "@model_validator(mode='after')\ndef _validate_user_ayanamsa(self) -> 'AstrologicalBaseModel':\n    _native.model_ayanamsa(zodiac_type=self.zodiac_type, sidereal_mode=self.sidereal_mode, custom_ayanamsa_t0=self.custom_ayanamsa_t0, custom_ayanamsa_ayan_t0=self.custom_ayanamsa_ayan_t0)\n    return self",
    },
    ('python/kerykeion/schemas/models.py', 'AstrologicalBaseModel._each_group_is_a_real_crowd', 'private_function'): {
        "reason": "Canonical Source Pydantic validator of a public model; only typed arguments cross the native boundary.",
        "template": "@field_validator('coincident_house_cusps')\n@classmethod\ndef _each_group_is_a_real_crowd(cls, groups: list[list[int]]) -> list[list[int]]:\n    return _native.model_coincident_groups(value=groups)",
    },
    ('python/kerykeion/schemas/models.py', 'AstrologicalBaseModel._read_coincident_cusps_off_a_pre_a88_payload', 'private_function'): {
        "reason": "Canonical Source Pydantic validator of a public model; only typed arguments cross the native boundary.",
        "template": "@model_validator(mode='before')\n@classmethod\ndef _read_coincident_cusps_off_a_pre_a88_payload(cls, data: Any) -> Any:\n    return _native.model_coincident_input(value=data)",
    },
    ('python/kerykeion/schemas/models.py', 'CompositeSubjectModel._davison_charts_carry_no_house_frame', 'private_function'): {
        "reason": "Canonical Source Pydantic validator of a public model; only typed arguments cross the native boundary.",
        "template": "@model_validator(mode='after')\ndef _davison_charts_carry_no_house_frame(self) -> 'CompositeSubjectModel':\n    _native.model_composite_frame(composite_chart_type=self.composite_chart_type, house_anchor=self.house_anchor, house_frame=self.house_frame)\n    return self",
    },
    ('python/kerykeion/schemas/models.py', 'SolarPhaseThresholdsModel._thresholds_must_widen_outwards', 'private_function'): {
        "reason": "Canonical Source Pydantic validator of a public model; only typed arguments cross the native boundary.",
        "template": "@model_validator(mode='after')\ndef _thresholds_must_widen_outwards(self) -> 'SolarPhaseThresholdsModel':\n    _native.model_solar_thresholds(cazimi_deg=self.cazimi_deg, combust_deg=self.combust_deg, under_beams_deg=self.under_beams_deg)\n    return self",
    },

    ("python/kerykeion/schemas/__init__.py", "<module>", "python_control_or_state"): {
        "reason": "Exact Source type-only public re-export declarations; no runtime branch, private import or calculation is admitted.",
        "template": 'if TYPE_CHECKING:  # static analyzers see the lazy re-exports as plain imports\n    from kerykeion.lunations.factory import LunationModel, LunationsCollectionModel\n    from kerykeion.retrograde_stations.factory import (\n        StationModel,\n        RetrogradeStationsCollectionModel,\n        RetrogradePeriodModel,\n        RetrogradePeriodsCollectionModel,\n    )\n    from kerykeion.sign_ingresses.factory import (\n        IngressModel,\n        SignIngressesCollectionModel,\n        SignPeriodModel,\n        SignPeriodsCollectionModel,\n    )\n    from kerykeion.mundane_aspects.factory import MundaneAspectModel, MundaneAspectsCollectionModel\n    from kerykeion.midpoints.factory import MidpointModel, MidpointAspectModel\n    from kerykeion.secondary_progressions.factory import (\n        ProgressedPointModel,\n        ProgressedToNatalAspectModel,\n        SecondaryProgressionsResultModel,\n    )\n    from kerykeion.secondary_progressions.solar_arc import (\n        SolarArcDirectedAspectModel,\n        SolarArcDirectedPointModel,\n        SolarArcSubjectModel,\n    )\n    from kerykeion.eclipses.factory import (\n        SolarEclipseModel,\n        LunarEclipseModel,\n        EclipseSearchResultModel,\n    )\n    from kerykeion.occultations.factory import OccultationModel\n    from kerykeion.heliacal.factory import HeliacalEventModel\n    from kerykeion.planetary_nodes.factory import PlanetaryNodeModel, PlanetaryNodesCollectionModel\n    from kerykeion.primary_directions.factory import PrimaryDirectionModel, SpeculumEntryModel\n    from kerykeion.astro_cartography.factory import ACGLineModel, ACGLinePointModel\n    from kerykeion.fixed_stars.catalog import FixedStarMetadataModel',
    },

}

# One public configuration read, at the timezone boundary only. This does not
# waive a Python computation or admit private implementation state.
DECLARATION_IMPORT_USES = {
    ("python/kerykeion/astrological_subject/factory.py", "_STANDARD_PLANETS_CANONICAL"): {
        "reason": "Create only the independent public canonical planet table at module declaration",
        "template": "STANDARD_PLANETS = dict(_STANDARD_PLANETS_CANONICAL)",
    },
}

PUBLIC_CONFIGURATION_READS = {
    ("crates/python/src/host_timezone_bridge.rs", "python_paths", "zoneinfo.TZPATH"): {
        "reason": "OD-1 public configuration read at entry",
        "expression": r'\bpy\s*\.\s*import\s*\(\s*"zoneinfo"\s*\)\s*\?\s*\.\s*getattr\s*\(\s*"TZPATH"\s*\)',
        "max_per_function": 1,
    },
}

# Public mutable configuration is read once at a delegate's entry, never passed
# as a module or executed as a Python helper. Every qualified path is exact.
PUBLIC_CONFIGURATION_ARGUMENTS = {
    'python/kerykeion/schemas/models.py': {
        "reason": "Pass the fields that identify the canonical fixed-star list or resolved house system.",
        "paths": ("self.fixed_stars", "self.polar_house_fallbacks", "self.houses_system_identifier",
                  "self.houses_system_name"),
    },
    'python/kerykeion/charts/draw_modern.py': {
        "reason": "Pass the declared profile fields to the native wheel.",
        "paths": ("self.planet_scale_base", "self.degrees_font_size", "self.sign_scale_base",
                  "self.minutes_font_size", "self.rx_font_size", "self.glyph_y", "self.degrees_y",
                  "self.sign_y", "self.minutes_y", "self.rx_y", "self.indicator"),
    },
    'python/kerykeion/composite_subject/factory.py': {
        "reason": "Pass the explicit public inputs to each calculation.",
        "paths": ("self._composite_inputs()",),
    },
    'python/kerykeion/planetary_returns/factory.py': {
        "reason": "Pass the explicit public configuration and documented body table.",
        "paths": ("self._return_inputs()", "astrological_subject_factory.STANDARD_PLANETS"),
    },
    'python/kerykeion/relationship_score/v2/factory.py': {
        "reason": "Pass the private V2 state to snapshot and score getters.",
        "paths": ("self._state",),
    },
    'python/kerykeion/heliacal/factory.py': {
        "reason": "Pass the private native state without transporting the facade.",
        "paths": ("self._state",),
    },
    'python/kerykeion/dominants/base.py': {
        "reason": "Pass the strategy's public name and method explicitly.",
        "paths": ("self.name", "self.method"),
    },
    'python/kerykeion/dominants/strategies/modern.py': {
        "reason": "Pass the strategy's public name and method explicitly.",
        "paths": ("self.name", "self.method"),
    },
    'python/kerykeion/dominants/strategies/elemental.py': {
        "reason": "Pass the strategy's public name and method explicitly.",
        "paths": ("self.name", "self.method"),
    },
    'python/kerykeion/dominants/strategies/almuten_figuris.py': {
        "reason": "Pass the strategy's public name and method explicitly.",
        "paths": ("self.name", "self.method"),
    },
    'python/kerykeion/charts/drawer.py': {
        "reason": "Pass the explicit drawing inputs and the native drawer state.",
        "paths": frozenset(("self.drawer", "self._state",
                            "self.chart_type")),
    },
    'python/kerykeion/ephemeris_data/factory.py': {"reason": 'Mutable series configuration', "paths": frozenset(('self.dates_list', 'self.lng', 'self.lat', 'self.altitude', 'self.tz_str', 'self.zodiac_type', 'self.sidereal_mode', 'self.houses_system_identifier', 'self.perspective_type', 'self.custom_ayanamsa_t0', 'self.custom_ayanamsa_ayan_t0', 'self.active_points', 'self.active_fixed_stars', 'self.calculate_dignities', 'self.is_dst'))},
    'python/kerykeion/geonames/fetcher.py': {"reason": 'Mutable lookup settings and native session', "paths": frozenset(('self.session', 'self.city_name', 'self.country_code', 'self.username', 'self.base_url', 'self.timezone_url'))},
    "python/kerykeion/swisseph_setup/download.py": {
        "reason": "Documented setup arguments and public console streams are captured once at the public IO boundary",
        "paths": frozenset(("sys.argv", "sys.stdin", "sys.stdout")),
    },
    "python/kerykeion/swisseph_setup/__main__.py": {
        "reason": "The exact documented module launcher captures arguments and public IO streams once",
        "paths": frozenset(("sys.argv", "sys.stdin", "sys.stdout")),
    },
    "python/kerykeion/astro_cartography/factory.py": {
        "reason": "Public cartography point and output-cap settings captured once at entry",
        "paths": frozenset(("AstroCartographyFactory.PLANETS", "AstroCartographyFactory.MAX_PROJECTED_POINTS")),
    },
    "python/kerykeion/void_of_course_moon/factory.py": {
        "reason": "Public void-of-course body and aspect tables captured once at entry",
        "paths": frozenset(("voc_utils.VOC_BODIES", "voc_utils.PTOLEMAIC_ASPECTS")),
    },
    "python/kerykeion/lunations/factory.py": {
        "reason": "Public lunar ephemeris path captured once at entry",
        "paths": frozenset(("moon_utils.EPHE_DATA_PATH",)),
    },
    "python/kerykeion/planetary_hours/factory.py": {
        "reason": "Public planetary-hour tables and solar-event settings captured once at entry",
        "paths": frozenset(("hour_utils.CHALDEAN_ORDER", "hour_utils.WEEKDAY_RULER",
                            "hour_utils.HOURS_PER_HALF", "moon_utils.EPHE_DATA_PATH",
                            "moon_utils.STANDARD_ATMOSPHERIC_PRESSURE_HPA",
                            "moon_utils.STANDARD_TEMPERATURE_CELSIUS")),
    },
    "python/kerykeion/sun_times/factory.py": {
        "reason": "Public solar-event configuration captured once at entry",
        "paths": frozenset(("moon_utils.EPHE_DATA_PATH",
                            "moon_utils.STANDARD_ATMOSPHERIC_PRESSURE_HPA",
                            "moon_utils.STANDARD_TEMPERATURE_CELSIUS")),
    },
    "python/kerykeion/sun_times/utils.py": {
        "reason": "Public solar-event configuration captured once at entry",
        "paths": frozenset(("moon_utils.EPHE_DATA_PATH",
                            "moon_utils.STANDARD_ATMOSPHERIC_PRESSURE_HPA",
                            "moon_utils.STANDARD_TEMPERATURE_CELSIUS")),
    },
    "python/kerykeion/moon_phase_details/factory.py": {
        "reason": "Public Moon configuration captured once at entry",
        "paths": frozenset(("moon_utils.EPHE_DATA_PATH", "moon_utils.AU_KM",
                            "moon_utils.STANDARD_ATMOSPHERIC_PRESSURE_HPA",
                            "moon_utils.STANDARD_TEMPERATURE_CELSIUS",
                            "moon_utils.ECL_TOTAL", "moon_utils.ECL_ANNULAR_TOTAL",
                            "moon_utils.ECL_ANNULAR", "moon_utils.ECL_PARTIAL",
                            "moon_utils.ECL_PENUMBRAL")),
    },
    "python/kerykeion/midpoints/factory.py": {
        "reason": "Public predictive point and aspect settings captured once at entry",
        "paths": frozenset(("predictive_utils.DEFAULT_PREDICTIVE_POINTS",
                            "predictive_utils.DEFAULT_CHART_ASPECTS_SETTINGS")),
    },
    "python/kerykeion/primary_directions/factory.py": {
        "reason": "Public direction point, aspect-angle and body tables captured once at entry",
        "paths": frozenset(("PrimaryDirectionsFactory.DIRECTION_POINTS",
                            "PrimaryDirectionsFactory.ASPECT_ANGLES",
                            "astrological_subject_factory.STANDARD_PLANETS")),
    },
    "python/kerykeion/secondary_progressions/factory.py": {
        "reason": "Documented public predictive settings read at entry",
        "paths": frozenset((
            "kerykeion.predictive.utils.DEFAULT_PREDICTIVE_POINTS",
            "kerykeion.predictive.utils.DEFAULT_CHART_ASPECTS_SETTINGS",
        )),
    },
    "python/kerykeion/secondary_progressions/solar_arc.py": {
        "reason": "Documented public predictive and calendar settings read at entry",
        "paths": frozenset((
            "kerykeion.secondary_progressions.factory.DAYS_PER_TROPICAL_YEAR",
            "kerykeion.predictive.utils.DEFAULT_PREDICTIVE_POINTS",
            "kerykeion.predictive.utils.DEFAULT_CHART_ASPECTS_SETTINGS",
        )),
    },
    "python/kerykeion/chart_data/factory.py": {
        "reason": "Public relationship settings and chart weights read at entry",
        "paths": frozenset("kerykeion.relationship_score.factory." + name for name in (
            "DISCEPOLO_SCORE_ACTIVE_ASPECTS", "DESTINY_SIGN_POINTS",
            "HIGH_PRECISION_ORBIT_THRESHOLD", "MAJOR_ASPECT_POINTS_HIGH_PRECISION",
            "MAJOR_ASPECT_POINTS_STANDARD", "MINOR_ASPECT_POINTS",
            "SUN_ASCENDANT_ASPECT_POINTS", "MOON_ASCENDANT_ASPECT_POINTS",
            "VENUS_MARS_ASPECT_POINTS",
        )) | frozenset((
            "RelationshipScoreFactory.MAJOR_ASPECTS",
            "RelationshipScoreFactory.SCORE_MAPPING",
            "kerykeion.charts.utils.DEFAULT_WEIGHTED_POINT_WEIGHTS",
        )),
    },
}

METADATA = {"__all__", "__version__", "__doc__", "__annotations__"}
DECLARATION_CALLS = {
    "Field", "field", "ConfigDict", "TypeVar", "ParamSpec", "NewType", "NamedTuple",
    "TypeAliasType", "dict", "list", "tuple", "set", "frozenset",
}
DECLARATION_DECORATORS = {
    "classmethod", "staticmethod", "property", "setter", "deleter",
    "abstractmethod", "overload", "dataclass", "runtime_checkable",
    "field_validator", "model_validator", "validator", "root_validator",
    "field_serializer", "model_serializer", "computed_field",
}
OPAQUE_TYPES = {
    "Value", "Object", "Number", "Scalar", "Text", "Truth", "Input",
    "Output", "Record", "Model", "Callable", "Function", "Item", "Body",
}
HOST_METHODS = {
    "lookup": {"global", "global_value", "source_global", "getattr", "get_attr",
               "attribute", "attr", "builtins", "lookup", "capture_join"},
    "arithmetic": {"add", "added", "sub", "subtract", "mul", "multiply", "div",
                   "divide", "modulo", "rem", "power", "arithmetic", "binary",
                   "abs", "band"},
    "truth": {"truth", "is_truthy", "equal", "equals", "compare", "rich_compare",
              "less", "greater", "contains", "instance", "is_instance"},
    "object": {"item", "get_item", "index", "set_item", "call", "invoke", "method",
               "stringify", "format", "formatted", "format_spec", "literal",
               "integer", "float", "boolean", "number", "unpack", "join"},
}
FAMILY_ROOTS = {
    "swisseph_setup": ("crates/python/src/ephe/calendar/data_setup.rs", "src/backend/data_setup"),
    "occultations": ("src/sky/occultations", "crates/python/src/sky/occultations.rs",
                      "crates/python/src/convert/ephe/positions.rs"),
    "planetary_phenomena": ("src/sky/phenomena", "crates/python/src/sky/phenomena.rs",
                            "crates/python/src/sky/phenomena/backend.rs", "crates/python/src/convert/ephe/positions.rs"),
    "planetary_nodes": ("src/sky/planetary_nodes", "crates/python/src/sky/nodes.rs",
                        "crates/python/src/sky/phenomena/backend.rs", "crates/python/src/convert/ephe/positions.rs"),
    "astro_cartography": ("src/sky/astro_cartography", "crates/python/src/sky/cartography.rs",
                          "crates/python/src/convert/ephe/positions.rs"),
    "ephemeris_data": ("src/techniques/ephemeris", "crates/python/src/ephe/series.rs",
                       "crates/python/src/subjects/factory", "crates/python/src/convert/ephe/positions.rs"),
    "transits": ("src/techniques/transits", "crates/python/src/techniques/transits.rs",
                 "crates/python/src/analysis/aspects/entries.rs", "src/analysis/aspects"),
    "void_of_course_moon": ("src/sky/void_of_course", "crates/python/src/sky/void_of_course.rs",
                            "crates/python/src/convert/ephe/positions.rs"),
    "heliacal": ("src/sky/heliacal", "crates/python/src/sky/heliacal.rs",
                  "crates/python/src/convert/ephe/positions.rs"),
    "eclipses": ("src/sky/eclipses", "crates/python/src/sky/eclipses.rs",
                  "crates/python/src/convert/ephe/positions.rs"),
    "aspects": ("src/analysis/aspects", "crates/python/src/analysis/aspects",
                "crates/python/src/analysis/aspect_utils.rs", "crates/python/src/analysis/orbs.rs"),
    "motion": ("src/techniques/motion.rs", "crates/python/src/analysis/motion.rs"),
    "firdaria": ("src/techniques/firdaria", "crates/python/src/techniques/firdaria.rs"),
    "profections": ("src/techniques/profections", "crates/python/src/techniques/profections.rs"),
    "dominants": ("src/analysis/dominants", "crates/python/src/analysis/dominants.rs"),
    "dignities": ("src/analysis/dignities", "crates/python/src/analysis/dignities.rs",
                  "src/subjects/subject/enrichment.rs"),
    "vedic": ("src/analysis/vedic", "src/subjects/subject/enrichment.rs",
              "crates/python/src/analysis/vedic.rs"),
    "secondary_progressions": ("src/techniques/progressions", "crates/python/src/techniques/progressions.rs",
                               "crates/python/src/techniques/solar_arc.rs"),
    "planetary_returns": ("src/techniques/returns", "crates/python/src/techniques/returns.rs"),
    "primary_directions": ("src/techniques/primary_directions", "crates/python/src/techniques/primary_directions.rs"),
    "zodiacal_releasing": ("src/techniques/zodiacal_releasing", "crates/python/src/techniques/zodiacal_releasing.rs"),
    "midpoints": ("src/analysis/midpoints", "crates/python/src/analysis/midpoints.rs"),
    "moon_phase_details": ("src/sky/moon_phase",
                           "crates/python/src/sky/moon_phase.rs"),
    "sun_times": ("src/sky/sun_times", "crates/python/src/sky/sun_times.rs",
                  "crates/python/src/sky/moon_phase.rs"),
    "planetary_hours": ("src/sky/planetary_hours", "crates/python/src/sky/planetary_hours.rs",
                        "crates/python/src/sky/sun_times.rs",
                        "crates/python/src/sky/moon_phase.rs"),
    "lunations": ("src/sky/lunations", "crates/python/src/sky/lunations.rs",
                  "crates/python/src/convert/ephe/positions.rs"),
    "sign_ingresses": ("src/sky/ingresses", "crates/python/src/sky/ingresses",
                       "crates/python/src/convert/ephe/positions.rs"),
    "retrograde_stations": ("src/sky/stations", "crates/python/src/sky/stations.rs",
                            "crates/python/src/convert/ephe/positions.rs"),
    "mundane_aspects": ("src/sky/mundane_aspects", "crates/python/src/sky/mundane_aspects.rs",
                        "crates/python/src/convert/ephe/positions.rs"),
    "fixed_stars": ("src/sky/fixed_stars", "crates/python/src/sky/star_discovery.rs",
                    "crates/python/src/catalog_bridge.rs",
                    "crates/python/src/model_helpers/star_lookup.rs",
                    "src/foundation/models/star_lookup.rs"),
    "relationship_score": ("src/analysis/relationship", "crates/python/src/analysis/relationship.rs"),
    "house_comparison": ("src/analysis/house_comparison", "crates/python/src/analysis/house_comparison.rs"),
    "horary": ("src/analysis/horary", "crates/python/src/analysis/horary_receptions.rs"),
    "receptions": ("crates/python/src/analysis/horary_receptions.rs", "src/analysis/receptions"),
    "subject": ("python/kerykeion/astrological_subject", "crates/python/src/subjects",
                "src/subjects"),
    "astrological_subject": ("crates/python/src/subjects", "src/subjects"),
    "charts": ("crates/python/src/charts", "crates/python/src/numeric_utilities/css_utilities.rs",
               "src/rendering"),
    "chart_data": ("crates/python/src/charts/factory.rs", "src/subjects/chart_data"),
    "context": ("crates/python/src/context_bridge.rs", "src/subjects/context"),
    "report": ("crates/python/src/reports", "src/reports"),
    "ephemeris_backend": ("crates/python/src/ephe", "crates/python/src/session",
                          "crates/python/src/native_swiss", "src/backend"),
    "utilities": ("crates/python/src/numeric_utilities", "src/foundation/utilities",
                  "src/foundation/numbers"),
    "schemas": ("crates/python/src/model_", "src/foundation/model_"),
    "settings": ("crates/python/src/settings_", "src/configuration"),
    "geonames": ("crates/python/src/subjects/geonames.rs", "src/subjects/location"),
}


def dotted(node):
    """Read an AST name without importing or evaluating its owner."""
    if isinstance(node, ast.Name):
        return node.id
    if isinstance(node, ast.Attribute):
        return dotted(node.value) + "." + node.attr
    return ""


def executable(body):
    """Remove only a leading literal docstring, never another statement."""
    return body[1:] if (body and isinstance(body[0], ast.Expr)
                       and isinstance(body[0].value, ast.Constant)
                       and isinstance(body[0].value.value, str)) else body


def statement_shape(node):
    """Match executable syntax while public documentation is checked separately."""
    if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
        node = copy(node)
        node.body = executable(node.body) or [ast.Pass()]
    return ast.dump(node)


def native_call(node, handles):
    return (isinstance(node, ast.Call) and isinstance(node.func, ast.Attribute)
            and dotted(node.func.value) in handles)


def keyword_findings(node, signatures, unresolved):
    """Check that a delegate uses the names of its registered PyO3 entry."""
    name = node.func.attr
    messages = []
    signature = signatures.get(name)
    if node.args or any(keyword.arg is None for keyword in node.keywords):
        messages.append(("explicit_keywords", "pass named arguments explicitly"))
    if signature is None:
        explanation = unresolved.get(name, "no module registration found")
        messages.append(("native_signature", f"cannot verify the keyword signature for {name}: {explanation}"))
    else:
        seen = set(keyword.arg for keyword in node.keywords if keyword.arg is not None)
        if not signature.keyword_only:
            messages.append(("native_keyword_only", f"declare a keyword-only signature for {name}"))
        if unknown := seen - set(signature.names):
            messages.append(("unknown_keyword", f"{name} does not accept {', '.join(sorted(unknown))}"))
        if not node.args and not any(keyword.arg is None for keyword in node.keywords) and (missing := signature.required - seen):
            messages.append(("missing_keyword", f"{name} requires {', '.join(sorted(missing))}"))
    return messages


def plain_argument(node, configuration_reads=()):
    """Only explicit operands/packing, with no Python computation or lookup."""
    if dotted(node) in configuration_reads:
        return True
    if isinstance(node, ast.Call) and not node.args and not node.keywords:
        return dotted(node.func) + "()" in configuration_reads
    if isinstance(node, (ast.Name, ast.Constant)):
        return True
    if isinstance(node, ast.Starred):
        return plain_argument(node.value, configuration_reads)
    if isinstance(node, (ast.Tuple, ast.List, ast.Set)):
        return all(plain_argument(item, configuration_reads) for item in node.elts)
    if isinstance(node, ast.Dict):
        return all(key is None or plain_argument(key, configuration_reads) for key in node.keys) and all(
            plain_argument(value, configuration_reads) for value in node.values)
    return False


def contains_module_argument(node, modules, configuration_reads):
    """Reject transported namespaces while allowing only exact public leaf reads."""
    if dotted(node) in configuration_reads:
        return False
    if isinstance(node, ast.Name):
        return node.id in modules
    return any(contains_module_argument(child, modules, configuration_reads)
               for child in ast.iter_child_nodes(node))


def inspect_python(text, path, allowlist=None, package_root=None, native_signatures=None):
    """Find private execution/state and anything beyond explicit native delegates.

    Pydantic fields/types, public constants, exception classes and Protocol or
    abstract method declarations are language shapes, not blanket file waivers.
    Injected exceptions require exact AST equality and a reason, including for
    private symbols; altered imports/bodies therefore do not inherit a waiver.
    """
    allowlist = ALLOWLIST if allowlist is None else allowlist
    findings = []
    configuration_reads = PUBLIC_CONFIGURATION_ARGUMENTS.get(path, {}).get("paths", ())
    try:
        tree = ast.parse(text)
    except SyntaxError as error:
        return [{"path": path, "line": error.lineno, "symbol": "<module>",
                 "rule": "python_syntax", "detail": "unparsed Python cannot pass"}]
    annotation_nodes = set()
    for owner in ast.walk(tree):
        values = []
        if isinstance(owner, (ast.arg, ast.AnnAssign)) and owner.annotation is not None:
            values.append(owner.annotation)
        if isinstance(owner, (ast.FunctionDef, ast.AsyncFunctionDef)) and owner.returns is not None:
            values.append(owner.returns)
        for value in values:
            annotation_nodes.update(id(part) for part in ast.walk(value))
    for key, entry in allowlist.items():
        if (not isinstance(key, tuple) or len(key) != 3 or any("*" in str(k) for k in key)
                or not entry.get("reason", "").strip() or not entry.get("template")):
            findings.append({"path": path, "line": 1, "symbol": "<allowlist>",
                             "rule": "invalid_allowlist", "detail": "exact key, reason and AST required"})

    native = set()
    modules = set()
    package_root = Path(package_root or ROOT / "python")
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            modules.update(alias.asname or alias.name.split(".")[0] for alias in node.names)
            native.update(alias.asname or alias.name for alias in node.names if alias.name == "kerykeion._native")
        elif isinstance(node, ast.ImportFrom):
            for alias in node.names:
                local = alias.asname or alias.name
                if alias.name == "_native" and node.module == "kerykeion":
                    native.add(local)
                    modules.add(local)
                if node.level:
                    relative = Path(path).parts
                    package = list(relative[1:-1]) if relative and relative[0] == "python" else []
                    base = package[:len(package) - node.level + 1]
                    candidate = ".".join([*base, *filter(None, (node.module or "").split(".")), alias.name])
                else:
                    candidate = ".".join(filter(None, (node.module, alias.name)))
                if candidate == "kerykeion._native":
                    native.add(local)
                    modules.add(local)
                for search in (package_root, Path(sysconfig.get_path("stdlib"))):
                    module_path = search.joinpath(*candidate.split("."))
                    if module_path.with_suffix(".py").is_file() or (module_path / "__init__.py").is_file():
                        modules.add(local)
                        break

    def emit(node, symbol, rule, detail):
        entry = allowlist.get((path, symbol, rule))
        if entry and entry.get("reason"):
            try:
                template = ast.parse(entry["template"]).body
                if len(template) == 1 and statement_shape(template[0]) == statement_shape(node):
                    return
            except (KeyError, SyntaxError):
                pass
        findings.append({"path": path, "line": node.lineno, "symbol": symbol,
                         "rule": rule, "detail": detail})

    def declaration(value):
        if value is None:
            return True
        for part in ast.walk(value):
            if isinstance(part, (ast.Lambda, ast.IfExp, ast.ListComp, ast.DictComp,
                                 ast.SetComp, ast.GeneratorExp, ast.Await, ast.Yield)):
                return False
            if isinstance(part, ast.Call) and not (native_call(part, native)
                    or dotted(part.func).split(".")[-1] in DECLARATION_CALLS):
                return False
        return True

    def public_data_statement(node):
        if isinstance(node, ast.AnnAssign):
            targets = [node.target]
        elif isinstance(node, ast.Assign):
            targets = node.targets
        else:
            return False
        return bool(targets) and all(isinstance(target, ast.Name) and not target.id.startswith("_")
                                     for target in targets)

    def visit(body, parents=(), protocol=False):
        statements = executable(body)
        for index, node in enumerate(statements):
            if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
                symbol = ".".join((*parents, node.name))
                decorators = [dotted(n.func if isinstance(n, ast.Call) else n) for n in node.decorator_list]
                formals = {a.arg for a in [*node.args.posonlyargs, *node.args.args, *node.args.kwonlyargs]}
                formals.update(a.arg for a in (node.args.vararg, node.args.kwarg) if a)
                handles = native - formals
                if node.name.startswith("_") and not (node.name.startswith("__") and node.name.endswith("__")):
                    emit(node, symbol, "private_function", "private Python helper must be deleted")
                current = executable(node.body)
                abstract = protocol or any(name.endswith("abstractmethod") for name in decorators)
                stub = all(isinstance(n, ast.Pass) or (isinstance(n, ast.Expr) and
                           isinstance(n.value, ast.Constant) and n.value.value is Ellipsis) for n in current)
                if not (abstract and stub):
                    value = (current[0].value if len(current) == 1 and
                             isinstance(current[0], (ast.Return, ast.Expr)) else None)
                    if not native_call(value, handles):
                        emit(node, symbol, "not_native_delegate", "one explicit native call is required after the docstring")
                    elif not all(plain_argument(v, configuration_reads) for v in [*value.args, *(k.value for k in value.keywords)]):
                        emit(node, symbol, "computed_native_argument", "convert explicit arguments in the typed boundary")
                for decorator in decorators:
                    if decorator.split(".")[-1] in {"cache", "lru_cache", "cached_property"}:
                        emit(node, symbol, "python_cache", "Python cache/lazy state belongs in Core")
                    elif decorator.split(".")[-1] not in DECLARATION_DECORATORS:
                        emit(node, symbol, "decorator_logic", "only canonical declaration decorators are allowed")
                for part in ast.walk(node):
                    if isinstance(part, ast.Call) and isinstance(part.func, ast.Name) and part.func.id in {"globals", "locals", "vars"}:
                        emit(part, symbol, "namespace_argument", "namespace dictionaries must not cross the boundary")
                    if isinstance(part, ast.Call) and native_call(part, native):
                        for argument in [*part.args, *(k.value for k in part.keywords)]:
                            if contains_module_argument(argument, modules, configuration_reads):
                                emit(part, symbol, "module_argument", "module objects must not cross the boundary")
                        reads = Counter(dotted(n) for argument in [*part.args, *(k.value for k in part.keywords)]
                                        for n in ast.walk(argument) if dotted(n) in configuration_reads)
                        if any(count > 1 for count in reads.values()):
                            emit(part, symbol, "repeated_configuration_read", "public configuration may be read only once at entry")
                    if isinstance(part, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)) and part is not node:
                        emit(part, symbol + "." + part.name, "nested_executor", "nested Python executors are not declarations")
                continue
            if isinstance(node, ast.ClassDef):
                symbol = ".".join((*parents, node.name))
                if node.name.startswith("_"):
                    emit(node, symbol, "private_class", "private Python classes must be deleted")
                for decorator in node.decorator_list:
                    name = dotted(decorator.func if isinstance(decorator, ast.Call) else decorator)
                    if name.split(".")[-1] not in DECLARATION_DECORATORS:
                        emit(node, symbol, "decorator_logic", "only canonical declaration decorators are allowed")
                visit(node.body, (*parents, node.name), any(dotted(b).split(".")[-1] == "Protocol" for b in node.bases))
            elif isinstance(node, (ast.Assign, ast.AnnAssign)):
                targets = node.targets if isinstance(node, ast.Assign) else [node.target]
                for target in targets:
                    names = [n.id for n in ast.walk(target) if isinstance(n, ast.Name)]
                    for name in names:
                        symbol = ".".join((*parents, name))
                        if name in native:
                            emit(node, symbol, "native_handle_rebind", "a native delegate handle cannot be replaced")
                        if name.startswith("_") and name not in METADATA:
                            emit(node, symbol, "private_state", "private constants, caches and module/class state must be deleted")
                        if not declaration(node.value):
                            emit(node, symbol, "initialization_logic", "retain declarations/public data, not initialization algorithms")
                for part in ast.walk(node.value) if node.value is not None else ():
                    if isinstance(part, ast.Call) and isinstance(part.func, ast.Name) and part.func.id in {"globals", "locals", "vars"}:
                        emit(part, ".".join(parents) or "<module>", "namespace_argument", "namespace dictionaries must not cross the boundary")
                    if native_call(part, native) and any(isinstance(n, ast.Name) and n.id in modules
                            for arg in [*part.args, *(k.value for k in part.keywords)] for n in ast.walk(arg)):
                        emit(part, ".".join(parents) or "<module>", "module_argument", "module objects must not cross the boundary")
            elif isinstance(node, (ast.Import, ast.ImportFrom)):
                for alias in node.names:
                    local = alias.asname or alias.name.split(".")[0]
                    if local.startswith("_") and local not in native:
                        emit(node, ".".join((*parents, local)), "private_import", "private imported aliases require an exact exception")
                        if (path, local, "private_import") in allowlist:
                            declaration_use = DECLARATION_IMPORT_USES.get((path, local))
                            declaration_nodes = set()
                            if declaration_use and declaration_use.get("reason"):
                                template = ast.parse(declaration_use["template"]).body[0]
                                matching = [statement for statement in tree.body
                                            if ast.dump(statement) == ast.dump(template)]
                                if len(matching) == 1:
                                    declaration_nodes = {id(part) for part in ast.walk(matching[0])}
                            for reference in ast.walk(tree):
                                if (isinstance(reference, ast.Name) and reference.id == local
                                        and isinstance(reference.ctx, ast.Load)
                                        and id(reference) not in annotation_nodes
                                        and id(reference) not in declaration_nodes):
                                    emit(reference, local, "private_import_runtime_use",
                                         "a Source annotation alias cannot become runtime data or a callback")
            elif (isinstance(node, ast.Expr)
                  and isinstance(node.value, ast.Constant)
                  and isinstance(node.value.value, str)
                  and index > 0
                  and public_data_statement(statements[index - 1])):
                # Literal documentation attached to public fields/constants is
                # declaration data. The initializer is checked independently;
                # executable expressions and unattached strings remain findings.
                continue
            elif isinstance(node, ast.Pass):
                continue
            else:
                emit(node, ".".join(parents) or "<module>", "python_control_or_state", "only declarations and explicit native delegates may execute")
    visit(tree.body)
    if native_signatures is not None:
        signatures, unresolved = native_signatures
        for node in ast.walk(tree):
            if native_call(node, native):
                for rule, detail in keyword_findings(node, signatures, unresolved):
                    # Binding signatures apply even inside an allowed Python seam.
                    findings.append({"path": path, "line": node.lineno,
                                     "symbol": dotted(node.func), "rule": rule, "detail": detail})
    return findings


def rust_view(text):
    """Mask comments/literals at stable offsets and retain literal payloads.

    Inline cfg(test) modules are excluded by the existing production filter.
    Raw strings, C/byte strings, character literals and nested block comments
    cannot contribute fake trait blocks or conceal following executable code.
    """
    # Installed facade checks consume the declaration registry without scanning Rust.
    from tools.rust_core.architecture import rust_production_text

    production = rust_production_text(text)
    out = list(production)
    literals = []
    i = 0
    raw_pattern = re.compile(r'(?:br|cr|r)(#{0,255})"')
    quote_pattern = re.compile(r'(?:b|c)?"')
    char_pattern = re.compile(r"'(?:[^'\\\n]|\\u\{[0-9a-fA-F_]+\}|\\[^\n])'")
    while i < len(production):
        start = i
        raw = raw_pattern.match(production, i)
        quoted = quote_pattern.match(production, i)
        char = char_pattern.match(production, i)
        if production.startswith("//", i):
            end = production.find("\n", i)
            i = len(production) if end < 0 else end
        elif production.startswith("/*", i):
            depth = 1
            i += 2
            while i < len(production) and depth:
                if production.startswith("/*", i):
                    depth += 1; i += 2
                elif production.startswith("*/", i):
                    depth -= 1; i += 2
                else:
                    i += 1
        elif raw:
            begin = raw.end()
            end = production.find('"' + raw[1], begin)
            i = len(production) if end < 0 else end + 1 + len(raw[1])
            literals.append((start, i, production[begin:end if end >= 0 else len(production)]))
        elif quoted:
            begin = quoted.end()
            i = begin
            while i < len(production):
                if production[i] == "\\": i += 2
                elif production[i] == '"': i += 1; break
                else: i += 1
            literals.append((start, i, production[begin:i - 1]))
        elif char:
            i = char.end()
        else:
            i += 1
            continue
        out[start:i] = ["\n" if c == "\n" else " " for c in production[start:i]]
    return "".join(out), literals


def rust_items(code, keyword):
    """Yield balanced trait/impl bodies, retaining header and source offsets."""
    prefix = (r"\b" + keyword + r"\s+\w+" if keyword in {"trait", "fn"}
              else r"\b" + keyword + r"\b")
    for match in re.finditer(prefix + r"[^{};]*\{", code):
        depth, end = 1, match.end()
        while end < len(code) and depth:
            depth += (code[end] == "{") - (code[end] == "}")
            end += 1
        if not depth:
            yield match.start(), match.group()[:-1], code[match.end():end - 1], end


def inspect_pyo3(text, path):
    """Report executable forbidden primitives, not comments or ordinary PyErr.

    Merely owning a Py callback or converting a typed model is permitted. An
    associated policy value or policy signature containing PyAny is different:
    it delegates Core computation back to Python object protocols.
    """
    code, literals = rust_view(text)
    findings = []
    def emit(offset, symbol, rule, detail):
        findings.append({"path": path, "line": text.count("\n", 0, offset) + 1,
                         "symbol": symbol, "rule": rule, "detail": detail})
    configuration_reads = Counter()
    functions = list(rust_items(code, "fn"))
    for start, _end, value in literals:
        if value != "TZPATH":
            continue
        before = code[max(0, start - 100):start]
        if not re.search(r"\.\s*getattr\s*\(\s*$", before):
            continue
        owner = next((item for item in functions if item[0] <= start < item[3]), None)
        symbol = re.search(r"\bfn\s+(\w+)", owner[1])[1] if owner else "<module>"
        key = (path, symbol, "zoneinfo.TZPATH")
        entry = PUBLIC_CONFIGURATION_READS.get(key)
        configuration_reads[key] += 1
        exact = entry and any(match.start() <= start < match.end()
                              for match in re.finditer(entry["expression"], text))
        if not exact or configuration_reads[key] > entry["max_per_function"]:
            emit(start, symbol, "public_configuration_read",
                 "read public zoneinfo.TZPATH once in its exact entry adapter")
    carriers = set()
    for alias in re.finditer(r"\btype\s+(\w+)[^=;]*=\s*([^;]+);", code):
        if re.search(r"\b(?:Bound|Py)\s*<|\bPyAny\b", alias[2]):
            carriers.add(alias[1])
    host_ranges = []
    for offset, header, body, end in rust_items(code, "impl"):
        if not re.search(r"\bfor\b", header):
            continue
        if re.search(r"\b(?:FromPyObject|IntoPyObject)\b", header):
            continue  # PyO3's typed conversion traits are boundary services.
        associated = re.findall(r"\btype\s+(\w+)\s*=\s*([^;]+);", body)
        host = [name for name, value in associated if name != "Error" and (
            re.search(r"\b(?:Bound|Py)\s*<|\bPyAny\b", value)
            or any(re.search(r"\b" + re.escape(alias) + r"\b", value) for alias in carriers))]
        signatures = re.findall(r"\bfn\s+\w+[^{};]*(?:\{|;)", body)
        if host or any("PyAny" in signature for signature in signatures):
            host_ranges.append((offset, end))
            emit(offset, " ".join(header.split()), "host_object_trait_impl", "Core policy over Python values: " + ", ".join(host or ["inherited opaque values"]))
    patterns = (
        (r"\b(?:compile_declaration|compile_source|Py_CompileString\w*|PyRun_\w+)\s*\(", "embedded_python", "compiling/executing Python is forbidden"),
        (r"\bPyModule\s*::\s*from_code\s*\(|\b(?:py|python)\.\s*(?:eval|run)\s*\(", "embedded_python", "compiling/executing Python is forbidden"),
        (r"\b(?:source_global(?:_captured)?|PyEval_GetGlobals|PyEval_GetBuiltins)\s*\(|\.\s*(?:dict|globals)\s*\(", "python_global_read", "read typed public inputs once, not module/frame dictionaries"),
        (r"\.\s*(?:add|sub|mul|div|rem|pow|rich_compare)\s*\(", "python_arithmetic", "object arithmetic/comparison requires a typed Core operation"),
        # PyNumber_Check only queries type slots at argument admission.
        (r"\b(?:PyNumber_(?!Check\b)\w+|PyObject_RichCompare\w*)\s*\(", "python_arithmetic", "Python numeric/comparison C API"),
        (r"\b(?:Py_REFCNT|Py_SET_REFCNT|PyEval_GetFrame|PyFrame_\w+|PyObject_CallFinalizer\w*|PyErr_(?:Get|Set)HandledException|Py_(?:Enter|Leave)RecursiveCall)\s*\(|\.\s*get_refcnt\s*\(", "python_runtime_emulation", "frame/refcount/finalizer/handler/recursion emulation is not a binding service"),
    )
    # Arithmetic requires a host-valued context, not a Rust integer or Vec method.
    for start, header, _body, end in rust_items(code, "fn"):
        if "PyAny" in header:
            host_ranges.append((start, end))
    set_receivers = set(re.findall(r"\blet\s+(?:mut\s+)?(\w+)\s*=\s*PySet\s*::\s*(?:new|empty)\b", code))
    set_receivers.update(re.findall(r"\b(\w+)\s*:\s*&?\s*Bound\s*<\s*'\w+\s*,\s*PySet\s*>", code))
    for pattern, rule, detail in patterns:
        for match in re.finditer(pattern, code):
            if (path == "crates/python/src/numeric_utilities.rs"
                    and match.group().startswith("PyNumber_ToBase(")
                    and code[match.end():].startswith("value.as_ptr(), 16)")
                    and any(start <= match.start() < end
                            and re.search(r"\bfn\s+utility_distribute_percentages_to_100\b", header)
                            for start, header, _body, end in functions)):
                # A guarded PyInt is serialized to hex for Rust input conversion.
                continue
            receiver = re.search(r"(\w+)\s*$", code[max(0, match.start() - 80):match.start()])
            if rule == "python_arithmetic" and match.group().lstrip().startswith(".add") and receiver and receiver[1] in set_receivers:
                continue  # PySet.add populates a typed output container.
            if rule == "python_arithmetic" and match.group().lstrip().startswith(".") and not any(start <= match.start() < end for start, end in host_ranges):
                continue
            emit(match.start(), "<native>", rule, detail)
    for start, _end, value in literals:
        before = code[max(0, start - 100):start]
        executor_context = re.search(r"(?:\b(?:compile_declaration|compile_source|Py_CompileString\w*|PyRun_\w+)|\bPyModule\s*::\s*from_code|\b(?:py|python)\s*\.\s*(?:eval|run))\s*\([^;{}]*$", code[max(0, start - 1000):start])
        if executor_context and re.search(r"(?:^|\\n|\n)\s*(?:def|class|return|yield|from\s+\w+\s+import)\b", value):
            emit(start, "<literal>", "embedded_python", "Python source literal must be deleted")
        if any(marker in value for marker in ("__code__", "co_consts", "__qualname__", "<locals>")):
            emit(start, "<literal>", "python_code_metadata", "private code-object/qualname emulation is forbidden")
        if value in {"math", "operator", "builtins"} and re.search(r"\.\s*(?:import|import_module)\s*\(\s*$", before):
            emit(start, "<native>", "python_computation_import", "Python arithmetic/builtin service import")
        if value.startswith("zoneinfo._") and re.search(r"\.\s*(?:import|import_module)\s*\(\s*$", before):
            emit(start, "<native>", "private_python_read", "timezone configuration uses public zoneinfo.TZPATH only")
        if re.search(r"\.\s*(?:getattr|getattr_opt|call_method[01]?)\s*\(\s*$", before) and value.startswith("_"):
            emit(start, "<native>", "private_python_read", "read a public declared input, not private Python state: " + value)
        if re.search(r"(?:source_global(?:_captured)?|\bglobal)\s*\([^;{}]*$", before) and value in {"math", "operator", "abs", "min", "max", "round", "sum", "float", "int", "str", "bool", "isinstance"}:
            emit(start, "<native>", "python_computation_lookup", "Python computation service lookup: " + value)
        if value in {"compile", "exec", "eval"} and re.search(r"\.\s*(?:getattr|call_method[01]?)\s*\(\s*$", before):
            emit(start, "<native>", "embedded_python", "Python compiler/executor lookup")
        if ((value == "gc" and re.search(r"\.\s*import\s*\(\s*$", before))
                or (value in {"getrefcount", "getrecursionlimit", "setrecursionlimit"}
                    and re.search(r"\.\s*(?:getattr|call_method[01]?)\s*\(\s*$", before))):
            emit(start, "<native>", "python_runtime_emulation", "GC/refcount/recursion emulation is not a binding service")
    return findings


def use_entries(expression, prefix=""):
    """Expand Rust use groups into exact local-name/path bindings."""
    expression = expression.strip()
    if "{" in expression:
        head, tail = expression.split("{", 1)
        for part in split_commas(tail.rsplit("}", 1)[0]):
            yield from use_entries(part, prefix + head)
    else:
        full = prefix + expression
        parts = re.split(r"\s+as\s+", full)
        path = parts[0].strip()
        if path and not path.endswith("*"):
            yield (parts[1].strip() if len(parts) == 2 else path.split("::")[-1]), path


def split_commas(text):
    depth, begin = 0, 0
    for index, char in enumerate(text):
        depth += (char == "{") - (char == "}")
        if char == "," and depth == 0:
            yield text[begin:index]; begin = index + 1
    yield text[begin:]


def core_inventory(sources):
    """Derive host-policy modules from opaque types and actual primitive APIs.

    Trait inheritance and generic consumers are followed through declared Rust
    imports/module mounts. Typed backend/renderer traits without host primitives
    remain outside this inventory; neither a file suffix nor a generic parameter
    is an admission criterion. Entries include the precise causal interfaces.
    """
    views = {path: rust_view(text)[0] for path, text in sources.items()}
    modules = {path: tuple(Path(path).with_suffix("").parts[1:]) for path in sources}
    if "src/lib.rs" in sources:
        modules["src/lib.rs"] = ()
        queue = ["src/lib.rs"]
        seen = set()
        while queue:
            path = queue.pop()
            if path in seen: continue
            seen.add(path)
            parent = Path(path).parent
            default = parent if Path(path).stem in {"lib", "mod"} else parent / Path(path).stem
            for match in re.finditer(r"\bmod\s+(\w+)\s*;", views[path]):
                preceding = sources[path][max(0, match.start() - 180):match.start()]
                explicit = re.search(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]\s*(?:pub(?:\([^)]*\))?\s*)?$', preceding)
                candidates = [parent / explicit[1]] if explicit else [default / (match[1] + ".rs"), default / match[1] / "mod.rs"]
                for candidate in candidates:
                    candidate = os.path.normpath(candidate)
                    if candidate in sources:
                        modules[candidate] = (*modules[path], match[1]); queue.append(candidate); break
    imports = {}
    traits = {}
    primitive_groups = {}
    value_references = {}
    by_name = defaultdict(list)
    for path, code in views.items():
        imports[path] = dict(entry for use in re.finditer(r"\buse\s+([^;]+);", code)
                             for entry in use_entries(use[1]))
        for offset, header, body, _end in rust_items(code, "trait"):
            name = re.match(r"trait\s+(\w+)", header)[1]
            key = (*modules[path], name)
            types = set(re.findall(r"\btype\s+(\w+)\s*(?::|;|=)", body)) & OPAQUE_TYPES
            methods = set(re.findall(r"\bfn\s+(\w+)", body))
            groups = {group for group, names in HOST_METHODS.items() if names & methods}
            opaque = bool(types and any("Self::" + kind in body for kind in types))
            direct = opaque and ("lookup" in groups or len(groups) >= 2)
            traits[key] = {"path": path, "line": sources[path].count("\n", 0, offset) + 1,
                           "trait": name, "opaque_types": sorted(types),
                           "primitives": sorted(set.union(set(), *(methods & names for names in HOST_METHODS.values()))),
                           "bounds": header.split(":", 1)[1] if ":" in header else "",
                           "host": direct, "via": []}
            primitive_groups[key] = groups
            value_references[key] = set(re.findall(r"\bSelf::(\w+)", body)) & OPAQUE_TYPES
            by_name[name].append(key)

    def resolve(path, raw, visited=()):
        parts = tuple(raw.split("::"))
        if not parts or raw in visited: return None
        if parts[0] in imports[path]:
            return resolve(path, imports[path][parts[0]] + ("::" + "::".join(parts[1:]) if len(parts) > 1 else ""), (*visited, raw))
        base = list(modules[path])
        if parts[0] == "crate": base = []; parts = parts[1:]
        elif parts[0] == "self": parts = parts[1:]
        else:
            while parts and parts[0] == "super": base = base[:-1]; parts = parts[1:]
        key = (*base, *parts)
        if key in traits: return key
        if parts in traits: return parts
        # Rust's prelude markers do not resolve to an unrelated module's
        # same-named host trait. An explicit import/local declaration above
        # still resolves normally, including aliases and actual shadowing.
        if parts[0] in {"std", "core", "alloc"} or (len(parts) == 1 and parts[0] in {"Copy", "Clone"}):
            return None
        # A unique declaration is unambiguous even behind a public re-export.
        return by_name[parts[-1]][0] if parts and len(by_name[parts[-1]]) == 1 else None

    # A harmless base trait may declare the opaque value without providing any
    # host primitive. A child that adds namespace reads still interprets those
    # values. Propagate type declarations independently of host classification.
    for _ in range(len(traits) + 1):
        changed = False
        for key, item in traits.items():
            types = set(item["opaque_types"])
            for bound in re.findall(r"(?:\w+::)*\w+", item["bounds"]):
                parent = resolve(item["path"], bound)
                if parent:
                    types.update(traits[parent]["opaque_types"])
            if types != set(item["opaque_types"]):
                item["opaque_types"] = sorted(types)
                changed = True
            groups = primitive_groups[key]
            if (types & value_references[key]) and ("lookup" in groups or len(groups) >= 2):
                item["host"] = True
        if not changed: break

    for _ in range(len(traits) + 1):
        changed = False
        for item in traits.values():
            if item["host"]: continue
            for bound in re.findall(r"(?:\w+::)*\w+", item["bounds"]):
                key = resolve(item["path"], bound)
                if key and traits[key]["host"]:
                    item["host"] = True; item["via"].append("::".join(key)); changed = True
        if not changed: break
    inventory = {}
    for key, item in traits.items():
        if item["host"]:
            inventory.setdefault(item["path"], {"path": item["path"], "traits": [], "generic_consumers": []})["traits"].append(
                {k: v for k, v in item.items() if k not in {"path", "host", "bounds"}})
    for path, code in views.items():
        for match in re.finditer(r"\b[A-Z]\w*\s*:\s*((?:\w+::)*\w+)", code):
            key = resolve(path, match[1])
            if key and traits[key]["host"]:
                entry = inventory.setdefault(path, {"path": path, "traits": [], "generic_consumers": []})
                name = "::".join(key)
                if name not in entry["generic_consumers"]: entry["generic_consumers"].append(name)
    return [inventory[path] for path in sorted(inventory)]


def family_matches(path, family):
    roots = (family, "python/kerykeion/" + family, "crates/python/src/" + family, *FAMILY_ROOTS.get(family, ()))
    return any(path == root or path.startswith(root.rstrip("/") + "/")
               or (not root.endswith(".py") and not root.endswith(".rs") and path.startswith(root) and path[len(root):len(root)+1] in {"_", "."})
               or (root.endswith("_") and path.startswith(root)) for root in roots)


def scan(root, families=()):
    """Inspect only source files; do not import Python or execute a native gate."""
    root = Path(root)
    python = sorted((root / "python/kerykeion").rglob("*.py"))
    native = sorted((root / "crates/python/src").rglob("*.rs"))
    core = {str(path.relative_to(root)): path.read_text() for path in sorted((root / "src").rglob("*.rs"))}
    inventory = core_inventory(core)
    native_signatures = scan_native(root, rust_view)
    selected = lambda path: not families or any(family_matches(path, family) for family in families)
    findings, counts = [], Counter()
    for layer, paths, inspector in (("python", python, inspect_python), ("pyo3", native, inspect_pyo3)):
        for path in paths:
            relative = str(path.relative_to(root))
            if selected(relative):
                counts[layer + "_files"] += 1
                args = {"package_root": root / "python", "native_signatures": native_signatures} if layer == "python" else {}
                findings.extend(dict(item, layer=layer) for item in inspector(path.read_text(), relative, **args))
    inventory = [item for item in inventory if selected(item["path"])]
    if families and not sum(counts.values()) and not inventory:
        raise ValueError("family selected no source files")
    counts.update(Counter(item["layer"] + "_findings" for item in findings))
    return {"families": list(families), "metrics": {
        "static_binding_findings": len(findings), "runtime_binding_findings": None,
        "host_generic_core_modules": len(inventory)}, "counts": dict(counts),
        "rules": dict(sorted(Counter(item["rule"] for item in findings).items())),
        "findings": findings, "host_generic_core": inventory,
        "limitations": ["Rust lexical inspection is not type checking; dynamic callbacks require the runtime call counter."]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--family", action="append", default=[])
    parser.add_argument("--strict", action="store_true")
    parser.add_argument("--summary", action="store_true", help="omit per-location details, retain real counts")
    args = parser.parse_args()
    try:
        result = scan(args.root, args.family)
    except ValueError as error:
        parser.error(str(error))
    if args.summary:
        result = {k: v for k, v in result.items() if k not in {"findings", "host_generic_core"}}
    print(json.dumps(result, indent=2))
    return int(args.strict and (result["metrics"]["static_binding_findings"] or result["metrics"]["host_generic_core_modules"]) > 0)


if __name__ == "__main__":
    raise SystemExit(main())
