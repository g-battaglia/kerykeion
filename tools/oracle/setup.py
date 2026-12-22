"""Install a pinned upstream oracle without changing the reference checkout.

Usage: python tools/oracle/setup.py --version {6.0.3,6.1.1}
"""

import argparse
import os
import shlex
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path
from shutil import rmtree

ROOT = Path(__file__).resolve().parents[2]
PINS = {
    "6.0.3": "f7608a1dee404afc16a440e4bf565eeeec46bcbd",
    "6.1.1": "6ed3438f9ac9bb5b3bef1d3e1386923b3caef292",
}


def install(version: str, repository: Path, output: Path, python: str) -> Path:
    """Export the verified tag and install its locked main dependencies."""
    if output.is_relative_to(repository):
        raise ValueError("The oracle output must be outside the reference checkout")
    git = ("git", "-C", str(repository))
    pin = subprocess.check_output(
        (*git, "rev-parse", "--verify", f"refs/tags/v{version}^{{commit}}"), text=True
    ).strip()
    if pin != PINS[version]:
        raise ValueError(f"v{version} points to {pin}; expected {PINS[version]}")

    output.parent.mkdir(parents=True, exist_ok=True)
    output.mkdir()  # Never overwrite an existing oracle or remove it on failure.
    source = output / "source"
    venv = output / "venv"
    executable = venv / ("Scripts/python.exe" if sys.platform == "win32" else "bin/python")
    try:
        source.mkdir()
        with tempfile.TemporaryFile() as archive:
            subprocess.run((*git, "archive", pin), stdout=archive, check=True)
            archive.seek(0)
            with tarfile.open(fileobj=archive) as files:
                files.extractall(source, filter="data")

        requirements = output / "requirements.txt"
        subprocess.run(
            ("uv", "export", "--frozen", "--no-default-groups", "--package", "kerykeion",
             "--no-emit-workspace", "--output-file", str(requirements)),
            cwd=source, check=True,
        )
        for requirement in requirements.read_text().splitlines():
            if not requirement.lstrip().startswith("#") and "swiss" in requirement.lower():
                raise ValueError("Swiss dependencies are forbidden in the application oracle")
        subprocess.run(("uv", "venv", "--python", python, str(venv)), check=True)
        subprocess.run(
            ("uv", "pip", "install", "--python", str(executable), "--require-hashes",
             "--requirement", str(requirements)), check=True,
        )
        subprocess.run(
            ("uv", "pip", "install", "--python", str(executable), "--no-deps", "--editable", str(source)),
            check=True,
        )
        # Prove the interpreter finds the exported package, not the checkout or candidate.
        with tempfile.TemporaryDirectory(dir=output) as home:
            env = {k: v for k, v in os.environ.items() if not k.startswith("KERYKEION_")}
            env.update(HOME=home, USERPROFILE=home, KERYKEION_BACKEND="libephemeris", LIBEPHEMERIS_NETWORK_POLICY="sealed")
            subprocess.run(
                (str(executable), "-I", "-c",
                 "import sys, kerykeion, libephemeris; from pathlib import Path; "
                 "assert Path(kerykeion.__file__).resolve().is_relative_to(Path(sys.argv[1]))",
                 str(source)),
                cwd=output, env=env, check=True,
            )
    except (Exception, KeyboardInterrupt):
        rmtree(output)
        raise
    return executable


def main() -> None:
    """Set up one isolated oracle and print the paths used by compatibility checks."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", choices=PINS, required=True)
    parser.add_argument("--repository", type=Path, default=ROOT.parent / "kerykeion")
    parser.add_argument("--out", type=Path, help="New output directory (default: target/oracle/VERSION)")
    parser.add_argument("--python", default=sys.executable, help="Interpreter selector for uv venv")
    args = parser.parse_args()
    output = (args.out or ROOT / "target" / "oracle" / args.version).resolve()
    executable = install(args.version, args.repository.resolve(), output, args.python)
    print(f"Oracle: {args.version} ({PINS[args.version]})")
    print(f"KERYKEION_SOURCE_ROOT={shlex.quote(str(output / 'source'))}")
    print(f"KERYKEION_SOURCE_PYTHON={shlex.quote(str(executable))}")


if __name__ == "__main__":
    main()
