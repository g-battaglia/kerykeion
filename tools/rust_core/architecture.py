"""Report production Python implementation and enforce reviewed family closure.

AST findings are conservative evidence requiring semantic review. Exceptions
are exact symbols with a category, purpose and tests; module wildcards are
forbidden. Runtime native-route proof separately catches false/canned delegates.
"""

import argparse
import ast
import copy
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
if not __package__:
    # The isolated installed interpreter does not add the staged tools to sys.path.
    sys.path.insert(0, str(ROOT))

# Older host interpreters can still inspect Python files that do not contain
# newer syntax; presence of these AST classes is not required for that use.
TRY_NODES = (ast.Try,) + ((ast.TryStar,) if hasattr(ast, "TryStar") else ())
MATCH_NODES = (ast.Match,) if hasattr(ast, "Match") else ()


def callable_shape(node):
    """Compare executable AST and signatures without pinning prose/layout bytes.

    Strip only leading literal docstrings from copied callable/class bodies;
    decorators, defaults, nested executors and every actual statement remain.
    The parsed production tree is never changed during inspection.
    """
    class WithoutDocstrings(ast.NodeTransformer):
        def visit_FunctionDef(self, node):
            self.generic_visit(node)
            if node.body and isinstance(node.body[0], ast.Expr) and isinstance(
                node.body[0].value, ast.Constant
            ) and isinstance(node.body[0].value.value, str):
                node.body = node.body[1:]
            return node

        visit_AsyncFunctionDef = visit_FunctionDef
        visit_ClassDef = visit_FunctionDef

    return ast.dump(WithoutDocstrings().visit(copy.deepcopy(node)))


def native_call(node):
    """Recognize only an explicit _native attribute call, not its runtime owner.

    This is a structural primitive; actual delegation still needs runtime
    evidence and imported-alias/extension review.
    """
    return (isinstance(node, ast.Call) and isinstance(node.func, ast.Attribute)
            and isinstance(node.func.value, ast.Name) and node.func.value.id == "_native")


def direct_native_expression(node):
    """Admit a native call with raw transport values and namespace primitives.

    Anonymous delegates/module launchers cannot hide Python arithmetic,
    selection, comprehension or a separate executor inside native arguments.
    Named functions and exceptional protocols retain their own shape checks.
    """
    if not native_call(node):
        return False
    for part in ast.walk(node):
        if isinstance(part, (ast.BinOp, ast.BoolOp, ast.Compare, ast.IfExp,
                             ast.ListComp, ast.SetComp, ast.DictComp,
                             ast.GeneratorExp, ast.Lambda)):
            return False
        if isinstance(part, ast.Call) and not native_call(part):
            if not (isinstance(part.func, ast.Name) and part.func.id in {"globals", "locals"}
                    and not part.args and not part.keywords):
                return False
    return True


def reviewed_module_entry(node, record):
    """Match one exact compiler declaration between two native script stages.

    The registry identifies a reviewed symbol, not a module exemption. Compare
    the original complete guard and statements; still reject application calls
    inside annotations or native arguments even if a template is changed too.
    Missing/malformed records fail closed without a generic-launcher fallback.
    """
    if record.get("category") != "native_module_entry" or record.get("exact_template") is not True:
        return False
    template = record.get("template")
    if not isinstance(template, str):
        return False
    try:
        expected = ast.parse(template).body
    except SyntaxError:
        return False
    if len(expected) != 1 or ast.dump(node) != ast.dump(expected[0]):
        return False
    ordinary_guard = ast.parse('__name__ == "__main__"', mode="eval").body
    if node.orelse or ast.dump(node.test) != ast.dump(ordinary_guard) or len(node.body) != 3:
        return False
    imported, declared, continued = node.body
    if not (
        isinstance(imported, ast.ImportFrom) and imported.level == 0
        and all(alias.name != "*" and alias.asname is None for alias in imported.names)
        and isinstance(declared, ast.AnnAssign) and declared.simple == 1
        and isinstance(declared.target, ast.Name)
        and all(isinstance(part, (ast.Name, ast.Subscript, ast.Load))
                for part in ast.walk(declared.annotation))
        and isinstance(continued, ast.Expr)
    ):
        return False
    for call in (declared.value, continued.value):
        if not direct_native_expression(call):
            return False
        # Unlike ordinary namespace delegates, these frame-based entries must
        # not introduce globals()/locals() or any nested native application call.
        if any(isinstance(part, ast.Call) for argument in
               [*call.args, *(keyword.value for keyword in call.keywords)]
               for part in ast.walk(argument)):
            return False
    return True


def cold_native_import_prefix(body):
    """Recognize only the reviewed canonical CLI extension import primitive.

    Two exact statements bind the same private module variable as the old
    parent import. No argument, alternate provider, application call or extra
    statement is admitted; callers still inspect the complete remaining body.
    Native export collection independently keeps every literal reference.
    """
    expected = ast.parse(
        "from kerykeion_cli._native_import import native_module as _native_module\n"
        "_native = _native_module()\n"
    ).body
    return len(body) >= 2 and all(ast.dump(actual) == ast.dump(template)
                                  for actual, template in zip(body[:2], expected))


# Only these public bindings share templates with the keyword/delegate guard.
# A new budget exception, even in the same class, cannot extend this list.
SHARED_BRIDGES = {
    "astrological_subject/factory.py": (
        "LocationData.fetch_from_geonames", "LocationData.prepare_for_calculation",
        "ChartConfiguration.__post_init__", "ChartConfiguration.validate",
    ),
    "charts/drawer.py": (
        "InfoSectionBuilder.__init__", "BaseChartRenderer.__init__",
        "BaseChartRenderer.setup_wheel", "BaseChartRenderer.render",
        "BaseChartRenderer.is_dual_wheel", "BaseChartRenderer.get_width_without_comparison",
        "BaseChartRenderer.get_comparison_point_label", "BaseChartRenderer.get_comparison_cusp_label",
        "TransitChartRenderer.is_dual_wheel", "ProgressionChartRenderer.__init__",
        "SynastryChartRenderer.is_dual_wheel", "SynastryChartRenderer.get_comparison_point_label",
        "DualReturnChartRenderer.is_dual_wheel", "DualReturnChartRenderer.get_comparison_point_label",
        "ChartDrawer.set_up_theme",
        "ChartDrawer.save_svg", "ChartDrawer.save_wheel_only_svg_file",
        "ChartDrawer.save_aspect_grid_only_svg_file",
    ),
    "composite_subject/factory.py": (
        "CompositeSubjectFactory.__init__", "CompositeSubjectFactory._composite_inputs",
        "CompositeSubjectFactory.__str__", "CompositeSubjectFactory.__repr__",
        "CompositeSubjectFactory.__eq__", "CompositeSubjectFactory.__hash__",
        "CompositeSubjectFactory.__copy__", "CompositeSubjectFactory.__setitem__",
        "CompositeSubjectFactory.__getitem__", "CompositeSubjectFactory.get_midpoint_composite_subject_model",
    ),
    "ephemeris_backend/backend.py": (
        "ConfigurationError.__init__", "ConfigurationError.__str__", "ConfigurationError.__repr__",
        "CoordinateError.__init__", "CoordinateError.__str__", "CoordinateError.__repr__",
        "StarNotFoundError.__init__", "StarNotFoundError.__str__", "StarNotFoundError.__repr__",
        "UnknownBodyError.__init__", "UnknownBodyError.__str__", "UnknownBodyError.__repr__",
        "SPKRequiredError.__init__", "_initialize_ephemeris",
        "_initialize_ephemeris.publish_optional", "_initialize_ephemeris.finish_logging",
    ),
    "ephemeris_backend/coverage.py": ("clear_coverage_cache", "get_body_coverage"),
    "geonames/fetcher.py": (
        "FetchGeonames.__init__", "FetchGeonames.__enter__", "FetchGeonames.set_default_cache_name",
    ),
    "heliacal/factory.py": ("HeliacalFactory.__init__",),
    "planetary_returns/factory.py": ("PlanetaryReturnFactory._return_inputs",),
    "relationship_score/factory.py": (
        "RelationshipScoreFactoryV1._SubjectField.__init__", "RelationshipScoreFactoryV1._SubjectField.__get__",
        "RelationshipScoreFactoryV1._SubjectField.__set__",
    ),
    "schemas/models.py": (
        "VoidOfCourseAspectModel._validate_voc_aspect_degrees", "AstrologicalBaseModel._validate_user_ayanamsa",
        "CompositeSubjectModel._davison_charts_carry_no_house_frame",
        "SolarPhaseThresholdsModel._thresholds_must_widen_outwards",
    ),
}


def shared_bridge_records():
    """Reuse exact signature and body templates, not the budget guard's verdict."""
    from tools.checks.facade_budget import ALLOWLIST

    records = {}
    for module, symbols in SHARED_BRIDGES.items():
        path = f"python/kerykeion/{module}"
        for symbol in symbols:
            rule = "nested_executor" if symbol.startswith("_initialize_ephemeris.") else "not_native_delegate"
            entry = ALLOWLIST[path, symbol, rule]
            records[f"{path}:{symbol}"] = {
                "category": "object_protocol", "exact_template": True,
                "purpose": entry["reason"], "template": entry["template"],
                "tests": ["tools/rust_core/test_tools.py::ArchitectureTests.test_shared_bridges_reject_mutations"],
            }
    return records


def inspect_python(text, path, allowlist=None):
    """Find domain execution, hidden fallbacks and unreviewed callable shapes.

    Direct delegates may construct canonical models but may not make domain
    decisions. Signature binders can iterate arguments, never convert units or
    select a backend. Nested callables are visited independently.
    """
    allowed = allowlist or {}
    for key, record in allowed.items():
        if "*" in key or not record.get("purpose") or not record.get("tests"):
            return [{"path": path, "symbol": key, "kind": "invalid_allowlist"}]
    tree = ast.parse(text)
    findings = []
    reviewed_callbacks = set()

    def finding(symbol, kind):
        findings.append({"path": path, "symbol": symbol, "kind": kind})

    def visit(body, parents=(), protocol_class=False):
        for node in body:
            if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
                symbol = ".".join((*parents, node.name))
                key = path + ":" + symbol
                record = allowed.get(key, {})
                # Exclude nested function/class bodies from their parent's classification.
                nodes = []

                def walk(n, nodes=nodes):
                    nodes.append(n)
                    for child in ast.iter_child_nodes(n):
                        if not isinstance(
                            child, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)
                        ):
                            walk(child)

                for statement in node.body:
                    if not isinstance(statement, (ast.FunctionDef, ast.ClassDef)):
                        walk(statement)
                loops = any(
                    isinstance(
                        n,
                        (
                            ast.For,
                            ast.While,
                            ast.ListComp,
                            ast.SetComp,
                            ast.DictComp,
                            ast.GeneratorExp,
                        ),
                    )
                    for n in nodes
                )
                domain = any(
                    isinstance(n, (ast.BinOp, ast.BoolOp, ast.Compare, ast.If,
                                   ast.IfExp, ast.Raise, ast.Assert, ast.AugAssign)
                               + TRY_NODES + MATCH_NODES)
                    for n in nodes
                )
                calls = [n for n in nodes if isinstance(n, ast.Call)]
                overload_declaration = (
                    len(node.decorator_list) == 1
                    and isinstance(node.decorator_list[0], ast.Name)
                    and node.decorator_list[0].id == "overload"
                    and len(node.body) == 1
                    and isinstance(node.body[0], ast.Expr)
                    and isinstance(node.body[0].value, ast.Constant)
                    and node.body[0].value.value is Ellipsis
                )
                native = any(
                    isinstance(n.func, ast.Attribute)
                    and isinstance(n.func.value, ast.Name)
                    and n.func.value.id == "_native"
                    for n in calls
                )
                category = record.get("category")
                if record.get("exact_template") or (
                    category == "object_protocol" and record.get("template")
                ):
                    expected = next(
                        (
                            item
                            for item in ast.walk(ast.parse(record["template"]))
                            if isinstance(item, ast.FunctionDef)
                            and item.name == node.name
                        ),
                        None,
                    )
                    if expected is None or callable_shape(node) != callable_shape(expected):
                        finding(symbol, "binder_shape_mismatch" if category == "signature_binder"
                                else "protocol_shape_mismatch")
                    elif key == "python/kerykeion/geonames/fetcher.py:FetchGeonames.__init__":
                        # The complete constructor above pins the call, keyword and receiver.
                        # Only the lazy cache-path read is allowed, not other lambdas in the file.
                        getter = ast.parse("lambda: self.default_cache_name", mode="eval").body
                        reviewed_callbacks.update(part for part in nodes if isinstance(part, ast.Lambda)
                                                  and ast.dump(part) == ast.dump(getter))
                if category == "signature_binder":
                    # Binding loops and exact TypeError branches are allowed; domain numeric
                    # conversions/ranges/selection are not admitted by that allowance.
                    if any(isinstance(n, (ast.BinOp, ast.IfExp)) for n in nodes) or any(
                        isinstance(n.func, ast.Name)
                        and n.func.id in {"float", "int", "round", "min", "max"}
                        for n in calls
                    ):
                        finding(symbol, "binder_domain_logic")
                elif category == "object_protocol":
                    pass  # Exact, reviewed bridge with its dedicated tests.
                elif category == "protocol_declaration":
                    body = node.body
                    if body and isinstance(body[0], ast.Expr) and isinstance(
                        body[0].value, ast.Constant
                    ) and isinstance(body[0].value.value, str):
                        body = body[1:]
                    if not (protocol_class and record.get("exact_template")
                            and len(body) == 1 and isinstance(body[0], ast.Expr)
                            and isinstance(body[0].value, ast.Constant)
                            and body[0].value.value is Ellipsis):
                        finding(symbol, "protocol_declaration_mismatch")
                elif overload_declaration:
                    pass  # Exact typing declaration; no executable application body.
                elif loops or domain:
                    finding(symbol, "python_algorithm")
                elif not native:
                    finding(symbol, "unconnected_callable")
                else:
                    # A disconnected native side-effect must not bless a
                    # different return value or a surrounding Python executor.
                    body = node.body
                    if body and isinstance(body[0], ast.Expr) and isinstance(
                        body[0].value, ast.Constant
                    ) and isinstance(body[0].value.value, str):
                        body = body[1:]
                    if body and isinstance(body[0], ast.ImportFrom) and (
                        body[0].level == 0 and body[0].module == "kerykeion"
                        and len(body[0].names) == 1
                        and body[0].names[0].name == "_native"
                        and body[0].names[0].asname is None
                    ):
                        body = body[1:]
                    elif cold_native_import_prefix(body):
                        body = body[2:]
                    if len(body) != 1 or not isinstance(body[0], (ast.Return, ast.Expr)):
                        finding(symbol, "delegate_shape_mismatch")
                visit(node.body, (*parents, node.name))
            elif isinstance(node, ast.ClassDef):
                visit(node.body, (*parents, node.name), protocol_class=any(
                    isinstance(base, ast.Name) and base.id == "Protocol"
                    for base in node.bases
                ))
            elif isinstance(node, (ast.If, ast.With, ast.AsyncWith, ast.For,
                                   ast.AsyncFor, ast.While) + TRY_NODES):
                visit(node.body, parents, protocol_class)
                visit(getattr(node, "orelse", []), parents, protocol_class)
                visit(getattr(node, "finalbody", []), parents, protocol_class)
                for handler in getattr(node, "handlers", []):
                    visit(handler.body, parents, protocol_class)
            elif isinstance(node, MATCH_NODES):
                for case in node.cases:
                    visit(case.body, parents, protocol_class)

    visit(tree.body)
    entries = [statement for statement in tree.body if isinstance(statement, ast.If)
               and "__main__" in ast.unparse(statement.test)]
    entry_key = path + ":<module>.__main__"
    if entry_key in allowed:
        if len(entries) != 1 or not reviewed_module_entry(entries[0], allowed[entry_key]):
            finding("<module>.__main__", "python_module_entry_algorithm")
        # An exact record is mandatory: never fall back after missing or drifted
        # compiler/import/continuation boundaries, even to a valid single call.
        entries = []
    for statement in entries:
        body = statement.body
        if body and isinstance(body[0], ast.Expr) and isinstance(body[0].value, ast.Constant) \
                and isinstance(body[0].value.value, str):
            body = body[1:]
        if body and isinstance(body[0], ast.ImportFrom) and body[0].module == "kerykeion" \
                and body[0].level == 0 and len(body[0].names) == 1 \
                and body[0].names[0].name == "_native" and body[0].names[0].asname is None:
            body = body[1:]
        console_shapes = [ast.dump(ast.parse(code).body[0]) for code in (
            "main()", "sys.exit(main())", "raise SystemExit(main())"
        )]
        if statement.orelse or len(body) != 1 or not (
            ast.dump(body[0]) in console_shapes
            or isinstance(body[0], ast.Expr) and direct_native_expression(body[0].value)
        ):
            finding("<module>.__main__", "python_module_entry_algorithm")
    for node in ast.walk(tree):
        if (isinstance(node, ast.Lambda) and node not in reviewed_callbacks
                and not direct_native_expression(node.body)):
            finding(f"<lambda>@{node.lineno}:{node.col_offset}", "python_lambda_algorithm")
        if isinstance(node, ast.Call):
            name = ast.unparse(node.func)
            if name in {"exec", "eval", "compile", "__import__"} or name.startswith(
                ("subprocess.", "os.system", "os.popen")
            ):
                finding("<module>", "dynamic_or_subprocess_executor")
        if isinstance(node, (ast.Assign, ast.AnnAssign)) and any(
            isinstance(n, (ast.ListComp, ast.DictComp, ast.GeneratorExp))
            for n in ast.walk(node)
        ):
            finding("<module>", "initialization_algorithm")
    return findings


def rust_production_text(text):
    """Exclude only complete Rust modules guarded by the exact cfg(test).

    Strings and comments are masked before finding attributes/braces; nested
    block comments remain masked. Unclosed modules are conservatively retained.
    Production before/after a test module stays visible to executor checks.
    """
    masked = list(text)
    index = 0
    while index < len(text):
        end = index
        if text.startswith("//", index):
            found = text.find("\n", index)
            end = len(text) if found < 0 else found
        elif text.startswith("/*", index):
            depth, end = 1, index + 2
            while depth and end < len(text):
                if text.startswith("/*", end):
                    depth += 1
                    end += 2
                elif text.startswith("*/", end):
                    depth -= 1
                    end += 2
                else:
                    end += 1
        else:
            raw = (
                re.match(r'r(#{0,255})"', text[index:]) if text[index] == "r" else None
            )
            if raw:
                found = text.find('"' + raw.group(1), index + raw.end())
                end = len(text) if found < 0 else found + 1 + len(raw.group(1))
            elif text[index] == '"':
                end = index + 1
                while end < len(text):
                    if text[end] == "\\":
                        end += 2
                    elif text[end] == '"':
                        end += 1
                        break
                    else:
                        end += 1
            elif text[index] == "'":
                character = re.match(
                    r"'(?:[^'\\\n]|\\u\{[0-9a-fA-F_]+\}|\\[^\n])'", text[index:]
                )
                if character:
                    end = index + character.end()
        if end > index:
            masked[index:end] = " " * (end - index)
            index = end
        else:
            index += 1
    structural = "".join(masked)
    pattern = re.compile(r"#\[\s*cfg\s*\(\s*test\s*\)\s*\]\s*mod\s+\w+\s*\{")
    output = list(text)
    for module in pattern.finditer(structural):
        depth, end = 1, module.end()
        while depth and end < len(text):
            depth += (structural[end] == "{") - (structural[end] == "}")
            end += 1
        if not depth:
            output[module.start() : end] = " " * (end - module.start())
    return "".join(output)


def family_matches(path, family):
    """Select an exact repository file, a path prefix or a named directory."""
    return (
        path == family
        or path.startswith(family.rstrip("/") + "/")
        or "/" + family + "/" in path
    )


def inspect_native(text, path):
    """Reject interpreter/embedded-code fallback and imports of old factories.

    Canonical schemas and caller extensions are legitimate bridge imports;
    domain factory imports and embedded source are not a native implementation.
    """
    text = rust_production_text(text)
    findings = []
    factory_text = text
    # This exact entry snapshot is a documented public mutable setting. It
    # obtains data, never a factory or a computation, and is read only once.
    # Repeated reads, other names, callbacks and other paths remain findings.
    if path == "crates/python/src/subjects/factory.rs":
        public_configuration = (
            r'\bpy\s*\.\s*import\s*\(\s*'
            r'"kerykeion\.astrological_subject\.factory"\s*\)\s*\?\s*'
            r'\.\s*getattr\s*\(\s*"EPHE_DATA_PATH"\s*\)\s*\?\s*'
            r'\.\s*extract\s*::\s*<\s*Option\s*<\s*String\s*>\s*>\s*\(\s*\)\s*\?'
        )
        matches = list(re.finditer(public_configuration, text))
        if len(matches) == 1:
            match = matches[0]
            factory_text = text[:match.start()] + " " * (match.end() - match.start()) + text[match.end():]
    for pattern, kind in [
        (r'\.import\("kerykeion\.[^"]*factory"', "python_factory_reentry"),
        (
            r"(?:run|eval)\(.*(?:c_str!|CString)|include_(?:str|bytes)!\([^)]*\.py",
            "embedded_python_executor",
        ),
        (r'Command::new\("python', "python_subprocess_fallback"),
    ]:
        if re.search(pattern, factory_text if kind == "python_factory_reentry" else text):
            findings.append({"path": path, "symbol": "<native>", "kind": kind})
    return findings


def check_exports(expected, actual):
    """Report removed public names independently of allowed delegate shapes."""
    return [
        {"path": "<exports>", "symbol": name, "kind": "missing_export"}
        for name in sorted(set(expected) - set(actual))
    ]


def collect_native_references(text, path):
    """Collect literal extension names without importing a Python facade.

    Resolve explicit module/export imports and their aliases, including package
    relative imports. Dynamic attribute names, module escapes and alias writes
    stay unresolved findings. Native module operands are never transport values.
    This proves export presence only, not runtime routes, signatures,
    callability or arbitrary Python data flow.
    """
    tree = ast.parse(text)
    parents = {child: node for node in ast.walk(tree)
               for child in ast.iter_child_nodes(node)}
    modules, expected, findings = {("_native",)}, set(), []

    def unresolved(node):
        line = getattr(node, "lineno", 1)
        findings.append({"path": path, "symbol": f"<native>@{line}",
                         "kind": "unresolved_native_reference"})

    def module_name(node):
        if not node.level:
            return tuple((node.module or "").split("."))
        parts = Path(path).parts
        package = parts[1:-1] if parts[:1] == ("python",) else ()
        if not package or node.level > len(package):
            return ()
        return (*package[:len(package) - node.level + 1],
                *(tuple(node.module.split(".")) if node.module else ()))

    def dotted(node):
        if isinstance(node, ast.Name):
            return (node.id,)
        if isinstance(node, ast.Attribute):
            prefix = dotted(node.value)
            return (*prefix, node.attr) if prefix else ()
        return ()

    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for alias in node.names:
                if alias.name == "kerykeion._native":
                    modules.add((alias.asname,) if alias.asname else
                                ("kerykeion", "_native"))
        elif isinstance(node, ast.ImportFrom):
            module = module_name(node)
            for alias in node.names:
                if module == ("kerykeion",) and alias.name == "_native":
                    modules.add((alias.asname or alias.name,))
                elif module == ("kerykeion", "_native"):
                    if alias.name == "*":
                        unresolved(node)
                    else:
                        expected.add(alias.name)

    # Admit only the exact canonical import/zero-argument binding pair in
    # its own lexical body. A changed/rebound provider remains unresolved.
    # The assignment is the only waived Store node; all attributes, dynamic
    # names, escapes and subsequent writes still use the ordinary strict walk.
    cold_stores = set()
    for scope in ast.walk(tree):
        if not isinstance(scope, (ast.Module, ast.FunctionDef, ast.AsyncFunctionDef)):
            continue
        imported = None
        for statement in scope.body:
            candidate = ast.parse(
                "from kerykeion_cli._native_import import native_module as _native_module"
            ).body[0]
            if ast.dump(statement) == ast.dump(candidate):
                imported = statement
                continue
            rebound = any(
                isinstance(part, ast.Name) and part.id == "_native_module"
                and isinstance(part.ctx, (ast.Store, ast.Del))
                or isinstance(part, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef))
                and part.name == "_native_module"
                or isinstance(part, ast.arg) and part.arg == "_native_module"
                or isinstance(part, ast.alias) and (part.asname or part.name) == "_native_module"
                for part in ast.walk(statement)
            )
            if rebound:
                imported = None
            if imported is not None and cold_native_import_prefix([imported, statement]):
                cold_stores.add(statement.targets[0])

    # Public translation data drops its private module binding after construction.
    # Match the whole executable module so no other delete, alias or use is exempt.
    cleanup = None
    if path == "python/kerykeion/settings/translation_strings.py":
        template = ast.parse("from kerykeion import _native\n"
                             "LANGUAGE_SETTINGS = _native.settings_default_languages()\n"
                             "del _native")
        body = tree.body[1:] if ast.get_docstring(tree) is not None else tree.body
        if [ast.dump(n) for n in body] == [ast.dump(n) for n in template.body]:
            cleanup = body[-1].targets[0]

    roots = {module[0] for module in modules}
    for node in ast.walk(tree):
        if node is cleanup:
            continue
        if ((isinstance(node, ast.Name) and node.id in roots
             and isinstance(node.ctx, (ast.Store, ast.Del)) and node not in cold_stores)
                or isinstance(node, ast.arg) and node.arg in roots):
            unresolved(node)
        if not isinstance(node, (ast.Name, ast.Attribute)) or dotted(node) not in modules:
            continue
        if isinstance(node, ast.Name) and not isinstance(node.ctx, ast.Load):
            continue
        parent = parents.get(node)
        if isinstance(parent, ast.Attribute) and parent.value is node:
            expected.add(parent.attr)
        elif (isinstance(parent, ast.Call) and parent.args
              and parent.args[0] is node and isinstance(parent.func, ast.Name)
              and parent.func.id in {"getattr", "hasattr"}):
            if (len(parent.args) >= 2 and isinstance(parent.args[1], ast.Constant)
                    and isinstance(parent.args[1].value, str)):
                expected.add(parent.args[1].value)
            else:
                unresolved(parent)
        else:
            unresolved(node)
    return expected, findings


# The child loads only the identified extension, never its package facade or an
# application function. Output is a RAM-only metadata transport to this process.
NATIVE_INVENTORY_CODE = r'''
import hashlib
import importlib.machinery
import importlib.metadata
import importlib.util
import json
import sys
from pathlib import Path
from types import ModuleType

expected_sha, expected_prefix = sys.argv[1], Path(sys.argv[2]).resolve()
if Path(sys.prefix).resolve() != expected_prefix:
    raise ValueError("native interpreter prefix mismatch")
distribution = importlib.metadata.distribution("kerykeion")
if distribution.version != "7.0.0b1":
    raise ValueError("native distribution version mismatch")
files = distribution.files
if files is None:
    raise ValueError("native distribution has no file inventory")
candidates = [entry for entry in files if entry.parts[:1] == ("kerykeion",)
              and len(entry.parts) == 2
              and any(entry.name == "_native" + suffix
                      for suffix in importlib.machinery.EXTENSION_SUFFIXES)]
if len(candidates) != 1:
    raise ValueError("native distribution must contain one extension")
origin = Path(distribution.locate_file(candidates[0])).resolve()
if not origin.is_relative_to(expected_prefix) or not origin.is_file():
    raise ValueError("native extension is outside the installed prefix")
def native_sha():
    with origin.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()
if native_sha() != expected_sha:
    raise ValueError("native extension SHA256 mismatch")
spec = importlib.util.spec_from_file_location("kerykeion._native", origin)
if spec is None or not isinstance(spec.loader, importlib.machinery.ExtensionFileLoader):
    raise ValueError("native extension loader mismatch")
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)
if type(module) is not ModuleType:
    raise ValueError("native extension is not an exact module")
namespace = ModuleType.__getattribute__(module, "__dict__")
if (type(namespace.get("__file__")) is not str
        or Path(namespace["__file__"]).resolve() != origin
        or namespace.get("__spec__") is not spec):
    raise ValueError("loaded native origin mismatch")
exports = sorted(name for name in namespace if type(name) is str)
if native_sha() != expected_sha:
    raise ValueError("native extension changed during inventory")
print(json.dumps({"prefix": str(expected_prefix), "origin": str(origin),
                  "native_sha256": expected_sha, "exports": exports}))
'''


def installed_native_inventory(python, sha256):
    """Read identity-bound installed module keys in an isolated interpreter.

    Validate prefix, wheel location and extension bytes before loading and
    again afterward. Bound the isolated process to 60 seconds without retries.
    Read the exact module dictionary without invoking export
    getters or APIs. Package facades, Source and caller application bodies are
    not imported. Return metadata in RAM; process/identity failures are errors.
    """
    python = Path(python).absolute()
    prefix = python.parent.parent.resolve()
    process = subprocess.run(
        [str(python), "-I", "-B", "-c", NATIVE_INVENTORY_CODE, sha256, str(prefix)],
        cwd="/", capture_output=True, text=True, check=True, timeout=60,
    )
    result = json.loads(process.stdout)
    if (not isinstance(result, dict) or result.get("prefix") != str(prefix)
            or result.get("native_sha256") != sha256
            or not isinstance(result.get("origin"), str)
            or not Path(result["origin"]).is_absolute()
            or not Path(result["origin"]).is_relative_to(prefix)
            or not isinstance(result.get("exports"), list)
            or not all(type(name) is str for name in result["exports"])):
        raise ValueError("isolated native inventory metadata mismatch")
    return result


def main():
    """Report findings globally, or fail strict checks for a selected family.

    Default mode retains the structural-only CLI contract. Final verification
    additionally requires an installed interpreter and exact extension SHA via
    --require-native-exports. Export presence does not prove native routing;
    unresolved dynamic references and inventory errors remain strict findings.
    """
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--strict", action="store_true")
    p.add_argument("--family", action="append", default=[])
    p.add_argument("--native-python", type=Path,
                   help="installed prefix interpreter for isolated export inventory")
    p.add_argument("--native-sha256", help="exact installed extension SHA256")
    p.add_argument("--require-native-exports", action="store_true",
                   help="require identity-bound export checking for the final gate")
    args = p.parse_args()
    export_check = bool(args.require_native_exports or args.native_python
                        or args.native_sha256 is not None)
    if export_check and (args.native_python is None or args.native_sha256 is None
                         or re.fullmatch(r"[0-9a-f]{64}", args.native_sha256) is None):
        p.error("native export checking requires --native-python and a lowercase "
                "64-hex --native-sha256")
    allow_path = ROOT / "validation/manifests/rust-core/bridge-allowlist.json"
    allow = json.loads(allow_path.read_text()) if allow_path.exists() else {}
    shared = shared_bridge_records()
    if allow.keys() & shared.keys():
        raise ValueError("duplicate architecture bridge declaration")
    allow.update(shared)
    paths = sorted((ROOT / "python/kerykeion").rglob("*.py")) + sorted(
        (ROOT / "cli/kerykeion_cli").rglob("*.py")
    )
    findings = []
    expected, unresolved = set(), []
    for path in paths:
        relative = str(path.relative_to(ROOT))
        if export_check:
            names, unknown = collect_native_references(
                path.read_text(), relative,
            )
            expected.update(names)
            unresolved.extend(unknown)
        if args.family and not any(
            family_matches(relative, family) for family in args.family
        ):
            continue
        findings.extend(inspect_python(path.read_text(), relative, allow))
    for path in (ROOT / "crates/python/src").rglob("*.rs"):
        findings.extend(inspect_native(path.read_text(), str(path.relative_to(ROOT))))
    report = {"strict": args.strict, "families": args.family, "findings": findings}
    if export_check:
        findings.extend(unresolved)
        scope = {"reference_scope": "all_shipped_facades",
                 "expected_count": len(expected),
                 "references_complete": not unresolved, "inventory_checked": False}
        report["native_exports"] = scope
        try:
            inventory = installed_native_inventory(args.native_python, args.native_sha256)
        except Exception as error:
            findings.append({"path": "<exports>", "symbol": type(error).__name__,
                             "kind": "native_inventory_error"})
        else:
            findings.extend(check_exports(expected, inventory["exports"]))
            scope.update({"inventory_checked": True, "prefix": inventory["prefix"],
                          "origin": inventory["origin"],
                          "native_sha256": inventory["native_sha256"],
                          "actual_count": len(inventory["exports"])})
    print(json.dumps(report, indent=2))
    return int(args.strict and bool(findings))


if __name__ == "__main__":
    raise SystemExit(main())
