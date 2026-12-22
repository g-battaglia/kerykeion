"""Describe public imports, signatures, documentation, and models without native calls.

Usage: python tools/snapshot/run.py --out DIR --select 'api/*'
"""

import importlib
import inspect
import json
import re
from pathlib import Path


# The facade uses sentinels to distinguish omission from None. Keep their
# types in signatures but not process-specific addresses.
OBJECT_ADDRESS = re.compile(r"<(object|builtins\.DrawerUnset) object at 0x[0-9a-fA-F]+>")
HOME_CONSTANTS = {"DEFAULT_SWEPH_DOWNLOAD_DIR", "DEFAULT_GEONAMES_CACHE_NAME"}
LOCK_ADDRESS = re.compile(r"(<\w+ _thread\.RLock object owner=\d+ count=\d+ at )0x[0-9a-fA-F]+>")


def stable(text: str) -> str:
    """Normalize only the addresses of known object defaults."""
    return OBJECT_ADDRESS.sub(r"<\1 sentinel>", text)


def encode(value) -> bytes:
    """Emit field order as discovered by the public API."""
    return (json.dumps(value, ensure_ascii=True, indent=2, allow_nan=False) + "\n").encode()


def modules():
    """Discover importable modules in the installed package, excluding entry scripts."""
    import kerykeion

    root = Path(kerykeion.__file__).resolve().parent
    names = {"kerykeion"}
    for path in root.rglob("*.py"):
        parts = path.relative_to(root).with_suffix("").parts
        if parts[-1] == "__init__":
            parts = parts[:-1]
        if all(part.isidentifier() and not part.startswith("_") for part in parts):
            names.add(".".join(("kerykeion", *parts)))
    return sorted(names)


def public_names(module):
    """Include declared lazy exports even if they are absent from dir()."""
    return sorted(set(getattr(module, "__all__", ())) | {name for name in dir(module) if not name.startswith("_")})


def owned(value):
    """Exclude incidental third-party imports and inherited third-party APIs."""
    module = getattr(value, "__module__", None)
    return module == "kerykeion" or (module is not None and module.startswith("kerykeion."))


def method_members(cls):
    """Inspect callable methods and property accessors without running descriptors."""
    for name in dir(cls):
        if name.startswith("_"):
            continue
        raw = inspect.getattr_static(cls, name)
        if isinstance(raw, property):
            value = raw.fget
        elif isinstance(raw, (classmethod, staticmethod)):
            value = getattr(cls, name)
        else:
            value = raw
        if callable(value) and owned(value):
            yield name, value


def signature(value):
    """Keep the signature's exact visible spelling, modulo sentinel addresses."""
    try:
        return stable(str(inspect.signature(value)))
    except (ValueError, TypeError):
        return None


def repr_value(attribute, value):
    """Preserve ordered data and replace only the home prefix of known paths."""
    if isinstance(value, (set, frozenset)):
        return {"container": type(value).__name__, "value": sorted(stable(repr(item)) for item in value)}
    result = stable(repr(value))
    if attribute == "EPHEMERIS_LOCK":
        result = LOCK_ADDRESS.sub(r"\1<address>>", result)
    if attribute in HOME_CONSTANTS and isinstance(value, (Path, str)) and Path(value).is_relative_to(Path.home()):
        home = repr(str(Path.home()))[1:-1]
        result = result.replace(home, "<snapshot-home>", 1)
    return result


def module_surface(name):
    """Return the exported names, callable metadata, constants and schemas."""
    module = importlib.import_module(name)
    exported = getattr(module, "__all__", None)
    members, schemas = {}, {}
    for attribute in public_names(module):
        value = getattr(module, attribute)
        if callable(value) and (owned(value) or exported is not None and attribute in exported):
            members[attribute] = {"signature": signature(value), "doc": value.__doc__}
            if inspect.isclass(value):
                methods = {method: {"signature": signature(function), "doc": function.__doc__}
                           for method, function in method_members(value)}
                if methods:
                    members[attribute]["methods"] = methods
                if hasattr(value, "model_json_schema"):
                    schemas[attribute] = value.model_json_schema()
        elif attribute.isupper() and not inspect.ismodule(value):
            members[attribute] = {"value": repr_value(attribute, value)}
    return {"api.json": encode({"all": exported, "dir": dir(module), "members": members}),
            "schemas.json": encode(schemas)}


def instance_surface(factory):
    """Describe attributes on a constructed object, including public properties."""
    instance = factory()
    return {"attributes.json": encode([name for name in dir(instance) if not name.startswith("_")])}


def callable_targets():
    """Identify traceable Python bodies, native functions and default constructors."""
    def key(value):
        return value if inspect.isbuiltin(value) else getattr(value, "__code__", None)

    for name in modules():
        module = importlib.import_module(name)
        for attribute in public_names(module):
            value = getattr(module, attribute)
            if not callable(value) or not owned(value):
                continue
            qualified = f"{name}.{attribute}"
            if inspect.isclass(value):
                constructor = key(value.__init__)
                yield qualified, constructor, value.__init__ is object.__init__ or not owned(value.__init__) and constructor is None
                for method, function in method_members(value):
                    yield f"{qualified}.{method}", key(function), False
            else:
                yield qualified, key(value), False
