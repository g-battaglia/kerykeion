"""Offline contributor commands. Usage: python tools/dev.py check [--dry-run].

Use the existing test runners, not the developer's installed kerykeion. Every
Python product check starts with fresh release wheels in a new directory.
Use Python 3.12+, uv, the pinned Rust toolchain, and populated offline caches.
Run setup in a virtual environment. Check is quick; verify defaults to standard.
"""

import argparse
import hashlib
import json
import os
import shlex
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path
from zipfile import ZipFile

if __package__:
    from .checks.engine_policy import check_name, check_requirements
    from .checks.verify_wheel_install import environment
    from .rust_core.differential import verify_source
else:
    from checks.engine_policy import check_name, check_requirements
    from checks.verify_wheel_install import environment
    from rust_core.differential import verify_source

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "target"
ORACLE = TARGET / "oracle/6.1.1"
BIN = "Scripts" if os.name == "nt" else "bin"
EXE = ".exe" if os.name == "nt" else ""
PYTHON = Path(sys.executable)
WATCHDOG = (PYTHON, "-B", ROOT / "tools/run_resource_limited.py", "--rss-limit-mib", "12288", "--")
LOCKED = ("--offline", "--locked", "-j", "2")


def interpreter(prefix):
    return prefix / BIN / ("python" + EXE)


def require_space():
    free = shutil.disk_usage(ROOT).free
    if free < 20 * 2**30:
        raise ValueError(f"Build needs 20 GiB free; found {free / 2**30:.1f} GiB")


def doctor():
    """Check the local toolchain and the locked Cargo cache without compiling."""
    require_space()
    if sys.version_info < (3, 12):  # noqa: UP036 - doctor also runs before the project is installed.
        raise ValueError("Use Python 3.12 or later")
    for tool in ("git", "uv", "rustc", "cargo"):
        if not shutil.which(tool):
            raise ValueError(f"Missing executable: {tool}")
    pin = tomllib.loads((ROOT / "rust-toolchain.toml").read_text())["toolchain"]["channel"]
    offline = dict(os.environ, RUSTUP_AUTO_INSTALL="0", CARGO_NET_OFFLINE="true")
    version = subprocess.check_output(["rustc", "-V"], cwd=ROOT, env=offline, text=True).split()[1]
    if version != pin:
        raise ValueError(f"Expected Rust {pin}, found {version}")
    subprocess.run(
        ["cargo", "metadata", "--locked", "--offline", "--format-version", "1"],
        cwd=ROOT,
        check=True,
        stdout=subprocess.DEVNULL,
        env=offline,
    )
    print(f"Rust {pin}; Python {sys.version.split()[0]}; locked dependencies available")
    subprocess.run([PYTHON, "-IB", "-c", "import psutil, maturin"], check=True)
    print(f"Oracle export: {ORACLE} ({'present, not verified' if ORACLE.is_dir() else 'not set up'})")


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def source_id():
    """Include local uncommitted inputs in the receipt, never just HEAD."""
    paths = subprocess.check_output(
        [
            "git",
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            "src",
            "crates",
            "python",
            "cli",
            "assets",
            "examples",
            "Cargo.toml",
            "Cargo.lock",
            "LICENSE",
            "README.md",
            "pyproject.toml",
            "rust-toolchain.toml",
            "docs/upstream-NOTICE.txt",
            "tools/perf",
            "build.rs",
            ".cargo",
        ],
        cwd=ROOT,
    )
    digest = hashlib.sha256()
    for name in sorted(paths.rstrip(b"\0").split(b"\0")):
        path = ROOT / os.fsdecode(name)
        digest.update(name + b"\0" + (sha256(path).encode() if path.is_file() else b"absent"))
    return digest.hexdigest()


def installed_hash(wheel, binary):
    """The selected install must contain the binary from this build, byte for byte."""
    with ZipFile(wheel) as archive:
        matches = [name for name in archive.namelist() if name.endswith("/" + binary.name)]
        if len(matches) != 1 or hashlib.sha256(archive.read(matches[0])).hexdigest() != sha256(binary):
            raise ValueError(f"{binary.name} does not match {wheel.name}")
    return sha256(binary)


def check_oracle(repository, oracle):
    """Verify the export and the isolated interpreter; return the loaded SDK binary."""
    source = oracle / "source"
    verify_source(source, repository)
    # A verified export alone does not establish what the interpreter imports.
    with tempfile.TemporaryDirectory() as home:
        probe = (
            "import json, importlib.metadata, importlib.util; "
            "packages = [d.name for d in importlib.metadata.distributions()]; "
            "packages.extend(n for n in ('swisseph', 'sweph') if importlib.util.find_spec(n)); "
            "import kerykeion, libephemeris; from libephemeris import _core; "
            "print(json.dumps([kerykeion.__file__, libephemeris.__version__, _core.__file__, packages]))"
        )
        output = subprocess.check_output(
            [interpreter(oracle / "venv"), "-IB", "-c", probe],
            env=environment(Path(home)),
            cwd=home,
            text=True,
        )
    origin, version, native, packages = json.loads(output)
    for package in packages:
        check_name(package, str(oracle))
    if Path(origin).resolve() != (source / "kerykeion/__init__.py").resolve():
        raise ValueError(f"Oracle interpreter imported the wrong package: {origin}")
    pin = json.loads((ROOT / "validation/source/source-pin.json").read_bytes())
    if f"libephemeris=={version}" != pin["python_default_backend"]:
        raise ValueError(f"Unexpected oracle LibEphemeris version: {version}")
    binary = Path(native).resolve(strict=True)
    if not binary.is_file() or not binary.is_relative_to((oracle / "venv").resolve()):
        raise ValueError(f"Oracle interpreter imported a foreign SDK: {binary}")
    return binary


class Run:
    """Print and execute the same command sequence. Dry runs never create directories."""

    def __init__(self, dry_run):
        self.dry_run = dry_run
        self.out = TARGET / "dev" / "RUN"
        self.env = dict(
            os.environ,
            CARGO_BUILD_JOBS="2",
            RUST_TEST_THREADS="2",
            CARGO_TARGET_DIR=str(TARGET),
            PYO3_PYTHON=str(PYTHON),
            CARGO_NET_OFFLINE="true",
            RUSTUP_AUTO_INSTALL="0",
            KERYKEION_BACKEND="libephemeris",
            KERYKEION_TEST_BACKEND="libephemeris",
            KERYKEION_LEB_MODE="leb",
            LIBEPHEMERIS_PRECISION="base",
            LIBEPHEMERIS_NETWORK_POLICY="sealed",
            TZ="UTC",
            UV_OFFLINE="1",
            UV_PYTHON_DOWNLOADS="never",
            PYTHONDONTWRITEBYTECODE="1",
        )

    def command(self, *args, cwd=ROOT, heavy=False, env=None):
        command = [*WATCHDOG, *args] if heavy else list(args)
        print(f"[{cwd.relative_to(ROOT)}] {shlex.join(map(str, command))}", file=sys.stderr, flush=True)
        if self.dry_run:
            return
        if heavy:
            require_space()
        subprocess.run(command, cwd=cwd, env=env or self.env, check=True)

    def quick(self):
        self.command("cargo", "fmt", "--all", "--", "--check")
        self.command(PYTHON, "tools/checks/facade_budget.py", "--strict", "--summary")
        self.command(PYTHON, "-m", "tools.rust_core.architecture", "--strict")
        self.command(PYTHON, "tools/checks/architecture_boundaries.py")
        self.command(PYTHON, "tools/checks/cli_package_contents.py")
        for folder, pattern in [
            ("tools/checks", "test_dev.py"),
            ("tools/checks", "test_engine_policy.py"),
            ("tools/checks", "test_python_runner_leb.py"),
            ("tools/checks", "test_model_field_order.py"),
            ("tools/snapshot", "test*.py"),
            ("tests/python_compatibility", "test_facade_budget.py"),
        ]:
            if not any((ROOT / folder).glob(pattern)):
                raise ValueError(f"No tests matched {folder}/{pattern}")
            self.command(PYTHON, "-m", "unittest", "discover", "-s", folder, "-p", pattern)

    def rust_tests(self, scope):
        self.command("cargo", "test", "-p", f"kerykeion-{scope}", *LOCKED, "--no-fail-fast", heavy=True)

    def build(self, constraints=None):
        self.revision = "<source fingerprint>"
        if not self.dry_run:
            require_space()
            self.out.parent.mkdir(parents=True, exist_ok=True)
            self.out = Path(tempfile.mkdtemp(dir=self.out.parent))
            self.inputs = source_id()
        print(f"Artifacts: {self.out}", file=sys.stderr, flush=True)
        wheels = self.out / "wheels"
        prefix = self.out / "venv"
        self.python = interpreter(prefix)
        self.cli = prefix / BIN / ("kerykeion" + EXE)
        for cwd in (ROOT, ROOT / "cli"):
            self.command(
                PYTHON,
                "-m",
                "maturin",
                "build",
                "--release",
                *LOCKED,
                "-i",
                PYTHON,
                "--out",
                wheels,
                cwd=cwd,
                heavy=True,
            )
        if self.dry_run:
            packages = [wheels / "kerykeion-*.whl", wheels / "kerykeion_cli-*.whl"]
        else:
            (library,) = wheels.glob("kerykeion-*.whl")
            (cli,) = wheels.glob("kerykeion_cli-*.whl")
            packages = [library, cli]
        self.command(PYTHON, "tools/checks/engine_policy.py", *packages)
        self.command("uv", "venv", "--offline", "--python", PYTHON, prefix)
        self.command(
            "uv",
            "pip",
            "install",
            "--offline",
            "--python",
            self.python,
            *packages,
            *(["--constraint", constraints, "tzdata"] if constraints else []),
            *(["tzdata==2026.3"] if os.name == "nt" and not constraints else []),
        )
        self.native = "<installed-native-sha256>"
        self.runtime = environment(self.out / "home")
        self.runtime["PATH"] = str(prefix / BIN) + os.pathsep + self.runtime["PATH"]
        if not self.dry_run:
            if self.inputs != source_id():
                raise ValueError("Build inputs changed during wheel preparation; rebuild before testing")
            (native,) = [
                p for p in prefix.glob("**/site-packages/kerykeion/_native*") if p.suffix in {".so", ".pyd"}
            ]
            self.native = installed_hash(library, native)
            self.native_path = native
            receipt = {
                "head": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
                "inputs_sha256": self.inputs,
                "constraints_sha256": sha256(constraints) if constraints else None,
                "native": self.native,
                "cli": installed_hash(cli, self.cli),
                "wheels": {p.name: sha256(p) for p in packages},
            }
            self.revision = f"{receipt['head']}+{self.inputs}"
            (self.out / "build.json").write_text(json.dumps(receipt, indent=2) + "\n")
            (self.out / "home").mkdir()
            # Cross-interface tests must use the CLI admitted from this wheel,
            # not a caller-supplied executable or an unverified PATH lookup.
            self.runtime.update(
                KERYKEION_TEST_CLI_BINARY=str(self.cli),
                KERYKEION_TEST_CLI_SHA256=receipt["cli"],
            )
        self.command(
            self.python,
            "-IB",
            "tools/checks/verify_wheel_install.py",
            "--smoke-only",
            heavy=True,
            env=self.runtime,
        )

        self.command(
            PYTHON, "-m", "tools.rust_core.architecture", "--strict", "--require-native-exports",
            "--native-python", self.python, "--native-sha256", self.native,
            heavy=True,
            env=self.runtime,
        )

    def install_test_packages(self, constraints=None):
        """Add NumPy for the numeric admission tests, after the checks of the bare wheels."""
        if constraints:
            packages = ["numpy", "--constraint", constraints]
        else:
            locked = tomllib.loads((ROOT / "uv.lock").read_text(encoding="utf-8"))["package"]
            (version,) = {package["version"] for package in locked if package["name"] == "numpy"}
            packages = [f"numpy=={version}"]
        self.command("uv", "pip", "install", "--offline", "--python", self.python, *packages)

    def pyo3_tests(self, image):
        """Run the Rust binding tests against the verified wheel and four Base groups."""
        if self.dry_run:
            site = "<verified-wheel-site>"
        else:
            if source_id() != self.inputs or sha256(self.native_path) != self.native:
                raise ValueError("Build inputs or installed extension changed before PyO3 tests")
            site = str(self.native_path.parent.parent)

        # Cargo embeds CPython rather than launching the wheel's interpreter.
        # Do not let an inherited checkout or a user installation supply models.
        env = {key: value for key, value in self.env.items() if not key.startswith("PYTHON")}
        env.update(
            PYTHONPATH=site,
            PYTHONNOUSERSITE="1",
            PYTHONDONTWRITEBYTECODE="1",
            KERYKEION_LEB_FILE=str(image),
        )
        self.command("cargo", "test", "-p", "kerykeion-python", "--lib", *LOCKED, heavy=True, env=env)

    def geometry_environment(self, runtime):
        """Build the direct SDK probe for the LibEphemeris wheels produced by this command."""
        self.command(
            "cargo", "build", "-p", "kerykeion-backend-libephemeris",
            "--example", "aspect_geometry_lib", *LOCKED, heavy=True,
        )
        probe = TARGET / "debug/examples" / ("aspect_geometry_lib" + EXE)
        return dict(runtime, KERYKEION_GEOMETRY_PROBE=str(probe))

    def python_tests(self, filename):
        runtime = self.runtime
        if filename == "test_aspect_geometry_pair2.py":
            runtime = self.geometry_environment(runtime)
        self.command(
            self.python,
            "-IB",
            ROOT / "tools/run_python_tests.py",
            "--child",
            ROOT / "tests/python_compatibility" / filename,
            "--installed-native-sha256",
            self.native,
            heavy=True,
            env=runtime,
        )

    def full(self, repository, baseline, image, sdk_sha256, oracle):
        self.command(
            "cargo",
            "doc",
            "--workspace",
            "--no-deps",
            "--document-private-items",
            *LOCKED,
            heavy=True,
            env=dict(self.env, RUSTDOCFLAGS="-D warnings"),
        )
        self.command("cargo", "test", "--workspace", "--doc", *LOCKED, heavy=True)
        snapshot = self.out / "snapshot"
        self.command(
            self.python,
            "-IB",
            "tools/checks/verify_wheel_install.py",
            "--out",
            snapshot,
            heavy=True,
            env=self.runtime,
        )
        self.command(PYTHON, "tools/snapshot/compare.py", baseline, snapshot, heavy=True)
        # Full verification selects LibEphemeris. Both the engine-specific and
        # selected-engine probes must check the same verified source SDK, not
        # the candidate extension or a digest inherited from another backend.
        receipt = self.out / "oracle-inputs.json"
        if not self.dry_run:
            evidence = {
                "oracle_sdk_sha256": sdk_sha256,
                "base_core_sha256": sha256(image),
                "source_backend": {"backend": "libephemeris", "native_sha256": sdk_sha256},
            }
            with receipt.open("x", encoding="utf-8") as stream:
                json.dump(evidence, stream, indent=2)
                stream.write("\n")
        oracle_env = dict(
            self.runtime,
            KERYKEION_SOURCE_REPOSITORY=str(repository),
            KERYKEION_SOURCE_ROOT=str(oracle / "source"),
            KERYKEION_SOURCE_PYTHON=str(interpreter(oracle / "venv")),
            # Cumulative setup reads the directory, not the single-image override.
            KERYKEION_TEST_LEB_DIRECTORY=str(image.parent),
            # Only the explicit Skyfield trace child should bind this kernel.
            KERYKEION_TEST_TRACE_SPK_FILE=str(image.parent.parent / "de440.bsp"),
            KERYKEION_TEST_LIB_SDK_NATIVE_SHA256=sdk_sha256,
            KERYKEION_TEST_SDK_NATIVE_SHA256=sdk_sha256,
            KERYKEION_TEST_SDK_ADMISSION=str(receipt),
        )
        for scope in ("critical", "owned"):
            self.command(
                PYTHON,
                "tools/run_python_tests.py",
                "--scope",
                scope,
                "--leb-file",
                image,
                "--python",
                self.python,
                "--installed-native-sha256",
                self.native,
                "--output",
                self.out / f"{scope}.json",
                heavy=True,
                env=self.geometry_environment(oracle_env) if scope == "owned" else oracle_env,
            )

    def benchmark(self, data):
        self.command(
            "cargo",
            "build",
            "--release",
            "--example",
            "perf_core",
            *LOCKED,
            heavy=True,
        )
        if not self.dry_run and source_id() != self.inputs:
            raise ValueError("Core and installed wheels have different build inputs")
        self.command(
            PYTHON,
            "tools/snapshot/bench.py",
            "capture",
            "--idle-confirmed",
            "--revision",
            self.revision,
            "--python",
            self.python,
            "--cli",
            self.cli,
            "--core",
            TARGET / "release/examples" / ("perf_core" + EXE),
            "--leb-data-dir",
            data,
            "--out",
            self.out / "bench.json",
            heavy=True,
        )


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("command", choices=("doctor", "setup", "check", "test", "build", "bench", "verify"))
    parser.add_argument("--dry-run", action="store_true", help="Print steps without running them")
    parser.add_argument(
        "--scope", choices=("core", "cli", "python", "pyo3"),
        help="Required for test; pyo3 runs the Rust binding tests with --leb-data-dir",
    )
    parser.add_argument("--file", help="One test_*.py in tests/python_compatibility (Python only)")
    parser.add_argument(
        "--level", choices=("quick", "standard", "full"), help="verify defaults to standard"
    )
    parser.add_argument(
        "--repository", type=Path, help="Full only: read-only 6.1.1 Git repository (default: ../kerykeion)"
    )
    parser.add_argument("--baseline", type=Path, help="Prior matching snapshot for full verification")
    parser.add_argument("--oracle-dir", type=Path, help="Full only: isolated 6.1.1 export from tools/oracle/setup.py")
    parser.add_argument(
        "--constraints",
        type=Path,
        help="Match runtime dependencies to an exported oracle requirements file",
    )
    parser.add_argument("--leb-data-dir", type=Path, help="Parent of leb/ with all four Base groups")
    parser.add_argument(
        "--idle-confirmed", action="store_true", help="Required for bench and full verification"
    )
    args = parser.parse_args(argv)
    command = args.command
    full = command == "verify" and args.level == "full"
    timed = full or command == "bench"
    needs_base = timed or args.scope == "pyo3"
    if (command == "test") != bool(args.scope):
        parser.error("test requires --scope; other commands do not accept it")
    if args.level and command != "verify":
        parser.error("--level applies only to verify")
    if args.file is not None and (
        args.scope != "python"
        or not Path(args.file).match("test_*.py")
        or Path(args.file).name != args.file
        or not (ROOT / "tests/python_compatibility" / args.file).is_file()
    ):
        parser.error("use test --scope python --file with an existing test_*.py filename")
    if args.constraints and not (
        command in ("bench", "build")
        or args.scope in ("python", "pyo3")
        or (command == "verify" and args.level not in ("quick", "full"))
    ):
        parser.error("--constraints applies only to Python builds; full uses the 6.1.1 export")
    if args.repository and not full:
        parser.error("--repository applies only to full verification")
    if args.oracle_dir and not full:
        parser.error("--oracle-dir applies only to full verification")
    oracle = (args.oracle_dir or ORACLE).resolve()
    repository = args.repository or ROOT.parent / "kerykeion"
    if full != bool(args.baseline):
        parser.error("--baseline is required only for verify --level full")
    if timed != args.idle_confirmed:
        parser.error("--idle-confirmed is required only for bench and full verification")
    if needs_base != bool(args.leb_data_dir):
        parser.error("--leb-data-dir is required only for pyo3 tests, bench and full verification")
    run = Run(args.dry_run)
    try:
        if command == "doctor":
            if args.dry_run:
                print("Check Python, Rust, disk space, tools and locked dependencies")
            else:
                doctor()
            return 0
        if command == "setup":
            if not args.dry_run and sys.prefix == sys.base_prefix:
                raise ValueError("Run setup inside a virtual environment, not the global interpreter")
            run.command(
                "uv", "pip", "install", "--offline", "--python", PYTHON, "psutil>=7.2.2", "maturin>=1.15,<2"
            )
            return 0
        # Relocated-artifact checks admit their own binary. A source-tree test
        # must not silently run that executable instead of Cargo's fresh build.
        tests_cli = args.scope == "cli" or (command == "verify" and args.level != "quick")
        if tests_cli and "KERYKEION_TEST_CLI_BINARY" in run.env:
            raise ValueError("Unset KERYKEION_TEST_CLI_BINARY to test the CLI built by Cargo")
        if needs_base and not args.dry_run:
            for group in ("core", "asteroids", "exotics", "apogee"):
                image = args.leb_data_dir / "leb" / f"base_{group}.leb2"
                if not image.is_file() or not image.stat().st_size:
                    raise ValueError(f"Missing or empty Base image: {image}")
        constraints = args.constraints or (oracle / "requirements.txt" if full else None)
        if constraints and not args.dry_run:
            check_requirements(constraints)
        if full:
            base_image = args.leb_data_dir.resolve() / "leb/base_core.leb2"
            sdk_sha256 = "<oracle-sdk-sha256>"
            if not args.dry_run:
                if not json.loads((args.baseline / "index.json").read_bytes()):
                    raise ValueError("Empty snapshot baseline")
                sdk_sha256 = sha256(check_oracle(repository.resolve(), oracle))
        run.command(PYTHON, "tools/checks/engine_policy.py", heavy=True)
        if command in ("check", "verify"):
            run.quick()
            if command == "check" or args.level == "quick":
                return 0
            run.command(
                "cargo",
                "clippy",
                "--workspace",
                "--all-targets",
                *LOCKED,
                "--",
                "-D",
                "warnings",
                heavy=True,
            )
        for scope in ("core", "cli"):
            if args.scope == scope or command == "verify":
                run.rust_tests(scope)
        if args.scope in ("core", "cli"):
            return 0
        constraints = constraints.resolve(strict=not args.dry_run) if constraints else None
        run.build(constraints)
        if args.scope == "pyo3":
            run.pyo3_tests(args.leb_data_dir.resolve() / "leb/base_core.leb2")
            return 0
        if command in ("verify", "test"):
            run.install_test_packages(constraints)
            run.python_tests(args.file or "test_relationship_score_v2.py")
            if command == "verify":
                for test in (
                    "public_birth_components",
                    "public_geometry_edges",
                    "public_predictive_inputs",
                    "subject_request_keys",
                    "chart_request_keys",
                    "public_polar_fallback",
                    "public_sidereal_houses",
                    "public_relationship_score",
                    "public_score_positions",
                    "public_chart_data",
                    "public_svg_output",
                    "public_midpoints",
                ):
                    run.python_tests(f"test_{test}.py")
        if full:
            run.full(repository.resolve(), args.baseline.resolve(), base_image, sdk_sha256, oracle)
        if timed:
            run.benchmark(args.leb_data_dir.resolve())
        return 0
    except subprocess.CalledProcessError as error:
        return error.returncode if error.returncode > 0 else 128 - error.returncode
    except (OSError, ValueError) as error:
        print(f"dev: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
