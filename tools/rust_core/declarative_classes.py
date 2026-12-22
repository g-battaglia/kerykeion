"""Nonexecuting ordinary-class and exact typing.Protocol declaration metadata.

This projects declarations, not callable bodies, descriptor results, structural
instance checks or ABC registry/cache membership. Unknowns remain transitive.
"""

import ast
import collections.abc
import dataclasses
import dis
import enum
import inspect
import keyword
import types
import typing
import typing_extensions

from pydantic import BaseModel


_TYPE_FIELDS = type.__dict__
_PROTOCOL_META = type(typing.Protocol)
_LEGACY_METAS = (type(BaseModel), type(enum.Enum), vars(typing).get("_TypedDictMeta"),
                 vars(typing_extensions).get("_TypedDictMeta"))
_ABC_DATA_TYPE = type(_TYPE_FIELDS["__dict__"].__get__(typing.Protocol, _PROTOCOL_META).get("_abc_impl"))
_ALIAS_TYPES = (
    type(typing.List[int]), type(typing.Union[int, str]), type(typing.Literal["x"]),
    type(typing.Annotated[int, "x"]), type(typing.Callable[[int], str]),
    types.GenericAlias, types.UnionType,
)
_LITERAL_CONSTRUCTOR = typing.Literal
_UNION_CONSTRUCTOR = typing.Union
_BUILTIN_LIST = list


def namespace(value):
    """Read a class's raw mapping through type's fixed intrinsic descriptor."""
    return _TYPE_FIELDS["__dict__"].__get__(value, type(value))


def name(value):
    """Return a nominal class token without metaclass lookup or descriptors."""
    raw = namespace(value)
    if any(type(key) is not str for key in raw):
        return unknown("non-string nominal class namespace key")
    module = _TYPE_FIELDS["__module__"].__get__(value, type(value))
    qualname = _TYPE_FIELDS["__qualname__"].__get__(value, type(value))
    if type(module) is not str or type(qualname) is not str:
        return {"kind": "unknown", "reason": "non-string class identity"}
    return module + "." + qualname


def unknown(reason):
    """Retain a transitive unknown rather than invoking unsupported protocols."""
    return {"kind": "unknown", "reason": reason}


def literal(value, seen=()):
    """Project exact stored values and nominal annotations without callbacks."""
    kind = type(value)
    if value is None:
        return {"kind": "none"}
    if any(kind is known for known in (bool, int, str)):
        return {"kind": kind.__name__, "value": value}
    if kind is float:
        import struct
        return {"kind": "float", "bits": struct.pack("!d", value).hex()}
    if kind is bytes:
        return {"kind": "bytes", "hex": value.hex()}
    if value is Ellipsis:
        return {"kind": "ellipsis"}
    if id(value) in seen:
        return {"kind": "cycle", "position": seen.index(id(value))}
    seen = (*seen, id(value))
    if any(kind is known for known in (list, tuple)):
        return {"kind": kind.__name__, "items": [literal(item, seen) for item in value]}
    if kind is dict:
        return {"kind": "dict", "items": [[literal(k, seen), literal(v, seen)] for k, v in value.items()]}
    if any(kind is known for known in (set, frozenset)):
        import json
        items = [literal(item, seen) for item in value]
        return {"kind": kind.__name__, "iteration": items,
                "members": sorted(items, key=lambda item: json.dumps(item, sort_keys=True))}
    if value is typing.Any:
        return {"kind": "annotation", "origin": "typing.Any", "arguments": []}
    if any(kind is known for known in _ALIAS_TYPES):
        origin = typing.get_origin(value)
        token = name(origin) if issubclass(type(origin), type) else (
            "typing.Union" if origin is typing.Union else
            "typing.Literal" if origin is typing.Literal else
            "typing.Annotated" if origin is typing.Annotated else None)
        if token is None:
            return unknown("unsupported annotation origin")
        return {"kind": "annotation", "origin": token,
                "arguments": [literal(item, seen) for item in typing.get_args(value)]}
    if kind is typing.ForwardRef:
        return {"kind": "forward_reference", "value": object.__getattribute__(value, "__forward_arg__")}
    if issubclass(type(value), type):
        return {"kind": "type", "name": name(value)}
    return unknown("unsupported stored declaration value")


def constant_annotations(callback):
    """Read only a compiler-exact constant-string annotation declaration.

    Future-annotations thunks construct a literal dictionary. Inspect its final
    LOAD_CONST/BUILD_MAP sequence, then independently compile that declaration
    and require the complete executable code/constant shape to match. Neither
    code object is executed. Global names, closures, custom callback bodies and
    every other bytecode shape remain unknown, even if a result looks similar.
    """
    failure = unknown("deferred annotations require an executable callback")
    if type(callback) is not types.FunctionType:
        return failure
    code = object.__getattribute__(callback, "__code__")
    if (code.co_names or code.co_freevars or code.co_cellvars
            or object.__getattribute__(callback, "__defaults__") is not None
            or object.__getattribute__(callback, "__kwdefaults__") is not None
            or object.__getattribute__(callback, "__closure__") is not None):
        return failure
    if any(type(item) is not str and type(item) is not int and item is not None for item in code.co_consts):
        return failure
    if any(type(item) is not str for item in (*code.co_names, *code.co_varnames)):
        return failure
    try:
        instructions = list(dis.get_instructions(code))
    except (IndexError, ValueError, TypeError, RecursionError):
        return failure
    if len(instructions) < 2 or instructions[-1].opname != "RETURN_VALUE":
        return failure
    build = instructions[-2]
    if build.opname != "BUILD_MAP" or type(build.arg) is not int:
        return failure
    cells = instructions[-2-2*build.arg:-2]
    if len(cells) != 2*build.arg or any(cell.opname != "LOAD_CONST" or type(cell.argval) is not str for cell in cells):
        return failure
    items = [(cells[index].argval, cells[index + 1].argval) for index in range(0, len(cells), 2)]
    if len({key for key, _ in items}) != len(items):
        return failure
    try:
        expressions = [(key, ast.parse(annotation, mode="eval").body) for key, annotation in items]
    except (SyntaxError, ValueError, TypeError, RecursionError):
        return failure
    expected = annotation_declaration(expressions, future=True)
    if expected is None or any(getattr(code, key) != getattr(expected, key) for key in _ANNOTATION_CODE_FIELDS):
        return failure
    return literal(dict(items))


_ANNOTATION_CODE_FIELDS = (
    "co_code", "co_consts", "co_names", "co_varnames", "co_argcount", "co_posonlyargcount",
    "co_kwonlyargcount", "co_flags", "co_freevars", "co_cellvars", "co_stacksize",
    "co_exceptiontable", "co_nlocals", "co_name",
)


def annotation_declaration(items, *, future=False, class_scope=False):
    """Compile an independently reconstructed signature; never execute its code.

    Executable code fields, including stack/exception/closure metadata, are
    compared separately. Source locations and enclosing qualified names vary
    with the original declaration and do not authorize any executable shape.
    """
    arguments, returns = [], None
    for key, expression in items:
        if key == "return":
            returns = expression
        elif type(key) is str and key.isidentifier() and not keyword.iskeyword(key):
            arguments.append(ast.arg(arg=key, annotation=expression))
        else:
            return None
    function = ast.FunctionDef(name="declaration", args=ast.arguments(
        posonlyargs=[], args=arguments, kwonlyargs=[], kw_defaults=[], defaults=[]),
        body=[ast.Pass()], decorator_list=[], returns=returns)
    body = [ast.ClassDef(name="Owner", bases=[], keywords=[], body=[function], decorator_list=[])] if class_scope else [function]
    if future:
        body.insert(0, ast.ImportFrom(module="__future__", names=[ast.alias(name="annotations")], level=0))
    try:
        module = compile(ast.fix_missing_locations(ast.Module(body=body, type_ignores=[])),
                         "<annotation-declaration>", "exec", dont_inherit=True)
    except (SyntaxError, ValueError, TypeError, RecursionError):
        return None
    pending, thunks = [module], []
    while pending:
        for value in pending.pop().co_consts:
            if type(value) is types.CodeType:
                pending.append(value)
                if value.co_name == "__annotate__":
                    thunks.append(value)
    return thunks[0] if len(thunks) == 1 else None


def _literal_string_tuple(value):
    """Admit the folded three-string Literal or two nominal Union operands."""
    if type(value) is not tuple or not all(type(item) is str for item in value):
        return False
    return len(value) == 3 or (len(value) == 2 and all(
        item.isidentifier() and not keyword.iskeyword(item) for item in value))


def annotation_expression(instructions, index):
    """Recognize only the postfix spelling of the finite annotation grammar.

    This reads a value expression, not a bytecode program: calls, attributes,
    branches and arbitrary instructions cannot be expressions. The complete
    thunk is separately compared with independently compiled declaration code.
    """
    if index < 0:
        raise ValueError("missing annotation expression")
    item = instructions[index]
    if item.opname == "LOAD_CONST" and _literal_string_tuple(item.argval):
        return ast.Tuple(elts=[ast.Constant(value) for value in item.argval], ctx=ast.Load()), index - 1
    if item.opname == "LOAD_CONST" and (item.argval is None or type(item.argval) is str):
        return ast.Constant(item.argval), index - 1
    if item.opname == "LOAD_GLOBAL" and type(item.argval) is str:
        return ast.Name(id=item.argval, ctx=ast.Load()), index - 1
    if (item.opname == "LOAD_FROM_DICT_OR_GLOBALS" and type(item.argval) is str
            and index > 0 and instructions[index - 1].opname == "LOAD_DEREF"
            and instructions[index - 1].argval == "__classdict__"):
        return ast.Name(id=item.argval, ctx=ast.Load()), index - 2
    if item.opname == "BUILD_TUPLE" and type(item.arg) is int:
        values, cursor = [], index - 1
        for _ in range(item.arg):
            value, cursor = annotation_expression(instructions, cursor)
            values.append(value)
        return ast.Tuple(elts=list(reversed(values)), ctx=ast.Load()), cursor
    subscript = item.opname == "BINARY_SUBSCR" or (item.opname == "BINARY_OP" and item.argrepr == "[]")
    union = item.opname == "BINARY_OP" and item.argrepr == "|"
    if subscript or union:
        right, index = annotation_expression(instructions, index - 1)
        left, index = annotation_expression(instructions, index)
        return (ast.Subscript(value=left, slice=right, ctx=ast.Load()) if subscript
                else ast.BinOp(left=left, op=ast.BitOr(), right=right)), index
    raise ValueError("unsupported annotation expression")


def ordinary_annotations(callback):
    """Project compiler-exact ordinary 3.14 annotations without evaluation.

    Only names, literal strings/None, canonical Optional/List/Dict/Mapping/
    Sequence/Union, three-string Literal declarations, one-argument builtin
    lists and builtin unions are supported. A canonical Union pair of quoted
    identifiers retains ForwardRef metadata without resolving either name.
    None becomes NoneType only inside
    canonical Union arguments. Exact dict namespaces and captured builtin/class-dict
    references are read directly; callback, descriptor, generic and operator
    protocols are never called. Unsupported inputs remain transitive unknown.
    """
    failure = unknown("deferred annotations require an executable callback")
    if type(callback) is not types.FunctionType:
        return failure
    code = object.__getattribute__(callback, "__code__")
    if (code.co_cellvars or object.__getattribute__(callback, "__defaults__") is not None
            or object.__getattribute__(callback, "__kwdefaults__") is not None
            or any(type(value) is not str and type(value) is not int and value is not None
                   and not _literal_string_tuple(value) for value in code.co_consts)
            or any(type(value) is not str for value in (*code.co_names, *code.co_varnames, *code.co_freevars))):
        return failure
    closure = object.__getattribute__(callback, "__closure__")
    local = {}
    if code.co_freevars:
        if (code.co_freevars != ("__classdict__",) or type(closure) is not tuple
                or len(closure) != 1 or type(closure[0]) is not types.CellType):
            return failure
        try:
            local = object.__getattribute__(closure[0], "cell_contents")
        except ValueError:
            return failure
    elif closure is not None:
        return failure
    globals_ = object.__getattribute__(callback, "__globals__")
    builtins_ = object.__getattribute__(callback, "__builtins__")
    for namespace_ in (local, globals_, builtins_):
        if type(namespace_) is not dict or any(type(key) is not str for key in namespace_):
            return failure
    try:
        instructions = list(dis.get_instructions(code))
    except (IndexError, ValueError, TypeError, RecursionError):
        return failure
    if len(instructions) < 2 or instructions[-1].opname != "RETURN_VALUE":
        return failure
    build = instructions[-2]
    if build.opname != "BUILD_MAP" or type(build.arg) is not int:
        return failure
    index, items = len(instructions) - 3, []
    try:
        for _ in range(build.arg):
            expression, index = annotation_expression(instructions, index)
            if index < 0 or instructions[index].opname != "LOAD_CONST" or type(instructions[index].argval) is not str:
                return failure
            items.append((instructions[index].argval, expression))
            index -= 1
    except (ValueError, RecursionError):
        return failure
    items.reverse()
    if len({key for key, _ in items}) != len(items):
        return failure
    expected = annotation_declaration(items, class_scope=bool(code.co_freevars))
    if expected is None or any(getattr(code, key) != getattr(expected, key) for key in _ANNOTATION_CODE_FIELDS):
        return failure
    missing = object()

    def lookup(key):
        for namespace_ in (local, globals_, builtins_):
            value = namespace_.get(key, missing)
            if value is not missing:
                return value
        return missing

    def union(values):
        """Flatten safe nodes and deduplicate intrinsic keys, never user objects."""
        members = []
        keys = set()
        for value in values:
            if value is None or value[1] is None:
                return None
            for member in value[2] if value[2] is not None else (value,):
                if member[1] not in keys:
                    keys.add(member[1])
                    members.append(member)
        if not members:
            return None
        if len(members) == 1:
            return members[0]
        return ({"kind": "annotation", "origin": "typing.Union",
                 "arguments": [member[0] for member in members]},
                ("union", frozenset(keys)), tuple(members))

    def stored(value, seen=()):
        """Keep safe raw alias identity graphs separate from encoded names.

        Keys contain only intrinsic ids, primitive literals and immutable tuples,
        so union equality cannot invoke a class/metaclass/alias hash or operator.
        Nominal TypedDict leaves use only the exact canonical metaclasses; their
        fields, annotation callbacks and structural instance protocols stay unread.
        """
        if id(value) in seen:
            return None
        seen = (*seen, id(value))
        if value is typing.Any:
            return literal(value), ("any",), None
        if type(value) is type or any(type(value) is meta for meta in
                                      (_LEGACY_METAS[0], *_LEGACY_METAS[2:]) if meta is not None):
            projected = literal(value)
            if projected.get("kind") == "type" and type(projected.get("name")) is str:
                return projected, ("type", id(value)), None
            return None
        if not any(type(value) is item for item in _ALIAS_TYPES):
            return None
        origin, args = typing.get_origin(value), typing.get_args(value)
        if type(args) is not tuple:
            return None
        if origin is typing.Literal:
            if not all(item is None or any(type(item) is known for known in (str, int, bool, bytes)) for item in args):
                return None
            key = ("literal", frozenset((id(type(item)), item) for item in args))
            return literal(value), key, None
        children = tuple(stored(item, seen) for item in args)
        if any(item is None for item in children):
            return None
        if origin is typing.Union or origin is types.UnionType:
            normalized = union(children)
            if normalized is None or normalized[0] != literal(value):
                return None
            return normalized
        if not any(origin is item for item in (list, dict, collections.abc.Mapping, collections.abc.Sequence)):
            return None
        arity = 2 if origin is dict or origin is collections.abc.Mapping else 1
        if len(children) != arity:
            return None
        return literal(value), ("generic", id(type(value)), id(origin),
                                tuple(item[1] for item in children)), None

    def project(expression):
        if type(expression) is ast.Constant:
            return literal(expression.value), None, None
        if type(expression) is ast.Name:
            value = lookup(expression.id)
            if value is missing:
                return failure, None, None
            return stored(value) or (literal(value), None, None)
        if type(expression) is ast.Subscript and type(expression.value) is ast.Name:
            constructor = lookup(expression.value.id)
            args = expression.slice.elts if type(expression.slice) is ast.Tuple else [expression.slice]
            if constructor is _LITERAL_CONSTRUCTOR:
                if (len(args) != 3 or any(type(item) is not ast.Constant
                        or type(item.value) is not str for item in args)):
                    return failure, None, None
                names = []
                for item in args:
                    if item.value not in names:
                        names.append(item.value)
                return ({"kind": "annotation", "origin": "typing.Literal",
                         "arguments": [literal(value) for value in names]},
                        ("literal", frozenset((id(str), value) for value in names)), None)
            if (constructor is _UNION_CONSTRUCTOR and len(args) == 2
                    and all(type(item) is ast.Constant and type(item.value) is str
                            and item.value.isidentifier() and not keyword.iskeyword(item.value)
                            for item in args)):
                # Canonical Union converts these exact strings to ForwardRef
                # arguments. Preserve only their spelling; no ForwardRef,
                # subscription, evaluation or live-name lookup is performed.
                return union([({"kind": "forward_reference", "value": item.value},
                               ("forward_reference", item.value), None)
                              for item in args]) or (failure, None, None)
            if constructor is typing.Union:
                if not args:
                    return failure, None, None
            elif (constructor is typing.Optional or constructor is typing.List
                    or constructor is typing.Sequence or constructor is _BUILTIN_LIST):
                if len(args) != 1:
                    return failure, None, None
            elif constructor is typing.Dict or constructor is typing.Mapping:
                if len(args) != 2:
                    return failure, None, None
            else:
                return failure, None, None
            values = [stored(type(None)) if constructor is typing.Union
                      and type(item) is ast.Constant and item.value is None
                      else project(item) for item in args]
            if not all(value[1] is not None for value in values):
                return failure, None, None
            if constructor is typing.Union:
                return union(values) or (failure, None, None)
            if constructor is typing.Optional:
                return union([*values, stored(type(None))]) or (failure, None, None)
            origin = (_BUILTIN_LIST if constructor is typing.List or constructor is _BUILTIN_LIST
                      else dict if constructor is typing.Dict
                      else collections.abc.Mapping if constructor is typing.Mapping else collections.abc.Sequence)
            return ({"kind": "annotation", "origin": name(origin),
                     "arguments": [value[0] for value in values]},
                    ("generic", id(types.GenericAlias if constructor is _BUILTIN_LIST else _ALIAS_TYPES[0]),
                     id(origin), tuple(value[1] for value in values)), None)
        if type(expression) is ast.BinOp and type(expression.op) is ast.BitOr:
            values = []
            for item in (expression.left, expression.right):
                if type(item) is ast.Constant and item.value is None:
                    values.append(None)
                elif type(item) is ast.Name and any(lookup(item.id) is known for known in (str, int, float, bool, bytes, type(None))):
                    values.append(lookup(item.id))
                else:
                    return failure, None, None
            if values[0] is None and values[1] is None:
                return failure, None, None
            return union([stored(type(None) if item is None else item) for item in values]) or (failure, None, None)
        return failure, None, None

    return {"kind": "dict", "items": [[literal(key), project(expression)[0]] for key, expression in items]}



def function(value):
    """Read exact Python argument/default metadata, without inspect callbacks.

    Reading __annotations__ can invoke arbitrary __annotate__ code on 3.14.
    Compiler-exact future strings and the finite ordinary declaration grammar
    are projected without execution; other deferred annotations remain unknown.
    Code objects supply parameter
    order/kinds, while defaults and already stored annotations remain raw values.
    Function bodies, wrapper targets and annotation factories are never called.
    """
    if type(value) is not types.FunctionType:
        return unknown("method is not an exact Python function")
    code = object.__getattribute__(value, "__code__")
    defaults = object.__getattribute__(value, "__defaults__")
    keyword_defaults = object.__getattribute__(value, "__kwdefaults__")
    defaults = () if defaults is None else defaults
    keyword_defaults = {} if keyword_defaults is None else keyword_defaults
    if (type(defaults) is not tuple or type(keyword_defaults) is not dict
            or any(type(key) is not str for key in keyword_defaults)):
        return unknown("custom function default storage")
    parameters = []
    first_default = code.co_argcount - len(defaults)
    for index in range(code.co_argcount):
        parameters.append({
            "name": code.co_varnames[index],
            "kind": "POSITIONAL_ONLY" if index < code.co_posonlyargcount else "POSITIONAL_OR_KEYWORD",
            "default": literal(defaults[index - first_default]) if index >= first_default else {"kind": "missing_default"},
        })
    offset = code.co_argcount + code.co_kwonlyargcount
    if code.co_flags & inspect.CO_VARARGS:
        parameters.append({"name": code.co_varnames[offset], "kind": "VAR_POSITIONAL"})
        offset += 1
    for index in range(code.co_argcount, code.co_argcount + code.co_kwonlyargcount):
        key = code.co_varnames[index]
        parameters.append({"name": key, "kind": "KEYWORD_ONLY",
            "default": literal(keyword_defaults[key]) if key in keyword_defaults else {"kind": "missing_default"}})
    if code.co_flags & inspect.CO_VARKEYWORDS:
        parameters.append({"name": code.co_varnames[offset], "kind": "VAR_KEYWORD"})
    try:
        annotate = object.__getattribute__(value, "__annotate__")
    except AttributeError:
        annotate = None
    if annotate is None:
        annotations = literal(object.__getattribute__(value, "__annotations__"))
    else:
        annotations = constant_annotations(annotate)
        if annotations.get("kind") == "unknown":
            annotations = ordinary_annotations(annotate)
    raw = object.__getattribute__(value, "__dict__")
    if type(raw) is not dict or any(type(key) is not str for key in raw):
        return unknown("custom function attribute storage")
    return {"kind": "python_function_declaration", "parameters": parameters,
            "generator": bool(code.co_flags & inspect.CO_GENERATOR),
            "coroutine": bool(code.co_flags & inspect.CO_COROUTINE),
            "async_generator": bool(code.co_flags & inspect.CO_ASYNC_GENERATOR),
            "name": literal(object.__getattribute__(value, "__name__")),
            "qualname": literal(object.__getattribute__(value, "__qualname__")),
            "module": literal(object.__getattribute__(value, "__module__")),
            "annotations": annotations, "doc": literal(object.__getattribute__(value, "__doc__")),
            "attributes": literal(raw)}


def declaration(value):
    """Project exact ordinary type and canonical Protocol declarations safely.

    Existing canonical model/dataclass/Enum/exception owners retain their output.
    Other metaclasses remain unknown. Standard dictionary/weakref descriptors
    and Protocol ABC caches are named runtime plumbing, not evaluated fields or
    a claim of runtime protocol/body parity. Every other member is retained.
    """
    meta = type(value)
    if any(meta is known for known in _LEGACY_METAS):
        return None
    if meta is not type and meta is not _PROTOCOL_META:
        return unknown("custom metaclass declaration")
    raw = namespace(value)
    if any(type(key) is not str for key in raw):
        return unknown("non-string class namespace key")
    mro = _TYPE_FIELDS["__mro__"].__get__(value, meta)
    if any(base is BaseException for base in mro):
        return None
    for base in mro:
        inherited = namespace(base)
        if any(type(key) is not str for key in inherited):
            return unknown("non-string inherited class namespace key")
        if "__dataclass_fields__" in inherited:
            if (type(inherited["__dataclass_fields__"]) is dict
                    and type(inherited.get("__dataclass_params__")) is dataclasses._DataclassParams):
                return None
            return unknown("custom dataclass metadata")
    protocol = meta is _PROTOCOL_META
    if protocol and raw.get("_is_protocol") is not True:
        return unknown("non-Protocol class using Protocol metaclass")
    result = {"kind": "protocol_declaration" if protocol else "ordinary_class_declaration",
              "name": name(value), "metaclass": name(meta),
              "bases": [name(base) for base in _TYPE_FIELDS["__bases__"].__get__(value, meta)],
              "doc": literal(raw.get("__doc__")), "fields": [], "members": []}
    annotations = raw.get("__annotations__", {})
    if type(annotations) is dict:
        result["fields"] = [{"name": key, "annotation": literal(annotation),
            "default": literal(raw[key]) if key in raw else {"kind": "missing_default"}}
            for key, annotation in annotations.items() if type(key) is str]
        if any(type(key) is not str for key in annotations):
            result["class_annotations"] = unknown("non-string annotation name")
    else:
        result["class_annotations"] = unknown("class annotations are not a stored dictionary")
    for key, item in raw.items():
        if key in {"__module__", "__qualname__", "__doc__", "__annotations__", "__firstlineno__"}:
            continue
        if key in {"__dict__", "__weakref__"} and type(item) is types.GetSetDescriptorType:
            entry = {"kind": "standard_instance_descriptor", "name": key,
                     "owner": name(object.__getattribute__(item, "__objclass__"))}
        elif protocol and key == "_abc_impl" and type(item) is _ABC_DATA_TYPE:
            entry = {"kind": "standard_abc_runtime_cache", "scope": "registry/cache membership is not declaration metadata"}
        elif type(item) is types.FunctionType:
            entry = {"kind": "method", "function": function(item)}
        elif type(item) is staticmethod or type(item) is classmethod:
            entry = {"kind": "staticmethod" if type(item) is staticmethod else "classmethod",
                     "function": function(object.__getattribute__(item, "__func__"))}
        elif type(item) is property:
            entry = {"kind": "property", "doc": literal(object.__getattribute__(item, "__doc__"))}
            for accessor in ("fget", "fset", "fdel"):
                callback = object.__getattribute__(item, accessor)
                entry[accessor] = function(callback) if callback is not None else {"kind": "none"}
        elif type(item) is types.MemberDescriptorType:
            entry = {"kind": "slot_descriptor", "name": key,
                     "owner": name(object.__getattribute__(item, "__objclass__"))}
        else:
            entry = literal(item)
        result["members"].append({"name": key, "value": entry})
    if protocol:
        result["runtime_checkable"] = raw.get("_is_runtime_protocol") is True
    return result
