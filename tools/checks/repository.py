"""Read Cargo's integration-test targets without invoking a build.

Metadata is requested offline and locked from this workspace, including every
workspace member. Explicit targets and Cargo's own automatic-discovery rules
are authoritative; grouped helper files are not treated as separate suites.
Minimal isolated checker overlays may omit Cargo manifests entirely.
"""

import json
from pathlib import Path
import subprocess


def integration_suites(root):
    """Return integration-suite paths, retaining declarations for missing files.

    Missing declarations are returned so the caller reports failure, not a
    smaller passing inventory. Cargo/metadata failures propagate; there is no
    silent fallback for an actual workspace. No build or reference engine runs.
    """
    root = Path(root).resolve()
    manifest = root / "Cargo.toml"
    if not manifest.exists():
        # Isolated self-test overlays, not a production-layout fallback.
        return sorted(set(root.rglob("tests/**/*.rs")))
    result = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--locked", "--offline",
         "--format-version", "1", "--manifest-path", str(manifest)],
        capture_output=True, text=True, check=True, timeout=60,
    )
    metadata = json.loads(result.stdout)
    members = set(metadata["workspace_members"])
    return sorted({Path(target["src_path"])
                   for package in metadata["packages"] if package["id"] in members
                   for target in package["targets"] if "test" in target["kind"]})
