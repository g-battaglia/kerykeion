"""Read the keyword contract of PyO3 module functions without importing them."""
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path
import re

@dataclass(frozen=True)
class NativeSignature:
    path: str
    line: int
    names: tuple[str, ...]
    required: frozenset[str]
    keyword_only: bool
    request: bool


_DELIMITERS = {"(": ")", "[": "]", "{": "}", "<": ">"}
_ITEM = re.compile(r"(?:pub(?:\([^)]*\))?\s+)?(?:unsafe\s+)?(fn|struct)\s+(\w+)")
_ATTRIBUTE = re.compile(r"#\[\s*(pyfunction|pyo3|derive)\b")


def balanced(code, start, *, angles=True):
    """Return the exclusive end of one lexical group in the masked source."""
    delimiters = _DELIMITERS if angles else {key: value for key, value in _DELIMITERS.items() if key != "<"}
    expected = [delimiters[code[start]]]
    for index in range(start + 1, len(code)):
        char = code[index]
        if char in delimiters:
            expected.append(delimiters[char])
        elif char == expected[-1] and not (char == ">" and code[index - 1] == "-"):
            expected.pop()
            if not expected:
                return index + 1
    raise ValueError(f"unterminated Rust group starting at byte {start}")


def arguments(code):
    """Split comma-separated arguments without splitting tuple/generic types."""
    start = index = 0
    while index < len(code):
        char = code[index]
        if char in _DELIMITERS:
            index = balanced(code, index)
            continue
        if char == ",":
            yield code[start:index].strip()
            start = index + 1
        index += 1
    if tail := code[start:].strip():
        yield tail


def attributes(code, start):
    """Read adjacent item attributes even if doc comments come between them."""
    index = start
    while code.startswith("#[", index):
        end = balanced(code, index + 1)
        yield index, end
        index = end
        while index < len(code) and code[index].isspace():
            index += 1


def arg_names(signature):
    items = tuple(arguments(signature))
    names = tuple(item.partition("=")[0].strip().removeprefix("r#") for item in items if item not in {"*", "/"})
    required = frozenset(name for name, item in zip(names, (item for item in items if item not in {"*", "/"})) if "=" not in item)
    return names, required, items[:1] == ("*",)


def fields(code):
    """Read public keyword fields of a request struct with the same Rust names."""
    names, required = [], []
    for field in arguments(code):
        attr = list(attributes(field, 0))
        bare = field[attr[-1][1]:].strip() if attr else field
        entry = re.fullmatch(r"(?:pub(?:\([^)]*\))?\s+)?((?:r#)?\w+)\s*:\s*(.*?)", bare, re.S)
        if not entry:
            raise ValueError(f"unsupported request field: {field!r}")
        name, _kind = entry.groups()
        name = name.removeprefix("r#")
        names.append(name)
        if not re.search(r"\bpyo3\s*\(\s*default\b", field):
            required.append(name)
    return tuple(names), frozenset(required)


def scan_native(root, rust_view):
    """Find each pyfunction's keyword-only names or named request fields."""
    result, unresolved, structs = {}, {}, {}
    definitions = defaultdict(list)
    registrations = defaultdict(list)
    for path in sorted((root / "crates/python/src").rglob("*.rs")):
        relative = path.relative_to(root).as_posix()
        text = path.read_text()
        code, _literals = rust_view(text)
        for registration in re.finditer(r"\bwrap_pyfunction!\(\s*([\w:]+)\s*,\s*(?:module|py)\b", code):
            operation = registration[1].split("::")
            registrations[operation[-1]].append((relative, operation[:-1]))
        for attribute in _ATTRIBUTE.finditer(code):
            start = attribute.start()
            adjacent = list(attributes(code, start))
            last_end = adjacent[-1][1]
            index = last_end
            while index < len(code) and code[index].isspace():
                index += 1
            item = _ITEM.match(code, index)
            if not item:
                continue
            item_kind, rust_name = item.groups()
            ann = code[start:last_end]
            if attribute[1] == "derive" and item_kind == "struct" and re.search(r"\bfrom_item_all\b", ann):
                opener = code.index("{", item.end())
                try:
                    structs[rust_name] = fields(code[opener + 1:balanced(code, opener) - 1])
                except ValueError as error:
                    unresolved[rust_name] = str(error)
                continue
            if attribute[1] != "pyfunction" or item_kind != "fn":
                continue
            name_match = re.search(r'\bname\s*=\s*"(\w+)"', text[start:last_end])
            name = name_match[1] if name_match else rust_name
            position = (relative, text.count("\n", 0, index) + 1)
            sig = re.search(r"\bsignature\s*=\s*\(", ann)
            inner = ann[sig.end():balanced(ann, sig.end()-1)-1] if sig else None
            if inner and inner.strip().startswith("**"):
                # During the conversion every dictionary extracts a single declared
                # request. Reject silent acceptance if the source cannot prove it.
                first_brace = code.index("{", item.end())
                body = code[first_brace:balanced(code, first_brace, angles=False)]
                types = set(re.findall(r"\b(?:extract|extract_complete|extract_request)\s*::\s*<\s*(\w+)", body))
                types.update(re.findall(r"\blet\s+(\w+Request)\s*\{", body))
                types.update(re.findall(r"\b(\w+Request)\s*::\s*extract\b", body))
                definitions[rust_name].append((name, (position, types)))
                continue
            if inner is None:
                opener = code.index("(", item.end())
                values = []
                for argument in arguments(code[opener + 1:balanced(code, opener) - 1]):
                    attrs = list(attributes(argument, 0))
                    bare = argument[attrs[-1][1]:].strip() if attrs else argument
                    label, _, kind = bare.partition(":")
                    if not kind.strip().removeprefix("pyo3::").startswith("Python"):
                        values.append(label.strip())
                inner = ",".join(values)
            try:
                names, required, keyword_only = arg_names(inner)
            except ValueError as error:
                unresolved[name] = str(error)
                continue
            definitions[rust_name].append((name, NativeSignature(*position, names, required, keyword_only or not names, False)))
    for rust_name, candidates in definitions.items():
        matches = registrations.get(rust_name, ())
        if not matches:
            continue
        if len(candidates) > 1:
            authorized = []
            for name, signature in candidates:
                path = signature.path if isinstance(signature, NativeSignature) else signature[0][0]
                parts = Path(path).with_suffix("").parts
                if any(path == caller if not prefix else prefix[-1] in parts for caller, prefix in matches):
                    authorized.append((name, signature))
            candidates = authorized
        if len(candidates) != 1:
            unresolved[rust_name] = "unknown or ambiguous exported implementation"
            continue
        [(name, signature)] = candidates
        if isinstance(signature, NativeSignature):
            result[name] = signature
        else:
            unresolved[name] = signature
    for name, missing in tuple(unresolved.items()):
        if not isinstance(missing, tuple):
            continue
        position, candidates = missing
        requests = candidates & structs.keys()
        if len(requests) == 1:
            names, required = structs[requests.pop()]
            result[name] = NativeSignature(*position, names, required, True, True)
            del unresolved[name]
    return result, unresolved
