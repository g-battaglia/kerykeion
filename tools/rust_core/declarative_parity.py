"""Read-only declaration comparisons in independent Python processes.

This tool checks metadata, not callable algorithms or automatic route closure.
Unknown values and approved runtime adaptations remain explicit in stdout. Source
code admission reuses the complete immutable-oracle gate; final candidates must
be installed artifacts (omit --candidate-root). No proof or route file is written.
"""

from __future__ import annotations
import __future__

import argparse
import ast
import contextlib
import dataclasses
import datetime
import enum
import hashlib
import importlib
import importlib.metadata
import inspect
import io
import json
import logging
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import types
import typing
import warnings
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from tools.rust_core.differential import PIN, verify_source
from tools.rust_core.declarative_classes import declaration as ordinary_class_declaration


# Retain the intrinsic module namespace descriptor before application imports.
_MODULE_NAMESPACE = types.ModuleType.__dict__["__dict__"]

# Keep intrinsic stdlib identities before importing any selected application.
_LOGGER_TYPE = logging.Logger
_LOGGER_ROOT_TYPE = logging.RootLogger
_LOGGER_ROOT = logging.root
_LOGGER_MANAGER = logging.Logger.manager
_LOGGER_MANAGER_TYPE = logging.Manager
_LOGGER_FIELDS = frozenset({
    "name", "level", "parent", "propagate", "handlers", "filters", "disabled", "_cache",
})
_LOGGER_FIELD_DECLARATIONS = tuple(
    (cls, {name: vars(cls).get(name, dataclasses.MISSING) for name in (
        *_LOGGER_FIELDS, "manager", "root", "__dict__", "__getattribute__",
    )})
    for cls in (_LOGGER_TYPE, _LOGGER_ROOT_TYPE, logging.Filterer)
)


def qualified(value):
    """Name a type/callable without repr, pointer values or invocation."""
    module = getattr(value, "__module__", None) or type(value).__module__
    name = getattr(value, "__qualname__", getattr(value, "_name", None))
    return module + "." + (name or type(value).__qualname__)


def encode(value, seen=()):
    """Preserve declaration types/order and float bits without evaluating objects.

    Cycles refer to traversal positions. Unsupported values are explicit; custom
    repr/coercion/default factories never run. Callable tokens identify metadata
    dependencies and cannot establish their implementation behavior.
    """
    kind = type(value)
    if value is None:
        return {"kind": "none"}
    if kind in (bool, int, str):
        return {"kind": kind.__name__, "value": value}
    if kind is float:
        return {"kind": "float", "bits": struct.pack("!d", value).hex()}
    if kind is bytes:
        return {"kind": "bytes", "hex": value.hex()}
    if kind in (Path, type(Path())):
        return {"kind": qualified(kind), "value": str(value)}
    if isinstance(value, typing.TypeVar):
        return {
            "kind": "type_variable",
            "name": value.__name__,
            "constraints": [encode(v, seen) for v in value.__constraints__],
            "bound": encode(value.__bound__, seen),
            "covariant": value.__covariant__,
            "contravariant": value.__contravariant__,
        }
    if value is Ellipsis:
        return {"kind": "ellipsis"}
    if id(value) in seen:
        return {"kind": "cycle", "position": seen.index(id(value))}
    seen = (*seen, id(value))
    origin = typing.get_origin(value)
    if origin is not None:
        return {
            "kind": "annotation",
            "origin": qualified(origin),
            "arguments": [encode(arg, seen) for arg in typing.get_args(value)],
        }
    if kind.__module__ == "typing" and hasattr(value, "_name") and value._name:
        return {"kind": "annotation_symbol", "name": "typing." + value._name}
    if isinstance(value, typing.ForwardRef):
        return {"kind": "forward_reference", "value": value.__forward_arg__}
    if isinstance(value, enum.Enum):
        return {
            "kind": "enum_member",
            "type": qualified(kind),
            "name": value.name,
            "value": encode(value.value, seen),
        }
    if kind in (list, tuple):
        return {"kind": kind.__name__, "items": [encode(v, seen) for v in value]}
    if kind is dict:
        return {
            "kind": "dict",
            "items": [[encode(k, seen), encode(v, seen)] for k, v in value.items()],
        }
    if kind in (set, frozenset):
        items = [encode(v, seen) for v in value]
        return {
            "kind": kind.__name__,
            "iteration": items,
            "members": sorted(items, key=lambda v: json.dumps(v, sort_keys=True)),
        }
    if kind in (datetime.date, datetime.datetime, datetime.time):
        return {
            "kind": qualified(kind),
            "value": value.isoformat(),
            "fold": getattr(value, "fold", None),
        }
    if kind is datetime.timedelta:
        return {
            "kind": "timedelta",
            "days": value.days,
            "seconds": value.seconds,
            "microseconds": value.microseconds,
        }
    if kind is __future__._Feature:
        return {
            "kind": "compiler_feature",
            "optional_release": encode(value.getOptionalRelease(), seen),
            "mandatory_release": encode(value.getMandatoryRelease(), seen),
            "compiler_flag": value.compiler_flag,
        }
    if kind is re.Pattern:
        return {
            "kind": "regex",
            "pattern": encode(value.pattern, seen),
            "flags": value.flags,
        }
    if qualified(kind) in {
        "pydantic.aliases.AliasChoices",
        "pydantic.aliases.AliasPath",
    }:
        return {
            "kind": qualified(kind),
            "value": encode(
                value.choices if hasattr(value, "choices") else value.path, seen
            ),
        }
    if (
        dataclasses.is_dataclass(value)
        and not isinstance(value, type)
        and kind.__getattribute__ is object.__getattribute__
    ):
        return {
            "kind": "dataclass_value",
            "type": qualified(kind),
            "fields": [
                [f.name, encode(getattr(value, f.name), seen)]
                for f in dataclasses.fields(value)
            ],
        }
    # BaseModel's own descriptors bypass custom repr/serialization/properties.
    # This projects stored declaration values, not computed application output.
    from pydantic import BaseModel

    if any(base is BaseModel for base in type.__getattribute__(kind, "__mro__")):
        storage = {}
        try:
            for name in (
                "__dict__",
                "__pydantic_fields_set__",
                "__pydantic_extra__",
                "__pydantic_private__",
            ):
                descriptor = type.__getattribute__(BaseModel, "__dict__")[name]
                storage[name] = encode(descriptor.__get__(value, kind), seen)
        except AttributeError:
            return {"kind": "unsupported", "type": qualified(kind)}
        return {
            "kind": "pydantic_model_value",
            "type": qualified(kind),
            "storage": storage,
        }
    if isinstance(value, types.ModuleType):
        return {"kind": "module", "name": value.__name__}
    if isinstance(value, type):
        return {"kind": "type", "name": qualified(value)}
    if inspect.isroutine(value):
        return {"kind": "callable_dependency", "name": qualified(value)}
    if qualified(kind) in {
        "pydantic_core._pydantic_core.PydanticUndefinedType",
        "dataclasses._MISSING_TYPE",
    }:
        return {"kind": "missing_default"}
    if value is typing.Any:
        return {"kind": "annotation", "origin": "typing.Any", "arguments": []}
    return {"kind": "unsupported", "type": qualified(kind)}


def _binding_names(target):
    """Yield only names assigned by one ordinary assignment target.

    Tuple/list unpacking and starred targets bind recursively. Attribute and
    subscript targets mutate existing objects; their names/index expressions
    never create declarations in this inventory.
    """
    if isinstance(target, ast.Name) and isinstance(target.ctx, ast.Store):
        yield target.id
    elif isinstance(target, (ast.Tuple, ast.List)):
        for item in target.elts:
            yield from _binding_names(item)
    elif isinstance(target, ast.Starred):
        yield from _binding_names(target.value)


def definitions(tree, prefix=""):
    """Yield stable qualified definitions, fields and module entry points.

    Nested functions retain their enclosing name; decorators/defaults are kept
    in source signatures. Assignments inside function bodies are not APIs.
    """
    yield "<module>", tree

    def descend(body, parents=(), fields=True):
        for node in body:
            if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
                name = ".".join((*parents, node.name))
                yield name, node
                yield from descend(
                    node.body, (*parents, node.name), isinstance(node, ast.ClassDef)
                )
            elif fields and isinstance(node, (ast.Assign, ast.AnnAssign)):
                targets = (
                    node.targets if isinstance(node, ast.Assign) else [node.target]
                )
                for target in targets:
                    for name in _binding_names(target):
                        yield ".".join((*parents, name)), node
            elif isinstance(node, (ast.If, ast.Try, ast.With)):
                yield from descend(node.body, parents, fields)
                yield from descend(getattr(node, "orelse", []), parents, fields)
                if isinstance(node, ast.Try):
                    for handler in node.handlers:
                        yield from descend(handler.body, parents, fields)
                    yield from descend(node.finalbody, parents, fields)

    yield from descend(tree.body)


def main_only_bindings(tree):
    """Identify bindings reachable only through an exact module-main guard.

    Every occurrence must be main-only: an unguarded declaration, import,
    assignment expression or opposite branch prevents this classification.
    Function/class bodies have their own namespaces and are not traversed.
    The returned names retain executable obligations; they are not imports.
    """
    occurrences = {}

    def bind(name, main_only):
        occurrences.setdefault(name, []).append(main_only)

    def main_guard(node):
        if not (isinstance(node, ast.Compare) and len(node.ops) == 1
                and isinstance(node.ops[0], ast.Eq) and len(node.comparators) == 1):
            return False
        left, right = node.left, node.comparators[0]
        return any(
            isinstance(name, ast.Name) and name.id == "__name__"
            and isinstance(value, ast.Constant) and value.value == "__main__"
            for name, value in ((left, right), (right, left))
        )

    def visit(node, main_only=False):
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            bind(node.name, main_only)
            # Defaults/decorators/bases execute in the surrounding namespace;
            # their assignment expressions must prevent a false main-only tag.
            for field, value in ast.iter_fields(node):
                if field != "body":
                    if isinstance(value, ast.AST):
                        visit(value, main_only)
                    elif isinstance(value, list):
                        for child in value:
                            if isinstance(child, ast.AST):
                                visit(child, main_only)
            return
        if isinstance(node, ast.If):
            visit(node.test, main_only)
            for child in node.body:
                visit(child, main_only or main_guard(node.test))
            for child in node.orelse:
                visit(child, main_only)
            return
        if isinstance(node, ast.Name) and isinstance(node.ctx, ast.Store):
            bind(node.id, main_only)
        elif isinstance(node, (ast.Import, ast.ImportFrom)):
            for alias in node.names:
                if alias.name != "*":
                    bind(alias.asname or (alias.name.split(".")[0]
                         if isinstance(node, ast.Import) else alias.name), main_only)
        elif isinstance(node, ast.ExceptHandler) and node.name:
            bind(node.name, main_only)
        elif isinstance(node, (ast.MatchAs, ast.MatchStar)) and node.name:
            bind(node.name, main_only)
        elif isinstance(node, ast.MatchMapping) and node.rest:
            bind(node.rest, main_only)
        for child in ast.iter_child_nodes(node):
            visit(child, main_only)

    visit(tree)
    if "__name__" in occurrences:
        return set()  # A module that rebinds its launch sentinel is not admitted.
    return {name for name, values in occurrences.items() if all(values)}


def scan_declarations(source):
    """Classify static local declarations, imports and callable helpers separately.

    Reuses the route inventory's exact qualified names; function-local variables
    are not declarations. Class fields are projected by their containing class.
    This is an inventory input, never a native/semantic disposition.
    """
    tree = ast.parse(source)
    runtime_only = main_only_bindings(tree)
    records = {}
    for name, node in definitions(tree):
        if isinstance(node, (ast.Assign, ast.AnnAssign)):
            category = (
                "local_callable"
                if isinstance(node.value, ast.Lambda)
                else ("field" if "." in name else "declaration")
            )
        elif isinstance(node, ast.ClassDef):
            category = "class"
        elif isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
            category = "local_callable"
        else:
            continue
        records[name] = {
            "category": category,
            "private": name.split(".")[0].startswith("_"),
        }
        if name in runtime_only:
            records[name]["runtime_only"] = True
    for node in tree.body:
        if isinstance(node, (ast.Import, ast.ImportFrom)):
            for alias in node.names:
                if alias.name == "*":
                    records["*"] = {"category": "unknown_star_import", "private": False}
                else:
                    name = alias.asname or (
                        alias.name.split(".")[0]
                        if isinstance(node, ast.Import)
                        else alias.name
                    )
                    records[name] = {
                        "category": "imported_binding",
                        "private": name.startswith("_"),
                    }
    return records


def aliases(values):
    """Return within-process public-name identity groups, never pointer values."""
    groups = {}
    for name, value in values.items():
        if not name.split(".")[-1].startswith("_"):
            groups.setdefault(id(value), []).append(name)
    return sorted(sorted(names) for names in groups.values() if len(names) > 1)


def public_signature(callback):
    """Read ordered public parameters without process-specific default reprs."""
    signature = inspect.signature(callback)
    def default(value):
        if value is inspect.Parameter.empty:
            return {'kind': 'missing_default'}
        if type(value) is object:
            return {'kind': 'object_sentinel'}
        return encode(value)
    return {'parameters': [{'name': name, 'kind': parameter.kind.name,
                            'default': default(parameter.default),
                            'annotation': encode(parameter.annotation)}
                           for name, parameter in signature.parameters.items()],
            'return': encode(signature.return_annotation)}


def public_class_declaration(value):
    """Project public class names, bases, fields and callable signatures under S1.

    This reads normal public declaration metadata from the admitted source.
    Private members, compiler assignment inventories and wrapper bookkeeping
    are outside S1; method bodies remain separate native-route obligations.
    """
    members = []
    plumbing = {"__dict__", "__weakref__", "__module__", "__qualname__",
                "__doc__", "__annotations__", "__annotate__", "__firstlineno__",
                "__static_attributes__", "__classcell__", "__abstractmethods__"}
    for name, member in vars(value).items():
        if name in plumbing or (name.startswith('_') and not (
                name.startswith('__') and name.endswith('__'))):
            continue
        if isinstance(member, (staticmethod, classmethod)):
            item = {'kind': type(member).__name__,
                    'signature': public_signature(member.__func__)}
        elif inspect.isfunction(member):
            item = {'kind': 'method', 'signature': public_signature(member)}
        elif isinstance(member, property):
            item = {'kind': 'property', 'readable': member.fget is not None,
                    'writable': member.fset is not None, 'deletable': member.fdel is not None}
        else:
            item = encode(member)
        members.append({'name': name, 'value': item})
    annotations = inspect.get_annotations(value, eval_str=False)
    return {'kind': 'public_class_declaration', 'name': qualified(value),
            'bases': [qualified(base) for base in value.__bases__],
            'annotations': encode({name: annotation for name, annotation in annotations.items()
                                   if not name.startswith('_')}),
            'members': sorted(members, key=lambda item: item['name'])}


def class_declaration(value, *, s1=False):
    """Capture canonical Pydantic/dataclass/Enum/exception declaration metadata.

    Fields retain declaration order and actual annotation/default/alias metadata.
    Pydantic schema generation is a checked dependency; errors remain unknown.
    Callable methods/factories are not executed or verified by class metadata.
    """
    typed_dictionary = typing.is_typeddict(value) or (
        type(value).__module__ == "typing_extensions"
        and type(value).__name__ == "_TypedDictMeta"
    )
    if s1 and not (dataclasses.is_dataclass(value) or issubclass(value, (enum.Enum, BaseException))
                   or isinstance(getattr(value, 'model_fields', None), dict)
                   or typed_dictionary):
        return public_class_declaration(value)
    ordinary = ordinary_class_declaration(value)
    if ordinary is not None:
        return ordinary
    if typed_dictionary:
        return {
            "kind": "typed_dictionary",
            "fields": [
                {"name": name, "annotation": encode(annotation)}
                for name, annotation in value.__annotations__.items()
            ],
            "total": value.__total__,
            "required_keys": sorted(value.__required_keys__),
            "optional_keys": sorted(value.__optional_keys__),
            "readonly_keys": sorted(getattr(value, "__readonly_keys__", ())),
        }
    fields = getattr(value, "model_fields", None)
    if isinstance(fields, dict):
        result = {"kind": "pydantic_model", "fields": []}
        for name, info in fields.items():
            result["fields"].append(
                {
                    "name": name,
                    "annotation": encode(info.annotation),
                    "default": encode(info.default),
                    "default_factory": encode(info.default_factory),
                    "alias": encode(info.alias),
                    "validation_alias": encode(info.validation_alias),
                    "serialization_alias": encode(info.serialization_alias),
                    "metadata": encode(info.metadata),
                    "field_attributes": encode(info.asdict().get("attributes", {})),
                }
            )
        result["model_config"] = encode(value.model_config)
        result["schema"] = {}
        for mode in ("validation", "serialization"):
            try:
                result["schema"][mode] = encode(value.model_json_schema(mode=mode))
            except Exception as error:  # noqa: BLE001 - report dependency errors
                result["schema"][mode] = {
                    "kind": "unknown",
                    "error": {"type": qualified(type(error)), "message": str(error)},
                }
        return result
    if dataclasses.is_dataclass(value):
        return {
            "kind": "dataclass",
            "fields": [
                {
                    "name": f.name,
                    "annotation": encode(f.type),
                    "default": encode(f.default),
                    "default_factory": encode(f.default_factory),
                    "init": f.init,
                    "repr": f.repr,
                    "hash": f.hash,
                    "compare": f.compare,
                    "kw_only": f.kw_only,
                    "metadata": encode(dict(f.metadata)),
                }
                for f in dataclasses.fields(value)
            ],
            "parameters": {
                name: getattr(value.__dataclass_params__, name)
                for name in ("init", "repr", "eq", "order", "unsafe_hash", "frozen")
            },
        }
    if issubclass(value, enum.Enum):
        return {
            "kind": "enum",
            "members": [
                [name, encode(member.value)]
                for name, member in value.__members__.items()
            ],
            "aliases": aliases(value.__members__),
        }
    if issubclass(value, BaseException):
        return {
            "kind": "exception_declaration",
            "bases": [qualified(base) for base in value.__bases__],
        }
    return {
        "kind": "unknown",
        "reason": "class is not a canonical model/dataclass/Enum/exception declaration",
        "type": qualified(value),
    }


def backend_geometry_alias(value):
    """Check the one shared aspect geometry alias without evaluating its body.

    The Source free function and native bound method must be the actual stored
    shared backend slot. Native receiver/class declaration and the existing
    namespace publication profile are checked through intrinsic metadata only.
    This proves alias identity, not the callable implementation or saved
    publication of the geometry method; its body remains separately classified.
    Unsupported/replaced/missing objects stay unknown without dynamic lookup.
    """
    target = "kerykeion.ephemeris_backend.backend.ephe.difdeg2n"

    def failure(reason):
        return {"name": "difdeg2n", "target": target, "status": "unknown",
                "reason": reason}

    backend = sys.modules.get("kerykeion.ephemeris_backend.backend")
    if type(backend) is not types.ModuleType:
        return failure("shared backend is not an exact loaded module")
    fields = vars(backend)
    namespace = fields.get("ephe", dataclasses.MISSING)
    if type(namespace) is not types.ModuleType:
        return failure("shared backend namespace is missing or opaque")
    slot = vars(namespace).get("difdeg2n", dataclasses.MISSING)
    if slot is dataclasses.MISSING or value is not slot:
        return failure("alias is not the actual stored shared geometry slot")
    source_profile, native_profile = _backend_namespace_profiles()
    profile = backend_namespace_binding(namespace)
    if type(value) is types.FunctionType:
        if profile != source_profile:
            return failure("free geometry function lacks the reviewed Source namespace identity")
    elif type(value) is types.MethodType:
        if profile != native_profile:
            return failure("bound geometry method lacks the reviewed native namespace publication")
        if object.__getattribute__(value, "__self__") is not namespace:
            return failure("geometry method is bound to a different receiver")
        owner = fields.get("_NativeEphe", dataclasses.MISSING)
        if type(owner) is not type:
            return failure("geometry declaration owner is missing or has a custom metaclass")
        declarations = type.__dict__["__dict__"].__get__(owner, type)
        declaration = declarations.get("difdeg2n", dataclasses.MISSING)
        if (type(declaration) is not types.FunctionType
                or object.__getattribute__(value, "__func__") is not declaration):
            return failure("geometry method does not use the actual native class declaration")
    else:
        return failure("geometry slot is neither an exact free function nor a bound method")
    return {"name": "difdeg2n", "target": target, "identity": True, "status": "tested"}


def alias_targets(values, module_name=None):
    """Prove public re-export identity against already loaded module bindings.

    Only direct function/type module targets are resolved without importing or
    invoking descriptors. The exact aspects geometry alias additionally checks
    the current shared namespace/receiver/declaration. Other qualified methods
    remain unknown; no alias check verifies a callable implementation.
    """
    result = []
    for name, value in values.items():
        if (type(module_name) is str and module_name == "kerykeion.aspects.utils"
                and name == "difdeg2n"):
            result.append(backend_geometry_alias(value))
            continue
        if name.startswith("_") or not (
            inspect.isroutine(value) or isinstance(value, type)
        ):
            continue
        module_name = getattr(value, "__module__", None)
        target_name = getattr(value, "__qualname__", "")
        module = sys.modules.get(module_name)
        if module is not None and target_name and "." not in target_name:
            target = vars(module).get(target_name, dataclasses.MISSING)
            result.append(
                {
                    "name": name,
                    "target": module_name + "." + target_name,
                    "identity": value is target,
                    "status": "tested",
                }
            )
        else:
            result.append(
                {"name": name, "target": qualified(value), "status": "unknown"}
            )
    return result


def logger_declaration(value):
    """Project selected named Logger declarations through intrinsic stored fields.

    Exact stdlib classes, registered manager identities and the actual parent
    chain are checked without getLogger, getters or logging method calls.
    Handler/filter protocols, custom descriptors/classes/managers, opaque cache
    values and cycles remain unknown. This is declaration metadata, not logging
    execution or compatibility of arbitrary caller-supplied logging extensions.
    """
    def unknown(reason):
        return {"kind": "unknown", "reason": reason}

    if type(value) is not _LOGGER_TYPE:
        return unknown("logger is not an exact named stdlib Logger")
    for cls, fields in _LOGGER_FIELD_DECLARATIONS:
        current = vars(cls)
        if any(current.get(name, dataclasses.MISSING) is not original
               for name, original in fields.items()):
            return unknown("stdlib logger field declarations were replaced")
    manager = object.__getattribute__(_LOGGER_MANAGER, "__dict__")
    registry, disabled = manager.get("loggerDict"), manager.get("_disable")
    if type(registry) is not dict or type(disabled) is not int:
        return unknown("stdlib manager registry or disable state is opaque")
    hierarchy, seen = [], set()
    current = value
    while current is not None:
        if id(current) in seen:
            return unknown("logger parent graph contains a cycle")
        seen.add(id(current))
        if type(current) not in (_LOGGER_TYPE, _LOGGER_ROOT_TYPE):
            return unknown("logger parent is not an exact stdlib logger")
        fields = object.__getattribute__(current, "__dict__")
        if type(fields) is not dict or not _LOGGER_FIELDS <= fields.keys():
            return unknown("logger has missing stored declaration fields")
        if fields.keys() - _LOGGER_FIELDS - {"manager"}:
            return unknown("logger has additional unprojected instance fields")
        if fields.get("manager", _LOGGER_MANAGER) is not _LOGGER_MANAGER:
            return unknown("logger uses a different manager")
        name, level = fields["name"], fields["level"]
        if type(name) is not str or type(level) is not int:
            return unknown("logger name or level is not a scalar declaration")
        if type(fields["disabled"]) is not bool or type(fields["propagate"]) is not bool:
            return unknown("logger disabled or propagate state is opaque")
        handlers, filters, cache = fields["handlers"], fields["filters"], fields["_cache"]
        if type(handlers) is not list or type(filters) is not list or handlers or filters:
            return unknown("logger handler/filter runtime protocols are not projected")
        if type(cache) is not dict or any(type(k) is not int or type(v) is not bool
                                         for k, v in cache.items()):
            return unknown("logger cache is not scalar declaration state")
        root = current is _LOGGER_ROOT
        if not root and dict.get(registry, name, dataclasses.MISSING) is not current:
            return unknown("logger is not the manager's actual registered object")
        parent = fields["parent"]
        if root and parent is not None:
            return unknown("stdlib root has a noncanonical parent")
        hierarchy.append({
            "name": name, "level": level, "disabled": fields["disabled"],
            "propagate": fields["propagate"], "cache": encode(cache),
            "registered_identity": True, "root_identity": root,
        })
        if root:
            break
        current = parent
    if not hierarchy[-1]["root_identity"]:
        return unknown("logger parent chain does not reach the captured stdlib root")
    return {"kind": "stdlib_logger_declaration", "manager_disable": disabled,
            "hierarchy": hierarchy}


# Only imported backend bindings reported by the finite declaration review.
_IMPORTED_BACKEND_MODULES = (
    'kerykeion.astro_cartography.factory',
    'kerykeion.astrological_subject.factory',
    'kerykeion.charts.drawer',
    'kerykeion.dominants.utils',
    'kerykeion.eclipses.factory',
    'kerykeion.fixed_stars.factory',
    'kerykeion.heliacal.factory',
    'kerykeion.lunations.factory',
    'kerykeion.moon_phase_details.factory',
    'kerykeion.moon_phase_details.utils',
    'kerykeion.mundane_aspects.factory',
    'kerykeion.mundane_aspects.utils',
    'kerykeion.occultations.factory',
    'kerykeion.planetary_nodes.factory',
    'kerykeion.planetary_phenomena.factory',
    'kerykeion.planetary_returns.factory',
    'kerykeion.primary_directions.factory',
    'kerykeion.relocated_chart.factory',
    'kerykeion.retrograde_stations.factory',
    'kerykeion.secondary_progressions.factory',
    'kerykeion.sun_times.utils',
    'kerykeion.void_of_course_moon.factory',
    'kerykeion.void_of_course_moon.utils',
)
_BACKEND_LABEL_MODULES = (
    'kerykeion',
    'kerykeion.astrological_subject.factory',
    'kerykeion.ephemeris_backend',
    'kerykeion.ephemeris_backend.backend',
    'kerykeion.fixed_stars.factory',
)


def backend_namespace_binding(value):
    """Observe the exact shared backend and intrinsic default method receiver.

    Read already-loaded module dictionaries and FunctionType/MethodType fields
    only. No module import, dynamic getattr, backend method or declaration body
    runs. Publication checks identify the current native default; a same-name
    module, changed receiver/declaration or missing canonical owner is not proof.
    """
    backend = sys.modules.get("kerykeion.ephemeris_backend.backend")
    fields = vars(backend) if type(backend) is types.ModuleType else {}
    absent = dataclasses.MISSING
    target = fields.get("ephe", absent)
    owner = fields.get("_backend_module", absent)
    declaration = fields.get("_NATIVE_CALC_UT_PROVIDER", absent)
    namespace = vars(value) if type(value) is types.ModuleType else {}
    module_name = namespace.get("__name__")
    method = namespace.get("calc_ut", absent)
    bound = type(method) is types.MethodType
    function = method.__func__ if bound else method
    code = function.__code__ if type(function) is types.FunctionType else absent
    published = namespace.get("_native_published_callables")
    codes = namespace.get("_native_published_codes")
    return {
        "kind": "backend_namespace",
        "binding": {
            "kind": "module", "name": module_name,
        } if type(value) is types.ModuleType and type(module_name) is str else {
            "kind": "unsupported", "type": qualified(type(value)),
        },
        "target": "kerykeion.ephemeris_backend.backend.ephe",
        "target_present": target is not absent,
        "same_object": value is target,
        "owner": "kerykeion.ephemeris_backend.backend._backend_module",
        "owner_present": owner is not absent,
        "same_owner": value is owner,
        "exact_module": type(value) is types.ModuleType,
        "callable_kind": "bound_method" if bound else (
            "function" if type(method) is types.FunctionType else "other"
        ),
        "receiver_is_namespace": bound and method.__self__ is value,
        "native_declaration_present": declaration is not absent,
        "same_declaration": declaration is not absent and function is declaration,
        "published_callable": type(published) is dict and method is not absent
        and dict.get(published, "calc_ut", absent) is method,
        "published_code": type(codes) is dict and code is not absent
        and dict.get(codes, "calc_ut", absent) is code,
    }


def backend_name_binding(value):
    """Observe a reviewed backend label and its actual shared namespace owner.

    The exact string and canonical label identity are necessary together with
    the already-loaded namespace's receiver/declaration/publication witness.
    Equal text or a matching module name alone never establishes the adaptation.
    """
    backend = sys.modules.get("kerykeion.ephemeris_backend.backend")
    fields = vars(backend) if type(backend) is types.ModuleType else {}
    absent = dataclasses.MISSING
    target = fields.get("BACKEND_NAME", absent)
    return {
        "kind": "backend_name",
        "binding": encode(value),
        "target": "kerykeion.ephemeris_backend.backend.BACKEND_NAME",
        "target_present": target is not absent,
        "same_object": value is target,
        "exact_str": type(value) is str,
        "namespace": backend_namespace_binding(fields.get("ephe", absent)),
    }


def namespace_snapshot(module, inventory, public_objects=None, *, s1=False):
    """Project selected actual declarations and classify imported/current helpers.

    Model fields are covered by their class; absent attributes are not inferred.
    Alias relations include public imported callables but do not verify bodies.
    Module docs use the intrinsic namespace and only exact str/None values;
    opaque or missing values stay unknown without coercion or dynamic lookup.
    """
    if s1:
        inventory = {name: metadata for name, metadata in inventory.items()
                     if not metadata.get('runtime_only') and not any(
                         part.startswith('_') and not (part.startswith('__') and part.endswith('__'))
                         for part in name.split('.'))}
    records = {}
    public = {}
    for name, metadata in inventory.items():
        if metadata.get("runtime_only"):
            records[name] = {
                **metadata,
                "kind": "runtime_only_binding",
                "present_on_import": name in vars(module),
            }
            continue
        if name == "*":
            records[name] = {
                **metadata,
                "kind": "unknown",
                "value": {
                    "kind": "unknown",
                    "reason": "wildcard import requires an explicit selected namespace",
                },
            }
            continue
        if "." in name:
            continue
        if not hasattr(module, name):
            records[name] = {**metadata, "kind": "missing"}
            continue
        value = getattr(module, name)
        public[name] = value
        if inspect.isroutine(value) or (
            callable(value)
            and not isinstance(value, type)
            and typing.get_origin(value) is None
        ):
            records[name] = {
                **metadata,
                "category": "imported_callable"
                if metadata["category"] == "imported_binding"
                else "local_callable",
                "kind": "callable_binding",
                "value": encode(value),
            }
        elif metadata["category"] in {"local_callable", "imported_binding"}:
            records[name] = {
                **metadata,
                "kind": metadata["category"],
                "value": encode(value),
            }
        elif isinstance(value, type) and metadata["category"] == "class":
            records[name] = {
                **metadata,
                "kind": "class_declaration",
                "value": class_declaration(value, s1=s1),
            }
        else:
            records[name] = {**metadata, "kind": "declaration", "value": encode(value)}
        if module.__name__ in {
            "kerykeion.aspects.factory", "kerykeion.aspects.utils",
            "kerykeion.astrological_subject.factory", "kerykeion.heliacal.factory",
            "kerykeion.utilities", "kerykeion.utilities.core",
        } and name == "logger":
            records[name]["value"] = logger_declaration(value)
        if (module.__name__ in (
                "kerykeion.ephemeris_backend", "kerykeion.ephemeris_backend.backend",
                *_IMPORTED_BACKEND_MODULES,
        ) and name == "ephe"):
            records[name]["value"] = backend_namespace_binding(value)
        if module.__name__ in _BACKEND_LABEL_MODULES and name == "BACKEND_NAME":
            records[name]["value"] = backend_name_binding(value)
        if (module.__name__ == "kerykeion.aspects.utils" and name == "_ephe"
                and metadata["category"] == "imported_binding"):
            # Check the actual already-loaded object identity, not an inferred
            # match from the opaque adapter's type/name or a fresh import.
            backend = sys.modules.get("kerykeion.ephemeris_backend.backend")
            target = vars(backend).get("ephe", dataclasses.MISSING) if backend else dataclasses.MISSING
            records[name]["value"] = {
                "kind": "backend_alias",
                "binding": encode(value),
                "target": "kerykeion.ephemeris_backend.backend.ephe",
                "target_present": target is not dataclasses.MISSING,
                "same_object": value is target,
            }
        if s1 and isinstance(value, logging.Logger):
            records[name]['value'] = {'kind': 'logger', 'name': value.name}
        if s1 and name in {'EPHEMERIS_LOCK', 'POLAR_HOUSES_ERROR_TYPES'} and (
                module.__name__ == 'kerykeion.ephemeris_backend'
                or module.__name__ == 'kerykeion.ephemeris_backend.backend'):
            records[name]['category'] = 's1_runtime_binding'
    for name, metadata in inventory.items():
        if metadata["category"] != "field":
            continue
        owner, field_name = name.rsplit(".", 1)
        container = records.get(owner)
        if not container or container.get("kind") != "class_declaration":
            records[name] = {
                **metadata,
                "kind": "field",
                "value": {
                    "kind": "unknown",
                    "reason": "containing class is not a projected declaration",
                },
            }
            continue
        declaration = container["value"]
        field = next(
            (
                value
                for value in declaration.get("fields", [])
                if value["name"] == field_name
            ),
            None,
        )
        if field is not None:
            records[name] = {**metadata, "kind": "field", "value": field}
        else:
            value = getattr(getattr(module, owner), field_name, dataclasses.MISSING)
            records[name] = {**metadata, "kind": "field", "value": encode(value)}
    if public_objects is not None:
        public_objects.update(
            {module.__name__ + "." + name: value for name, value in public.items()}
        )
    module_doc = dataclasses.MISSING
    for doc_name, doc_value in dict.items(_MODULE_NAMESPACE.__get__(module)):
        if type(doc_name) is str and doc_name == "__doc__":
            module_doc = doc_value
            break
    doc = (encode(module_doc) if module_doc is None or type(module_doc) is str else
           {"kind": "unknown", "reason": "module doc is not an exact str or None"})
    return {
        "doc": doc,
        "symbols": records,
        # Inventory absence does not prove namespace absence: exec/globals can
        # expose a guarded name without a corresponding candidate AST binding.
        "namespace_names": sorted(name for name in vars(module) if type(name) is str),
        "namespace_has_dynamic_access": type(module) is not types.ModuleType
        or "__getattr__" in vars(module),
        "public_aliases": aliases(public),
        "public_alias_targets": alias_targets(public, module.__name__),
        "all": encode(getattr(module, "__all__", None)),
        "annotations": encode({name: value for name, value in getattr(module, "__annotations__", {}).items()
                               if not s1 or not name.startswith('_')}),
    }


def error_record(error):
    """Report import/projection errors without application traceback normalization."""
    return {"type": qualified(type(error)), "message": str(error)}


def snapshot_modules(modules, root=None, scratch_root=None, *, s1=False):
    """Import selected modules in an owned scratch and capture bounded effects.

    Scratch HOME/cache paths isolate normal import writes. Network/subprocess and
    writes outside scratch are refused and recorded as unknown import effects;
    no ephemeris calculation, default constructor or transport is invoked here.
    Each authoritative invocation belongs in its own interpreter process.
    """
    if root is not None:
        source_root = Path(root).resolve()
        sys.path.insert(0, str(source_root))
        if (source_root / "cli").is_dir():
            sys.path.insert(0, str(source_root / "cli"))
    records, public_objects = {}, {}
    manager = (
        tempfile.TemporaryDirectory(prefix="kerykeion-declarations-")
        if scratch_root is None
        else contextlib.nullcontext(str(scratch_root))
    )
    with manager as scratch:
        scratch = Path(scratch).resolve()
        environment = {
            name: os.environ.get(name)
            for name in ("HOME", "XDG_CACHE_HOME", "MPLCONFIGDIR")
        }
        previous_cwd = Path.cwd()
        os.chdir(scratch)
        os.environ.update(
            HOME=str(scratch),
            XDG_CACHE_HOME=str(scratch / "cache"),
            MPLCONFIGDIR=str(scratch / "matplotlib"),
        )
        events = []
        active = True

        def audit(event, args):
            if not active:
                return
            if event in {"socket.connect", "subprocess.Popen", "os.system"}:
                events.append({"operation": event, "result": "refused"})
                raise RuntimeError("declaration snapshot refuses " + event)
            writing = False
            path = None
            if event == "open":
                path, mode, flags = args
                writing = (
                    isinstance(mode, str) and any(c in mode for c in "wax+")
                ) or (
                    isinstance(flags, int)
                    and bool(
                        flags
                        & (
                            os.O_WRONLY
                            | os.O_RDWR
                            | os.O_CREAT
                            | os.O_TRUNC
                            | os.O_APPEND
                        )
                    )
                )
            elif event in {"os.mkdir", "os.remove", "os.rmdir", "os.rename"}:
                path, writing = args[0], True
            if writing and isinstance(path, (str, bytes, os.PathLike)):
                actual = Path(os.fsdecode(path)).resolve()
                inside = actual == scratch or scratch in actual.parents
                caller = sys._getframe(1).f_globals.get("__name__")
                frame = sys._getframe(1)
                origin = caller
                while frame and origin in {"os", "pathlib", "pathlib._local"}:
                    frame = frame.f_back
                    origin = frame.f_globals.get("__name__") if frame else origin
                events.append(
                    {
                        "operation": event,
                        "caller_module": caller,
                        "origin_module": origin,
                        "existing_directory": actual.is_dir()
                        if event == "os.mkdir"
                        else None,
                        "path": str(actual.relative_to(scratch))
                        if inside
                        else str(actual),
                        "result": "allowed" if inside else "refused",
                    }
                )
                if not inside:
                    raise RuntimeError(
                        "declaration snapshot refuses write outside scratch"
                    )

        sys.addaudithook(audit)
        try:
            for name in modules:
                stdout, stderr = io.StringIO(), io.StringIO()
                start = len(events)
                with (
                    contextlib.redirect_stdout(stdout),
                    contextlib.redirect_stderr(stderr),
                    warnings.catch_warnings(record=True) as caught,
                ):
                    warnings.simplefilter("always")
                    try:
                        module = importlib.import_module(name)
                        path = Path(module.__file__)
                        inventory = scan_declarations(path.read_text())
                        record = namespace_snapshot(module, inventory, public_objects, s1=s1)
                        record["file"] = str(path.resolve())
                        record["source_path"] = name.replace(".", "/") + (
                            "/__init__.py" if path.name == "__init__.py" else ".py"
                        )
                        if name == "kerykeion_cli" or name.startswith("kerykeion_cli."):
                            record["source_path"] = "cli/" + record["source_path"]
                    except Exception as error:  # noqa: BLE001 - import remains unknown
                        record = {"error": error_record(error)}
                record["import_effects"] = {
                    "stdout": stdout.getvalue(),
                    "stderr": stderr.getvalue(),
                    "warnings": [
                        {"type": qualified(w.category), "message": str(w.message)}
                        for w in caught
                    ],
                    "operations": events[start:],
                }
                records[name] = record
        finally:
            active = False
            os.chdir(previous_cwd)
            for name, value in environment.items():
                if value is None:
                    os.environ.pop(name, None)
                else:
                    os.environ[name] = value
    extension = sys.modules.get("kerykeion._native")
    extension_path = getattr(extension, "__file__", None)
    return {
        "schema": 1,
        "runtime": {
            "python": sys.version,
            "interpreter": sys.executable,
            "extension": extension_path,
            "extension_sha256": hashlib.sha256(
                Path(extension_path).read_bytes()
            ).hexdigest()
            if extension_path
            else None,
            "candidate_mode": "development_root" if root is not None else "installed",
            "dependencies": {
                name: importlib.metadata.version(name)
                for name in ("pydantic", "pydantic-core")
            },
        },
        "modules": records,
        "public_aliases": aliases(public_objects),
    }


def contains_unknown(value):
    """Recognize unsupported/default/schema dependencies recursively."""
    if isinstance(value, dict):
        return (
            value.get("kind") in {"unsupported", "unknown"}
            or value.get("status") == "unknown"
            or any(contains_unknown(v) for v in value.values())
        )
    return isinstance(value, list) and any(contains_unknown(v) for v in value)


def compiler_assignment_difference(left, right):
    """Separate one CPython body-derived inventory without granting parity.

    Only the reserved ordinary-class __static_attributes__ tuple of distinct
    identifier strings is recognized. Original values remain in the snapshots.
    A differing inventory leaves class/runtime verification explicitly unknown;
    every other declaration difference keeps its ordinary verdict.
    """
    def extract(value):
        if (type(value) is not dict
                or value.get("kind") != "ordinary_class_declaration"
                or type(value.get("members")) is not list):
            return None
        members = value["members"]
        if any(type(item) is not dict or set(item) != {"name", "value"}
               or type(item["name"]) is not str for item in members):
            return None
        if len({item["name"] for item in members}) != len(members):
            return None
        selected = next((item["value"] for item in members
                         if item["name"] == "__static_attributes__"), None)
        if (type(selected) is not dict or set(selected) != {"kind", "items"}
                or selected["kind"] != "tuple" or type(selected["items"]) is not list):
            return None
        names = []
        for item in selected["items"]:
            if (type(item) is not dict or set(item) != {"kind", "value"}
                    or item["kind"] != "str" or type(item["value"]) is not str
                    or not item["value"].isidentifier()):
                return None
            names.append(item["value"])
        if len(set(names)) != len(names):
            return None
        return ({**value, "members": [item for item in members
                                     if item["name"] != "__static_attributes__"]}, names)

    old, new = extract(left), extract(right)
    if (old is None or new is None or left.get("name") != right.get("name")
            or old[1] == new[1]):
        return None
    return old[0], new[0], old[1], new[1]


def alias_targets_equal(left, right):
    """Compare exact, uniquely named public target identities, not AST order.

    The collector emits these records in static inventory order, which is not
    module namespace or import-effect order. Index only this bounded record
    shape; duplicates, malformed records and false identities cannot pass.
    Unknown records remain unknown through the ordinary comparator. Neither
    snapshot is reordered or modified, so diagnostics retain the original lists.
    """
    def index(records):
        if type(records) is not list:
            return None
        result = {}
        for record in records:
            if (type(record) is not dict
                    or set(record) != {"name", "target", "identity", "status"}
                    or type(record["name"]) is not str
                    or type(record["target"]) is not str
                    or record["status"] != "tested"
                    or record["identity"] is not True
                    or record["name"] in result):
                return None
            result[record["name"]] = record
        return result

    source, candidate = index(left), index(right)
    return source is not None and candidate is not None and source == candidate


def compare_snapshots(source, candidate, allowed_differences=(), *, s1=False):
    """Return per-category evidence; never update coverage or grant closure.

    Approved differences are exact paths supplied by the reviewer, not broad
    ignores. Imported/local callable records are classified, not body-verified.
    Missing/unknown source declarations cannot become passing rows.
    """
    allowed = {item["path"]: item for item in allowed_differences}
    results = []

    def compare(path, category, left, right):
        inventory = compiler_assignment_difference(left, right) if category == "class" else None
        if inventory is not None:
            left, right, source_names, candidate_names = inventory
            results.append({
                "path": path + ".__static_attributes__",
                "category": "compiler_instance_assignment_inventory",
                "status": "classified",
                "source_names": source_names, "candidate_names": candidate_names,
                "scope": "CPython implementation-body assignment inventory; native initialization and instance state require separate proof.",
            })
        approval = allowed.get(path)
        equal = (alias_targets_equal(left, right)
                 if category == "public_alias_target_identity" else left == right)
        if equal and not (contains_unknown(left) or contains_unknown(right)):
            status = "pass"
        elif approval and approved_values(path, left, right, approval):
            status = "approved_difference"
        elif contains_unknown(left) or contains_unknown(right):
            status = "unknown"
        else:
            status = "different"
        row = {"path": path, "category": category, "status": status}
        alias_fields = {
            "cross_module_public_alias_identity": "alias_relations",
            "public_alias_target_identity": "alias_targets",
        }
        if status == "different" and category in alias_fields:
            # Existing snapshots contain only published names, target metadata
            # and identity booleans here. Retain their exact order so an order
            # difference remains diagnosable; no repr, id or fresh lookup runs.
            row[alias_fields[category]] = {"source": left, "candidate": right}
        if inventory is not None and status in {"pass", "approved_difference"}:
            row["status"] = "unknown"
            row["reason"] = "Compiler assignment inventory differs; declaration comparison cannot verify native initialization or runtime attributes."
        results.append(row)

    if s1:
        results.append({'path': '<public_aliases>', 'category': 'cross_module_public_alias_identity',
                        'status': 'classified', 'scope': 'S1 excludes function/cache identity graphs.'})
    elif any(
        "error" in record
        for envelope in (source, candidate)
        for record in envelope["modules"].values()
    ):
        results.append(
            {
                "path": "<public_aliases>",
                "category": "cross_module_public_alias_identity",
                "status": "unknown",
                "reason": "one or more modules could not be projected",
            }
        )
    else:
        compare(
            "<public_aliases>",
            "cross_module_public_alias_identity",
            source["public_aliases"],
            candidate["public_aliases"],
        )
    for name, left in source["modules"].items():
        right = candidate["modules"].get(name)
        if right is None:
            results.append({"path": name, "category": "module", "status": "missing"})
            continue
        if "error" in left or "error" in right:
            results.append(
                {
                    "path": name,
                    "category": "import",
                    "status": "unknown",
                    "source_error": left.get("error"),
                    "candidate_error": right.get("error"),
                }
            )
            continue
        uncaptured_doc = {"kind": "unknown", "reason": "module doc was not captured"}
        if not s1:
            compare(name + ".__doc__", "module_doc",
                    left.get("doc", uncaptured_doc), right.get("doc", uncaptured_doc))
        compare(name + ".__all__", "exports", left["all"], right["all"])
        compare(
            name + ".<annotations>",
            "module_annotations",
            left["annotations"],
            right["annotations"],
        )
        if not s1:
            compare(
                name + ".<aliases>",
                "public_alias_identity",
                left["public_aliases"],
                right["public_aliases"],
            )
            compare(
                name + ".<alias_targets>",
                "public_alias_target_identity",
                left["public_alias_targets"],
                right["public_alias_targets"],
            )
        if s1:
            results.append({'path': name + '.<import_effects>',
                            'category': 'bounded_import_effects', 'status': 'classified',
                            'scope': 'S1 excludes cold-import and CPython runtime effects.'})
        elif any(
            event.get("result") == "refused"
            for record in (left, right)
            for event in record["import_effects"]["operations"]
        ):
            results.append(
                {
                    "path": name + ".<import_effects>",
                    "category": "bounded_import_effects",
                    "status": "unknown",
                    ("reason"): (
                        "import attempted forbidden IO even if it handled refusal"
                    ),
                }
            )
        else:
            compare(
                name + ".<import_effects>",
                "bounded_import_effects",
                left["import_effects"],
                right["import_effects"],
            )
        for symbol, original in left["symbols"].items():
            path = name + "." + symbol
            other = right["symbols"].get(symbol)
            category = original["category"]
            if s1 and category == 's1_runtime_binding':
                present = other is not None and other.get('kind') != 'missing'
                results.append({'path': path, 'category': category if present else 'declaration',
                                'status': 'classified' if present else 'missing',
                                'scope': 'S1 excludes runtime locks and vendor exception identities; names stay public.'})
            elif original.get("runtime_only"):
                status = "classified"
                if original.get("present_on_import") or (
                    other is not None and other.get("present_on_import")
                ):
                    status = "unknown"
                elif ("namespace_names" not in right
                      or left.get("namespace_has_dynamic_access", True)
                      or right.get("namespace_has_dynamic_access", True)):
                    status = "unknown"
                elif symbol in right["namespace_names"]:
                    status = "different"
                elif other is not None and not other.get("runtime_only"):
                    status = "different"
                results.append({
                    "path": path,
                    "category": "runtime_only_binding",
                    "status": status,
                    "scope": "Original route ID and guarded executable obligation retained; not imported declaration parity.",
                })
            elif category in {"local_callable", "imported_callable"}:
                results.append(
                    {
                        "path": path,
                        "category": category,
                        "status": "classified",
                        "source_kind": original["kind"],
                        "candidate_kind": other["kind"] if other else "missing",
                    }
                )
            elif other is None or other.get("kind") == "missing":
                results.append(
                    {"path": path, "category": category, "status": "missing"}
                )
            else:
                compare(path, category, original.get("value"), other.get("value"))
        for symbol, record in right["symbols"].items():
            if symbol not in left["symbols"]:
                results.append(
                    {
                        "path": name + "." + symbol,
                        "category": "candidate_helper"
                        if record["private"]
                        else "candidate_only",
                        "status": "classified",
                    }
                )
    for name, record in source["modules"].items():
        if "error" in record:
            continue
        for verdict in results:
            prefix = name + "."
            symbol = verdict["path"].removeprefix(prefix)
            if verdict["path"].startswith(prefix) and symbol in record["symbols"]:
                verdict["source_id"] = record["source_path"] + ":" + symbol
        module_checks = [
            v
            for v in results
            if (
                v.get("source_id", "").startswith(record["source_path"] + ":")
                or v["path"]
                in {
                    name + ".__doc__",
                    name + ".__all__",
                    name + ".<annotations>",
                    name + ".<aliases>",
                    name + ".<alias_targets>",
                    name + ".<import_effects>",
                }
            )
            and v["category"]
            in {
                "module_doc",
                "exports",
                "module_annotations",
                "public_alias_identity",
                "public_alias_target_identity",
                "bounded_import_effects",
                "field",
                "class",
                "declaration",
                "imported_binding",
            }
            and not (s1 and v['category'] == 'bounded_import_effects')
        ]
        status = (
            "pass"
            if module_checks
            and all(
                v["status"] in {"pass", "approved_difference"} for v in module_checks
            )
            else "unknown"
        )
        results.append(
            {
                "path": name + ".<module>",
                "source_id": record["source_path"] + ":<module>",
                "category": "declaration_metadata_module",
                "status": status,
                ("scope"): (
                    "public declarations/signatures/exports only; S1 excludes private/runtime metadata"
                    if s1 else "metadata/import effects only; callable bodies separately owned"
                ),
            }
        )
    return {
        "schema": 1,
        "scope": "declaration metadata only; no automatic closure",
        "source_runtime": source["runtime"],
        "candidate_runtime": candidate["runtime"],
        "verdicts": results,
    }


def run_snapshot(python, modules, root=None, scratch_root=None, *, s1=False):
    """Project admitted source without reading or writing caller bytecode caches."""
    command = [str(python), "-B", str(Path(__file__).resolve()), "--snapshot"]
    if s1:
        command.append('--s1')
    for module in modules:
        command.extend(("--module", module))
    if root is not None:
        command.extend(("--snapshot-root", str(root)))
    if scratch_root is not None:
        command.extend(("--snapshot-scratch", str(scratch_root)))
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1", PYTHONHASHSEED="0")
    env.pop("PYTHONPATH", None)
    # -B prevents writes but still reads existing bytecode. Give each child an
    # empty, disposable cache namespace so only admitted source is compiled.
    with tempfile.TemporaryDirectory(prefix="kerykeion-declaration-bytecode-") as cache:
        env["PYTHONPYCACHEPREFIX"] = str(Path(cache) / "cache")
        result = subprocess.run(
            command, env=env, text=True, capture_output=True, check=True
        )
    return json.loads(result.stdout)


def run_pair(
    source_python, candidate_python, modules, source_root, candidate_root=None, *, s1=False
):
    """Use identical owned HOME/CWD paths with independently initialized children.

    Source code admission must precede this projection. Source-created scratch
    contents are removed before candidate execution; only the verifier-created
    child directory is removed. Values remain exact, never path-normalized.
    """
    with tempfile.TemporaryDirectory(prefix="kerykeion-declaration-pair-") as folder:
        scratch = Path(folder) / "context"
        scratch.mkdir()
        source = run_snapshot(source_python, modules, source_root, scratch, s1=s1)
        shutil.rmtree(scratch)
        scratch.mkdir()
        candidate = run_snapshot(candidate_python, modules, candidate_root, scratch, s1=s1)
        return source, candidate


def approved_values(path, source, candidate, approval):
    """Match exact approved values or one reviewed CLI membership adaptation.

    The CLI field set is unordered and its insertion of approved backend fields
    can change iteration order. Both encodings must still contain exactly the
    reviewed typed string members, once each; no arbitrary set is normalized.
    """
    if path != approval.get("path"):
        return False
    if approval.get("profile") != "cli_native_backend_fields":
        return source == approval["source"] and candidate == approval["candidate"]
    if path != "kerykeion_cli.app._INTERNAL":
        return False

    def members(value, expected):
        if not (isinstance(value, dict) and set(value) == {"kind", "members", "iteration"}
                and value["kind"] == "frozenset"):
            return False
        encoded = [{"kind": "str", "value": name} for name in sorted(expected)]

        def canonical(values):
            return sorted(values, key=lambda item: json.dumps(item, sort_keys=True))

        return (isinstance(value["members"], list) and isinstance(value["iteration"], list)
                and canonical(value["members"]) == canonical(encoded)
                and canonical(value["iteration"]) == canonical(encoded))

    original = {"handler", "menu", "traceback", "warnings_as_errors", "envelope"}
    current = original | {"backend_selection", "ephe_path", "leb_file"}
    return members(source, original) and members(candidate, current)


def _backend_namespace_profiles():
    """Return only the exact reviewed Source and native-default metadata shapes."""
    shared = {
        "kind": "backend_namespace",
        "target": "kerykeion.ephemeris_backend.backend.ephe",
        "target_present": True,
        "same_object": True,
        "owner": "kerykeion.ephemeris_backend.backend._backend_module",
        "owner_present": True,
        "same_owner": True,
        "exact_module": True,
    }
    return (
        {
            **shared,
            "binding": {"kind": "module", "name": "libephemeris"},
            "callable_kind": "function",
            "receiver_is_namespace": False,
            "native_declaration_present": False,
            "same_declaration": False,
            "published_callable": False,
            "published_code": False,
        },
        {
            **shared,
            "binding": {"kind": "module", "name": "swisseph"},
            "callable_kind": "bound_method",
            "receiver_is_namespace": True,
            "native_declaration_present": True,
            "same_declaration": True,
            "published_callable": True,
            "published_code": True,
        },
    )


def approved_adaptations(modules, version=False, native_swiss=False,
                         native_cli_backend_fields=False):
    """Describe only the reviewed exact version and native-backend differences.

    The existing-directory Skyfield startup attempt creates no directory. Only
    that exact event with an empty candidate effect stream is admitted; actual
    writes, network, other paths/origins or warnings remain different/unknown.
    """
    approvals = []
    for name in modules:
        if version:
            approvals.append(
                {
                    "path": name + ".__version__",
                    "source": encode("6.0.3"),
                    "candidate": encode("7.0.0"),
                }
            )
        if native_swiss:
            approvals.append(
                {
                    "path": name + ".<import_effects>",
                    "source": {
                        "stdout": "",
                        "stderr": "",
                        "warnings": [],
                        "operations": [
                            {
                                "operation": "os.mkdir",
                                "caller_module": "os",
                                "origin_module": "skyfield.iokit",
                                "existing_directory": True,
                                "path": ".",
                                "result": "allowed",
                            }
                        ],
                    },
                    "candidate": {
                        "stdout": "",
                        "stderr": "",
                        "warnings": [],
                        "operations": [],
                    },
                }
            )
    if native_swiss:
        if "kerykeion.ephemeris_backend" in modules:
            # Preserve the complete pinned package purpose and patching example;
            # only the explicitly approved default-backend parenthetical differs.
            original_doc = (
                '\n'
                'Ephemeris Backend\n'
                '\n'
                'Selects and configures the ephemeris engine (libephemeris by'
                ' default,\n'
                'swisseph on request) and exposes it as a single shared modul'
                'e object,\n'
                'plus the locking primitives that serialize access to it.\n'
                '\n'
                'The package name keeps the "backend" in it on purpose: it si'
                'ts next to\n'
                '``ephemeris_data``, and a bare ``ephemeris`` would blur the '
                'two.\n'
                '\n'
                'Re-exporting ``ephe`` is safe: it is a module object bound o'
                'nce at import\n'
                'time, so a test patching ``kerykeion.ephemeris_backend.backe'
                'nd.ephe.calc_ut``\n'
                'mutates the very object every caller holds — unlike a re-exp'
                'orted value,\n'
                'which would leave the patch stranded on the package namespac'
                'e.\n'
                '\n'
                'The main entry points are:\n'
                '    - ephe\n'
                '    - BACKEND_NAME\n'
            )
            approvals.append({
                "path": "kerykeion.ephemeris_backend.__doc__",
                "source": encode(original_doc),
                "candidate": encode(original_doc.replace(
                    "(libephemeris by default,\nswisseph on request)",
                    "(swisseph by default,\nlibephemeris on request)",
                )),
            })
        if "kerykeion.aspects.utils" in modules:
            alias = {
                "kind": "backend_alias",
                "target": "kerykeion.ephemeris_backend.backend.ephe",
                "target_present": True,
                "same_object": True,
            }
            approvals.append({
                "path": "kerykeion.aspects.utils._ephe",
                "source": {**alias, "binding": {"kind": "module", "name": "libephemeris"}},
                "candidate": {**alias, "binding": {"kind": "module", "name": "swisseph"}},
            })
        source_namespace, candidate_namespace = _backend_namespace_profiles()
        for name in (
            "kerykeion.ephemeris_backend", "kerykeion.ephemeris_backend.backend",
            *_IMPORTED_BACKEND_MODULES,
        ):
            if name in modules:
                approvals.append({
                    "path": name + ".ephe",
                    "source": source_namespace,
                    "candidate": candidate_namespace,
                })
        for name in _BACKEND_LABEL_MODULES:
            if name not in modules:
                continue
            shared = {
                "kind": "backend_name",
                "target": "kerykeion.ephemeris_backend.backend.BACKEND_NAME",
                "target_present": True, "same_object": True, "exact_str": True,
            }
            approvals.append({
                "path": name + ".BACKEND_NAME",
                "source": {**shared, "binding": encode("libephemeris"),
                           "namespace": source_namespace},
                "candidate": {**shared, "binding": encode("swisseph"),
                              "namespace": candidate_namespace},
            })
    if native_cli_backend_fields and "kerykeion_cli.app" in modules:
        approvals.append({
            "path": "kerykeion_cli.app._INTERNAL",
            "profile": "cli_native_backend_fields",
        })
    return approvals


def main(argv=None):
    """Compare selected immutable-source/installed modules and print evidence."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--module", action="append", required=True)
    parser.add_argument("--source-root", type=Path)
    parser.add_argument("--source-python", type=Path)
    parser.add_argument("--candidate-python", type=Path)
    parser.add_argument("--candidate-root", type=Path)
    parser.add_argument('--s1', action='store_true',
                        help='Check public Kerykeion metadata without private/runtime emulation')
    parser.add_argument(
        "--reference-repo", type=Path, default=Path(__file__).resolve().parents[2]
    )
    parser.add_argument(
        "--approve-version",
        action="store_true",
        help="Surface only exact6.0.3 to7.0.0 version declarations as approved",
    )
    parser.add_argument(
        "--approve-native-swiss",
        action="store_true",
        help="Surface only reviewed shared ephe binding adaptation as approved",
    )
    parser.add_argument(
        "--approve-native-cli-backend-fields",
        action="store_true",
        help="Approve only exact Source parser fields plus backend_selection/ephe_path/leb_file",
    )
    parser.add_argument("--snapshot", action="store_true", help=argparse.SUPPRESS)
    parser.add_argument("--snapshot-root", type=Path, help=argparse.SUPPRESS)
    parser.add_argument("--snapshot-scratch", type=Path, help=argparse.SUPPRESS)
    args = parser.parse_args(argv)
    if args.snapshot:
        print(
            json.dumps(
                snapshot_modules(
                    args.module, args.snapshot_root, args.snapshot_scratch, s1=args.s1
                ),
                allow_nan=False,
            )
        )
        return 0
    for name in ("source_root", "source_python", "candidate_python"):
        if getattr(args, name) is None:
            parser.error("--" + name.replace("_", "-") + " is required")
    verify_source(
        args.source_root,
        args.reference_repo,
        include_cli=any(
            name == "kerykeion_cli" or name.startswith("kerykeion_cli.")
            for name in args.module
        ),
    )
    source, candidate = run_pair(
        args.source_python,
        args.candidate_python,
        args.module,
        args.source_root,
        args.candidate_root,
        s1=args.s1,
    )
    approvals = approved_adaptations(
        args.module, args.approve_version, args.approve_native_swiss,
        args.approve_native_cli_backend_fields,
    )
    output = compare_snapshots(source, candidate, approvals, s1=args.s1)
    output["source_pin"] = PIN
    print(json.dumps(output, indent=2, allow_nan=False))
    return int(
        any(
            v["status"] in {"different", "missing", "unknown"}
            for v in output["verdicts"]
        )
    )


if __name__ == "__main__":
    raise SystemExit(main())
