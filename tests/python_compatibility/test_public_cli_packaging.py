"""The separate CLI distribution installs the Rust binary without Python code."""

import base64
import csv
import hashlib
import io
import shutil
import sys
import tempfile
import tomllib
import unittest
import zipfile
from pathlib import Path

from scripts.generate_cli_manpage import (
    MANPAGE_PATH,
    collect_commands,
    esc,
    render_manpage,
)
from tools.checks.cli_package_contents import (
    MANIFESTS,
    check_tree,
    cli_legal_sources,
    wheel_errors,
)

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/checks"))
from dependency_licenses import civil_time_dependency_errors


class NativeCliPackaging(unittest.TestCase):
    def _tree(self, root):
        """Copy the admitted manifests and legal payload, without running Cargo."""
        for name in (*MANIFESTS, "cli/pyproject.toml", "cli/LICENSE", "LICENSE",
                     "cli/README.md", "cli/CLI-README.md",
                     "cli/man/man1/kerykeion.1", "crates/cli/src/engine_backend.rs",
                     "src/backend/libephemeris/mod.rs"):
            destination = root / name
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / name, destination)
        for relative, source in cli_legal_sources(ROOT).items():
            original = root / source.relative_to(ROOT)
            original.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, original)
            payload = root / "cli" / relative
            payload.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, payload)

    def test_binary_distribution_preserves_name_version_and_licenses(self):
        project = tomllib.loads((ROOT / "cli/pyproject.toml").read_text())
        library = tomllib.loads((ROOT / "pyproject.toml").read_text())
        self.assertEqual(project["project"]["name"], "kerykeion-cli")
        self.assertEqual(project["project"]["version"], library["project"]["version"])
        self.assertEqual(project["project"]["dependencies"], [])
        self.assertNotIn("scripts", project["project"])
        self.assertEqual(project["build-system"]["build-backend"], "maturin")
        self.assertEqual(project["tool"]["maturin"]["bindings"], "bin")
        self.assertEqual(project["project"]["readme"], "CLI-README.md")
        self.assertEqual((ROOT / "cli/CLI-README.md").read_bytes(), (ROOT / "cli/README.md").read_bytes())
        manifest = (ROOT / "cli" / project["tool"]["maturin"]["manifest-path"]).resolve()
        self.assertEqual(manifest, ROOT / "crates/cli/Cargo.toml")
        self.assertEqual((ROOT / "cli/LICENSE").read_bytes(), (ROOT / "LICENSE").read_bytes())

    def test_beta_filenames_use_each_registrys_version(self):
        """The crate keeps SemVer; both Python distributions must use PEP 440."""
        from tools.release.prepare import release_artifacts

        expected = {
            "cargo/kerykeion-core-7.0.0-beta.2.crate",
            "python-default/kerykeion-7.0.0b2-cp312-abi3-macosx_11_0_arm64.whl",
            "cli-default/kerykeion_cli-7.0.0b2-py3-none-macosx_11_0_arm64.whl",
            "python-sdist/kerykeion-7.0.0b2.tar.gz",
            "cli-sdist/kerykeion_cli-7.0.0b2.tar.gz",
        }
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in expected:
                path = root / name
                path.parent.mkdir()
                path.touch()
            rows = release_artifacts(root, "7.0.0-beta.2", "7.0.0-beta.2")
            self.assertEqual({row["path"] for row in rows}, expected)
            with self.assertRaisesRegex(ValueError, "release filenames in cargo"):
                release_artifacts(root, "7.0.0b2", "7.0.0-beta.2")

    def test_release_artifact_set_rejects_additional_wheels(self):
        from tools.release.prepare import release_artifacts

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            python = "kerykeion-7.0.0-cp312-abi3-macosx_11_0_arm64.whl"
            cli = "kerykeion_cli-7.0.0-py3-none-macosx_11_0_arm64.whl"
            standard = {"python-default/" + python, "cli-default/" + cli,
                        "cargo/kerykeion-core-1.0.0.crate",
                        "python-sdist/kerykeion-7.0.0.tar.gz", "cli-sdist/kerykeion_cli-7.0.0.tar.gz"}
            for name in standard:
                path = root / name
                path.parent.mkdir(exist_ok=True)
                path.write_text(name)
            def artifacts():
                return release_artifacts(root, "1.0.0", "7.0.0")

            rows = artifacts()
            self.assertEqual({row["path"] for row in rows if row["upload_selected"]}, standard)
            self.assertEqual(len(rows), len(standard))
            core = root / "cargo/kerykeion-core-1.0.0.crate"
            with core.open("r+b") as stream:
                stream.truncate(10 * 2**20)
            sizes = {row["path"]: row["bytes"] for row in artifacts()}
            self.assertEqual(sizes["cargo/kerykeion-core-1.0.0.crate"], 10 * 2**20)
            with core.open("r+b") as stream:
                stream.truncate(10 * 2**20 + 1)
            with self.assertRaisesRegex(ValueError, r"kerykeion-core-1\.0\.0\.crate.*crates\.io limit"):
                artifacts()
            core.write_text(core.name)
            (root / "cargo/extra.crate").write_text("unexpected")
            with self.assertRaisesRegex(ValueError, "release filenames in cargo"):
                artifacts()
            (root / "cargo/extra.crate").unlink()
            old = root / "python-native-swiss" / python
            old.parent.mkdir()
            old.write_text("unexpected")
            with self.assertRaisesRegex(ValueError, "unexpected wheel composition"):
                artifacts()

    def test_python_shell_has_no_cli_dependency_or_registration(self):
        crate = tomllib.loads((ROOT / "crates/python/Cargo.toml").read_text())
        self.assertNotIn("kerykeion-cli", crate["dependencies"])
        self.assertNotIn("native-swiss", crate["features"])
        source = (ROOT / "crates/python/src/lib.rs").read_text()
        self.assertNotIn("cli_service", source)
        self.assertFalse(any((ROOT / "cli/kerykeion_cli").rglob("*.py")))

    def test_current_native_dependency_graph_has_no_python_runtime(self):
        self.assertEqual(check_tree(ROOT), [])

    def test_registry_policy_admits_only_core(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self._tree(root)
            for relative, old, new in (
                ("Cargo.toml", 'publish = ["crates-io"]', 'publish = ["unreviewed-registry"]'),
                ("crates/backend-libephemeris/Cargo.toml", 'publish = false', 'publish = true'),
                ("crates/cli/Cargo.toml", 'publish = false', 'publish = ["crates-io"]'),
                ("crates/python/Cargo.toml", 'publish = false', 'publish = ["crates-io"]'),
            ):
                manifest = root / relative
                original = manifest.read_text()
                with self.subTest(manifest=relative):
                    self.assertIn(old, original)
                    manifest.write_text(original.replace(old, new, 1))
                    self.assertIn(
                        f"product version/license/publication settings differ: {relative}",
                        check_tree(root),
                    )
                manifest.write_text(original)

    def test_release_refuses_an_unreleased_git_dependency(self):
        from tools.release.prepare import require_published_dependencies

        row = '[[package]]\nname = "engine"\nversion = "2.1.0"\nsource = "{}"\n'
        workspace = '[[package]]\nname = "local"\nversion = "1.0.0"\n'
        registry = "registry+https://github.com/rust-lang/crates.io-index"
        require_published_dependencies((workspace + row.format(registry)).encode())
        with self.assertRaisesRegex(ValueError, "engine 2.1.0"):
            require_published_dependencies(
                (workspace + row.format("git+https://example.invalid/engine?rev=1#1")).encode())

    def test_source_archive_requires_the_unmanifested_shared_sources(self):
        import io
        import tarfile
        from tools.release.prepare import verify_sdist_sources

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "source"
            files = {"src/lib.rs": b"// core\n",
                     "src/backend/shared/transport.rs": b"// shared owner\n"}
            for name, data in files.items():
                path = source / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)
            archive = root / "package.tar.gz"
            for omitted in (False, True):
                with tarfile.open(archive, "w:gz") as package:
                    for name, data in files.items():
                        if omitted and "backend/shared" in name:
                            continue
                        member = tarfile.TarInfo("package-7.0.0/" + name)
                        member.size = len(data)
                        package.addfile(member, io.BytesIO(data))
                if omitted:
                    with self.assertRaisesRegex(ValueError, "omits src/backend/shared/transport.rs"):
                        verify_sdist_sources(source, archive, "python")
                else:
                    self.assertEqual(verify_sdist_sources(source, archive, "python"), 2)

    def test_source_archive_rejects_changed_metadata_and_missing_runtime_payload(self):
        import tarfile
        from tools.release.prepare import include_sdist_toolchain, verify_sdist_build_inputs

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "source"
            package_readme = '[package]\nreadme="README.md"\n'
            cargo = package_readme + '[workspace]\nmembers=[".", "crates/cli"]\ndefault-members=["."]\n'
            archive_cargo = (package_readme + '[workspace]\nmembers=["."]\n').encode()
            files = {
                "Cargo.toml": cargo.encode(), "Cargo.lock": b"frozen lock",
                "rust-toolchain.toml": b'[toolchain]\nchannel="1.98.1"\n',
                "pyproject.toml": (
                    b'[project]\nname="fixture"\nreadme="python/README.md"\nlicense-files=["LICENSE"]\n'
                    b'dependencies=["numpy>=2"]\nclassifiers=["Programming Language :: Rust"]\n'
                    b'[project.optional-dependencies]\ncli=["kerykeion-cli==7.0.0"]\n'
                    b'[project.urls]\nHomepage="https://example.com/"\n'
                ),
                "README.md": b"Core package description", "python/README.md": b"Python package description",
                "LICENSE": b"license",
                "docs/upstream-NOTICE.txt": b"upstream notice", "src/lib.rs": b"// core\n",
                "assets/resources.bin": b"runtime resource",
                "python/kerykeion/__init__.py": b"# Python facade\n",
                "tools/owned.py": b"# Frozen helper\n",
            }
            for name, data in files.items():
                path = source / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)
            metadata = (
                b"Name: fixture\nLicense-File: LICENSE\nRequires-Dist: numpy>=2\n"
                b"Requires-Dist: kerykeion-cli==7.0.0 ; extra == 'cli'\nProvides-Extra: cli\n"
                b"Classifier: Programming Language :: Rust\nProject-URL: Homepage, https://example.com/\n"
                b"\nPython package description\n"
            )
            expected = {**files, "Cargo.toml": archive_cargo, "PKG-INFO": metadata}
            archive = root / "package.tar.gz"

            def write(contents):
                with tarfile.open(archive, "w:gz") as package:
                    for name, data in contents.items():
                        member = tarfile.TarInfo("package/" + name)
                        member.size = len(data)
                        package.addfile(member, io.BytesIO(data))

            toolchain = source / "rust-toolchain.toml"
            write({name: value for name, value in expected.items() if name != toolchain.name})
            with self.assertRaisesRegex(ValueError, "exactly one rust-toolchain.toml"):
                verify_sdist_build_inputs(source, archive, "python")
            include_sdist_toolchain(archive, toolchain)
            include_sdist_toolchain(archive, toolchain)
            self.assertEqual(verify_sdist_build_inputs(source, archive, "python"), len(expected))
            for name, data, diagnostic in (
                ("Cargo.toml", archive_cargo + b'resolver="2"\n', "root Cargo manifest"),
                ("Cargo.lock", b"changed lock", "changes Cargo.lock"),
                ("rust-toolchain.toml", b'[toolchain]\nchannel="stable"\n', "changes rust-toolchain.toml"),
                ("assets/resources.bin", b"altered asset", "changes assets/resources.bin"),
                ("python/kerykeion/__init__.py", None, "exactly one python/kerykeion/__init__.py"),
                ("README.md", b"altered description", "changes README.md"),
                ("python/README.md", None, "exactly one python/README.md"),
                ("PKG-INFO", b"Name: different\n\nPython package description", "PKG-INFO Name"),
                ("PKG-INFO", metadata.replace(b"Python package description", b"Different description"), "PKG-INFO description"),
                ("PKG-INFO", metadata.replace(b"License-File: LICENSE\n", b""), "PKG-INFO license files"),
                ("PKG-INFO", metadata.replace(b"numpy>=2", b"numpy>=3"), "PKG-INFO Requires-Dist"),
                ("PKG-INFO", metadata.replace(b"Provides-Extra: cli\n", b""), "PKG-INFO Provides-Extra"),
                ("PKG-INFO", metadata.replace(b"Classifier:", b"X-Classifier:"), "PKG-INFO Classifier"),
                ("PKG-INFO", metadata.replace(b"https://example.com/", b"https://example.org/"), "PKG-INFO Project-URL"),
                ("tools/owned.py", b"changed source", "changes tools/owned.py"),
                ("unexpected.py", b"unowned source", "no source input for unexpected.py"),
                ("tools/../owned.py", b"noncanonical path", "invalid or duplicate source archive member"),
            ):
                with self.subTest(name=name):
                    contents = expected.copy()
                    if data is None:
                        del contents[name]
                    else:
                        contents[name] = data
                    write(contents)
                    with self.assertRaisesRegex(ValueError, diagnostic):
                        verify_sdist_build_inputs(source, archive, "python")

    def test_graph_rejects_python_edges_and_python_package_dependency(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self._tree(root)
            self.assertEqual(check_tree(root), [])
            core = root / "Cargo.toml"
            core.write_text(core.read_text().replace("[dependencies]", '[dependencies]\npyo3 = "0.29"'))
            self.assertTrue(any("Python" in error for error in check_tree(root)))
            shutil.copyfile(ROOT / "Cargo.toml", core)
            project = root / "cli/pyproject.toml"
            project.write_text(project.read_text().replace('dependencies = []',
                               'dependencies = ["kerykeion==7.0.0"]'))
            self.assertTrue(any("wheel metadata" in error for error in check_tree(root)))

    def test_workspace_rejects_missing_unexpected_and_duplicate_members(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self._tree(root)
            manifest = root / "Cargo.toml"
            original = manifest.read_text()
            member = '"crates/cli-accelerate-loader"'
            self.assertIn(member, original)
            for replacement in (None, '"crates/unreviewed"', '"crates/cli"'):
                with self.subTest(member=replacement):
                    changed = (original.replace(member + ", ", "", 1)
                               if replacement is None else original.replace(member, replacement, 1))
                    manifest.write_text(changed)
                    self.assertTrue(any("exactly the current five packages" in error
                                        for error in check_tree(root)))

    def test_civil_time_owners_are_production_dependencies(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self._tree(root)
            self.assertEqual(civil_time_dependency_errors(root), [])
            cases = (
                ("Cargo.toml", 'chrono = { version = "0.4", default-features = false, '
                 'features = ["std", "now", "serde"] }', "chrono"),
                ("crates/cli/Cargo.toml", 'chrono = { version = "0.4", default-features = false, '
                 'features = ["std", "now"] }', "chrono"),
                ("Cargo.toml", 'libc = "0.2"', "libc"),
            )
            for relative, declaration, name in cases:
                manifest = root / relative
                original = manifest.read_text()
                self.assertIn(declaration, original)
                for section in (None, "dev-dependencies", "target.'cfg(unix)'.dependencies"):
                    with self.subTest(manifest=relative, moved_to=section):
                        changed = original.replace(declaration, "", 1)
                        if section is not None:
                            header = f"[{section}]"
                            if header in changed:
                                changed = changed.replace(header, header + "\n" + declaration, 1)
                            else:
                                changed += "\n" + header + "\n" + declaration + "\n"
                        manifest.write_text(changed)
                        self.assertIn(f"civil-time production dependency differs: {relative}: {name}",
                                      civil_time_dependency_errors(root))
                manifest.write_text(original)

    def test_civil_time_clock_features_cannot_drift(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self._tree(root)
            manifest = root / "crates/cli/Cargo.toml"
            original = manifest.read_text()
            for expected, replacement in (
                ('default-features = false', 'default-features = true'),
                ('features = ["std", "now"]', 'features = ["std"]'),
            ):
                with self.subTest(changed=expected):
                    self.assertIn(expected, original)
                    manifest.write_text(original.replace(expected, replacement, 1))
                    self.assertIn("civil-time production dependency differs: crates/cli/Cargo.toml: chrono",
                                  civil_time_dependency_errors(root))

    def test_legal_payload_retains_every_original_grant(self):
        for relative, source in cli_legal_sources(ROOT).items():
            with self.subTest(resource=relative):
                self.assertEqual((ROOT / "cli" / relative).read_bytes(), source.read_bytes())

    def test_manual_is_stable_and_covers_every_registry_command(self):
        text = render_manpage()
        self.assertEqual(text, render_manpage())
        self.assertEqual(MANPAGE_PATH.read_text(), text)
        self.assertNotIn("kerykeion_cli", text)
        self.assertNotIn("Pydantic", text)
        for command in collect_commands():
            self.assertIn(".B " + esc("kerykeion " + command + " [flags]"), text)

    def _wheel(self, directory, *, requires="", tag="py3-none-macosx_11_0_arm64",
               python_code=False, executable=True, manual=None, bad_record=False,
               missing_legal=None, changed_legal=False, missing_legal_metadata=False,
               long_description=None, top_level_license=False, windows_binary=False):
        """Build only a synthetic archive to exercise package admission failures."""
        version = tomllib.loads((ROOT / "cli/pyproject.toml").read_text())["project"]["version"]
        info = f"kerykeion_cli-{version}.dist-info"
        command = f"kerykeion_cli-{version}.data/scripts/kerykeion"
        if windows_binary:
            command += ".exe"
        legal = cli_legal_sources(ROOT)
        declarations = "" if missing_legal_metadata else "".join(
            f"License-File: {name}\n" for name in legal)
        description = ((ROOT / "cli/CLI-README.md").read_bytes()
                       if long_description is None else long_description)
        files = {
            f"{info}/METADATA": (f"Name: kerykeion-cli\nVersion: {version}\n{requires}{declarations}"
                                 "Description-Content-Type: text/markdown\n\n").encode() + description,
            f"{info}/WHEEL": f"Wheel-Version: 1.0\nRoot-Is-Purelib: false\nTag: {tag}\n".encode(),
            command: b"MZ synthetic Windows fixture" if windows_binary else b"synthetic native command fixture",
            f"{info}/licenses/LICENSE": (ROOT / "LICENSE").read_bytes(),
            "man/man1/kerykeion.1": (MANPAGE_PATH.read_bytes() if manual is None else manual),
        }
        files.update({f"{info}/licenses/{name}": source.read_bytes()
                      for name, source in legal.items()})
        if top_level_license:
            # A valid-looking grant at wheel root still corrupts a coinstalled
            # distribution that owns site-packages/LICENSE. Keep PEP 639 copies.
            files["LICENSE"] = (ROOT / "LICENSE").read_bytes()
        notice = f"{info}/licenses/licenses/NOTICE"
        if missing_legal:
            del files[f"{info}/licenses/{missing_legal}"]
        if changed_legal:
            files[notice] = b"changed original notice"
        if python_code:
            files["kerykeion_cli/__main__.py"] = b"raise SystemExit(0)\n"
        buffer = io.StringIO()
        writer = csv.writer(buffer, lineterminator="\n")
        for name, data in files.items():
            digest = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=").decode()
            writer.writerow([name, "sha256=" + digest, len(data) + int(bad_record)])
        writer.writerow([f"{info}/RECORD", "", ""])
        files[f"{info}/RECORD"] = buffer.getvalue().encode()
        path = Path(directory) / "native-cli.whl"
        with zipfile.ZipFile(path, "w") as wheel:
            for name, data in files.items():
                member = zipfile.ZipInfo(name)
                member.external_attr = (0o100755 if name == command and executable else 0o100644) << 16
                wheel.writestr(member, data)
        return path

    def test_native_wheel_resources_and_record_are_admitted(self):
        with tempfile.TemporaryDirectory() as directory:
            self.assertEqual(wheel_errors(self._wheel(directory), ROOT), [])

    def test_windows_command_is_selected_by_wheel_tag_not_build_host(self):
        with tempfile.TemporaryDirectory() as directory:
            tag = "py3-none-win_amd64"
            windows = self._wheel(directory, tag=tag, windows_binary=True, executable=False)
            self.assertEqual(wheel_errors(windows, ROOT), [])
            for options in ({"tag": tag}, {"windows_binary": True}):
                with self.subTest(options=options):
                    errors = wheel_errors(self._wheel(directory, **options), ROOT)
                    self.assertTrue(any("missing required command" in error for error in errors))

    def test_wheel_rejects_old_python_architecture_and_invalid_resources(self):
        cases = [
            ({"requires": "Requires-Dist: kerykeion==7.0.0\n"}, "require Python"),
            ({"tag": "py3-none-any"}, "platform tag"),
            ({"python_code": True}, "Python code"),
            ({"executable": False}, "executable permissions"),
            ({"manual": b"obsolete manual"}, "resource differs"),
            ({"bad_record": True}, "RECORD digest/length"),
            ({"missing_legal": "licenses/NOTICE"}, "missing reviewed license/notice"),
            ({"missing_legal": "licenses/NotoSans-OFL.txt"}, "missing reviewed license/notice"),
            ({"changed_legal": True}, "legal resource differs"),
            ({"top_level_license": True}, "distribution-owned license directory"),
            ({"missing_legal_metadata": True}, "declare every reviewed license/notice"),
            ({"long_description": (ROOT / "README.md").read_bytes()}, "long description differs"),
        ]
        with tempfile.TemporaryDirectory() as directory:
            for options, message in cases:
                with self.subTest(options=options):
                    self.assertTrue(any(message in error for error in
                                        wheel_errors(self._wheel(directory, **options), ROOT)))


if __name__ == "__main__":
    unittest.main()
