"""Check native ownership of application logic and infrastructure.

Check retired implementation locations, direct dependencies, interpreter
environment reads and imports of the replaced HTTP stack. The platform
timezone override remains supported.
"""

from __future__ import annotations

import argparse
import ast
from pathlib import Path
import re
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from tools.rust_core.architecture import rust_production_text

RETIRED_PATHS = (
    "crates/geonames-http", "vendor/ureq-2.12.1",
    "src/subjects/location/source_cache_policy",
    "src/subjects/location/source_cache_policy.rs",
    "crates/python/src/geonames_policy", "crates/python/src/geonames_policy.rs",
    "crates/python/src/cli_service", "crates/python/src/cli_service.rs",
    "cli/kerykeion_cli", "python/kerykeion_cli",
    "crates/cli/src/backend_startup.rs", "crates/cli/src/cold_path_configuration.rs",
    "src/foundation/single_byte_codec.rs", "src/foundation/unicode_escape.rs",
    "src/foundation/unicode_escape", "src/foundation/utf7.rs",
    "src/foundation/cjk_decoder*.rs", "src/foundation/cjk_decoder",
    "src/foundation/codec_registry*.rs", "src/foundation/codepage*.rs",
    "src/foundation/idna.rs", "src/foundation/idna", "src/foundation/punycode.rs",
    "src/foundation/string_hash.rs", "crates/cli/src/terminal_*.rs",
    "src/platform/codepage.rs", "src/platform/locale.rs",
)
RETIRED_DEPENDENCIES = frozenset({
    "unicode_names2", "siphasher", "kerykeion-geonames-http",
    "requests", "requests-cache", "urllib3", "charset-normalizer", "idna",
    "svg-polish", "pyerfa",
})
RETIRED_IMPORTS = frozenset({
    "requests", "requests_cache", "urllib3", "charset_normalizer", "idna", "netrc",
    "svg_polish", "erfa",
})
INTERPRETER_ENV = frozenset({
    "PYTHONHASHSEED", "PYTHONIOENCODING", "PYTHONUTF8", "PYTHONCOERCECLOCALE",
    "PYTHONWARNINGS", "PYTHONUNBUFFERED", "PYTHONINTMAXSTRDIGITS",
    "PYTHONLEGACYWINDOWSSTDIO", "PYTHONLEGACYWINDOWSFSENCODING",
    "PYTHONPYCACHEPREFIX", "PYTHONDONTWRITEBYTECODE", "PYTHONDEVMODE",
})
BANNER = "kerykeion ephemeris: pyswisseph"
# Exclusive remnants of retired private observer/SVG/XML compatibility dispatch.
# General code-object access, PyO3 protocols and canonical declarations are not
# forbidden: only the concrete emulation removed from these families is gated.
RETIRED_BINDINGS = frozenset({
    "_observer_height_cast_error", "_observer_height_scalar",
    "drawer_bindings", "drawer_xml_declarations", "drawer_render_declarations",
    "drawer_checked_substitute", "_NATIVE_DRAWER_GRID_DEFAULTS",
    "_NATIVE_DRAWER_XML_DECLARATIONS", "_NATIVE_DRAWER_RENDER_DECLARATIONS",
    "_drawer_optimizer_args_code", "_svg_polish_optimize",
    "_UFuncInputCastingError",
    "context_stdlib_declarations", "_NATIVE_STDLIB_DECLARATIONS",
    "_NATIVE_CONTEXT_DEFAULTS", "_NATIVE_XML_SAX_NAMESPACE",
})
RETIRED_BINDING_PATTERN = re.compile(
    r"\b(?:" + "|".join(map(re.escape, sorted(RETIRED_BINDINGS))) + r")\b"
)
EMBEDDED_RETIRED_IMPORT = re.compile(
    r"(?:^|\n|\\n)\s*(?:from|import)\s+("
    + "|".join(map(re.escape, sorted(RETIRED_IMPORTS))) + r")(?:\b|\.)"
)
RUST_RAW = re.compile(r'(?:br|cr|r)(#{0,255})"')
RUST_QUOTED = re.compile(r'(?:b|c)?"')


def rust_code(text: str) -> tuple[str, list[tuple[int, int, str]]]:
    """Mask comments while retaining literal spans after the existing test filter.

    Nested comments and raw/escaped strings are recognized before comment
    delimiters, so a URL or comment-looking string cannot hide subsequent code.
    Literal contents are inspected without interpreting numeric/string policy.
    """
    text = rust_production_text(text)
    output = list(text)
    literals = []
    index = 0
    while index < len(text):
        start = index
        if text.startswith("//", index):
            end = text.find("\n", index)
            index = len(text) if end < 0 else end
        elif text.startswith("/*", index):
            depth = 1
            index += 2
            while index < len(text) and depth:
                if text.startswith("/*", index):
                    depth += 1
                    index += 2
                elif text.startswith("*/", index):
                    depth -= 1
                    index += 2
                else:
                    index += 1
        else:
            raw = RUST_RAW.match(text, index)
            quoted = RUST_QUOTED.match(text, index)
            if raw:
                content = raw.end()
                end = text.find('"' + raw[1], content)
                index = len(text) if end < 0 else end + 1 + len(raw[1])
                literals.append((start, index, text[content:end if end >= 0 else len(text)]))
            elif quoted:
                content = quoted.end()
                index = content
                while index < len(text):
                    if text[index] == "\\":
                        index += 2
                    elif text[index] == '"':
                        index += 1
                        break
                    else:
                        index += 1
                literals.append((start, index, text[content:index - 1]))
            else:
                index += 1
            continue
        output[start:index] = ["\n" if value == "\n" else " " for value in text[start:index]]
    return "".join(output), literals


def inspect_rust(text: str) -> list[str]:
    """Find concrete retired dispatch/imports and interpreter environment reads."""
    code, literals = rust_code(text)
    findings = ["retired private compatibility binding: " + name
                for name in sorted(set(RETIRED_BINDING_PATTERN.findall(code)))]
    for start, end, value in literals:
        findings.extend("retired HTTP/runtime import: " + name
                        for name in sorted(set(EMBEDDED_RETIRED_IMPORT.findall(value))))
        if BANNER in value:
            findings.append("retired cold-import banner")
        before = code[max(0, start - 100):start]
        if (value.split(".")[0] in RETIRED_IMPORTS
                and re.search(r'\b(?:import|import_module)\s*\(\s*$', before)):
            findings.append("retired HTTP/runtime import: " + value)
        if value not in INTERPRETER_ENV:
            continue
        after = code[end:end + 20]
        reader = re.search(
            r'(?:\b(?:var|var_os|getenv|env_os|environment|env|set_var|remove_var)\s*\(|'
            r'\b(?:environ|environment|env)\s*\.\s*(?:get|get_item)\s*\()\s*$',
            before,
        )
        if reader or re.match(r'\s*=>', after):
            findings.append("interpreter environment handling: " + value)
    return findings


def dotted(node: ast.AST) -> str:
    """Read an attribute chain without executing a module or supplied code."""
    if isinstance(node, ast.Name):
        return node.id
    if isinstance(node, ast.Attribute):
        return dotted(node.value) + "." + node.attr
    return ""


def inspect_python(text: str) -> list[str]:
    """Check imports and direct os environment APIs, ignoring prose literals."""
    tree = ast.parse(text)
    findings = []
    os_names, environ_names, getenv_names = {"os"}, set(), set()
    docstrings = {id(node.body[0].value) for node in ast.walk(tree)
                  if isinstance(node, (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef))
                  and node.body and isinstance(node.body[0], ast.Expr)
                  and isinstance(node.body[0].value, ast.Constant)
                  and isinstance(node.body[0].value.value, str)}
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for item in node.names:
                if item.name == "os":
                    os_names.add(item.asname or "os")
                if item.name.split(".")[0] in RETIRED_IMPORTS:
                    findings.append("retired HTTP/runtime import: " + item.name)
        elif isinstance(node, ast.ImportFrom):
            if node.module == "os":
                environ_names.update(item.asname or item.name for item in node.names if item.name == "environ")
                getenv_names.update(item.asname or item.name for item in node.names if item.name == "getenv")
            if (node.module or "").split(".")[0] in RETIRED_IMPORTS:
                findings.append("retired HTTP/runtime import: " + str(node.module))
    environments = environ_names | {name + ".environ" for name in os_names}
    readers = getenv_names | {name + "." + method for name in os_names
                              for method in ("getenv", "putenv", "unsetenv")}
    readers |= {name + ".get" for name in environments}
    for node in ast.walk(tree):
        value = None
        name = None
        if isinstance(node, ast.Name):
            name = node.id
        elif isinstance(node, ast.Attribute):
            name = node.attr
        elif isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            name = node.name
        elif isinstance(node, ast.alias):
            name = node.name.rsplit(".", 1)[-1]
        if name in RETIRED_BINDINGS:
            findings.append("retired private compatibility binding: " + name)
        if (isinstance(node, ast.Constant) and isinstance(node.value, str)
                and id(node) not in docstrings):
            findings.extend("retired private compatibility binding: " + name
                            for name in sorted(set(RETIRED_BINDING_PATTERN.findall(node.value))))
        if isinstance(node, ast.Call) and dotted(node.func) in readers:
            value = node.args[0] if node.args else next(
                (item.value for item in node.keywords if item.arg == "key"), None
            )
        elif isinstance(node, ast.Subscript) and dotted(node.value) in environments:
            value = node.slice
        if (isinstance(node, ast.Call) and dotted(node.func) in {"importlib.import_module", "__import__"}
                and node.args and isinstance(node.args[0], ast.Constant)
                and isinstance(node.args[0].value, str)
                and node.args[0].value.split(".")[0] in RETIRED_IMPORTS):
            findings.append("retired HTTP/runtime import: " + node.args[0].value)
        if isinstance(value, ast.Constant) and value.value in INTERPRETER_ENV:
            findings.append("interpreter environment handling: " + value.value)
        if (isinstance(node, ast.Constant) and isinstance(node.value, str)
                and id(node) not in docstrings and BANNER in node.value):
            findings.append("retired cold-import banner")
    return findings


def inspect_dependencies(path: Path) -> list[str]:
    """Check direct manifest dependencies; transitive lock entries are history."""
    document = tomllib.loads(path.read_text(encoding="utf-8"))
    findings = []
    if path.name == "Cargo.toml":
        def dependencies(table):
            for key, value in table.items():
                if key in {"dependencies", "build-dependencies"} and isinstance(value, dict):
                    yield from value.items()
                elif isinstance(value, dict):
                    yield from dependencies(value)
        for name, value in dependencies(document):
            package = value.get("package", name) if isinstance(value, dict) else name
            if package in RETIRED_DEPENDENCIES:
                findings.append("retired direct dependency: " + package)
            if isinstance(value, dict) and "vendor/ureq" in value.get("path", ""):
                findings.append("retired local HTTP fork dependency")
    else:
        project = document.get("project", {})
        values = list(project.get("dependencies", []))
        for optional in project.get("optional-dependencies", {}).values():
            values.extend(optional)
        for value in values:
            name = re.split(r'[\s<>=!~;\[]', value, maxsplit=1)[0].lower().replace("_", "-")
            if name in RETIRED_DEPENDENCIES:
                findings.append("retired direct dependency: " + name)
    return findings


def check(root: Path) -> list[str]:
    """Inspect only production source/manifests and the finite retired locations."""
    findings = []
    for pattern in RETIRED_PATHS:
        for path in sorted(root.glob(pattern)):
            if path.is_dir() and not any(
                item.is_file() and (item.suffix in {".rs", ".py"} or item.name == "Cargo.toml")
                for item in path.rglob("*")
            ):
                continue  # Retained notices/assets alone are not executable emulation.
            findings.append(f"{path.relative_to(root)}: retired emulation path")
    bases = [root / "src", root / "python"]
    bases.extend(sorted(root.glob("crates/*/src")))
    for base in bases:
        if not base.is_dir():
            continue
        for path in sorted(base.rglob("*")):
            relative = path.relative_to(root)
            if (not path.is_file() or path.suffix not in {".rs", ".py"}
                    or "tests" in relative.parts or "__pycache__" in relative.parts
                    or path.stem == "tests" or path.stem.endswith("_tests")):
                continue
            inspect = inspect_rust if path.suffix == ".rs" else inspect_python
            try:
                findings.extend(f"{relative}: {value}" for value in inspect(path.read_text(encoding="utf-8")))
            except (SyntaxError, UnicodeError) as error:
                findings.append(f"{relative}: cannot inspect source ({type(error).__name__})")
    manifests = [root / "Cargo.toml", root / "pyproject.toml", root / "cli/pyproject.toml"]
    manifests.extend(sorted(root.glob("crates/*/Cargo.toml")))
    for path in manifests:
        if path.is_file():
            try:
                findings.extend(f"{path.relative_to(root)}: {value}" for value in inspect_dependencies(path))
            except tomllib.TOMLDecodeError:
                findings.append(f"{path.relative_to(root)}: invalid manifest")
    return sorted(set(findings))


def main(argv=None) -> int:
    """Print exact offending locations and return nonzero without running code."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT)
    args = parser.parse_args(argv)
    findings = check(args.root.resolve())
    for finding in findings:
        print(finding)
    print(f"S1 emulation gate: {len(findings)} finding(s)")
    return int(bool(findings))


if __name__ == "__main__":
    raise SystemExit(main())
