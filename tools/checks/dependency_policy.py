"""Reviewed exact dependency/license policy for the Core 1.0.0 and Kerykeion 7.0.0 artifacts.

The original notice catalog remains byte-pinned, including retired dependencies.
The active policy explicitly removes the S1-deleted packages and records the
upstream HTTP source transition. Unknown versions, sources or license expressions
fail instead of inheriting approval from the current lockfile or Cargo metadata.
"""
import hashlib
import json
from pathlib import Path

RECORD = Path(__file__).resolve().parents[2] / "validation/dependencies/locked-rust-7.json"
RETAINED_PACKAGES = json.loads(RECORD.read_text())["packages"]
RETAINED_LOCKED = [(entry["name"], entry["version"]) for entry in RETAINED_PACKAGES]
RETAINED_LICENSES = {(entry["name"], entry["version"]): entry["license"]
                     for entry in RETAINED_PACKAGES}
RETAINED_SOURCES = {(entry["name"], entry["version"]): entry["source"]
                    for entry in RETAINED_PACKAGES}

# Explicit retired tuples, not an intersection with the live graph: any other
# addition/removal still fails. Original notices remain required below.
S1_REMOVED_PACKAGES = frozenset({
    ("blake2", "0.10.6"), ("block-buffer", "0.10.4"),
    ("crypto-common", "0.1.7"), ("digest", "0.10.7"),
    ("fallible-iterator", "0.3.0"), ("fallible-streaming-iterator", "0.1.9"),
    ("foldhash", "0.2.0"), ("foreign-types", "0.3.2"),
    ("foreign-types-shared", "0.1.1"), ("generic-array", "0.14.7"),
    ("hashbrown", "0.16.1"), ("libsqlite3-sys", "0.36.0"),
    ("openssl", "0.10.81"), ("openssl-macros", "0.1.1"),
    ("openssl-sys", "0.9.117"), ("phf", "0.11.3"),
    ("phf_codegen", "0.11.3"), ("phf_generator", "0.11.3"),
    ("phf_shared", "0.11.3"), ("ppv-lite86", "0.2.21"),
    ("rand", "0.8.8"), ("rand_chacha", "0.3.1"), ("rand_core", "0.6.4"),
    ("rsqlite-vfs", "0.1.1"), ("rusqlite", "0.38.0"),
    ("socket2", "0.6.5"), ("sqlite-wasm-rs", "0.5.5"),
    ("thiserror", "2.0.21"), ("thiserror-impl", "2.0.21"),
    ("unicode_names2", "3.1.0"), ("unicode_names2_generator", "3.1.0"),
    ("vcpkg", "0.2.15"), ("version_check", "0.9.5"),
    ("zerocopy", "0.8.63"), ("zerocopy-derive", "0.8.63"),
})
# Native v4 needs the MD5 implementation's existing digest stack again.
LIBEPHEMERIS4_RESTORED = frozenset({
    ("block-buffer", "0.10.4"), ("crypto-common", "0.1.7"),
    ("digest", "0.10.7"), ("generic-array", "0.14.7"),
    ("version_check", "0.9.5"),
})
REGISTRY_SOURCE = "registry+https://github.com/rust-lang/crates.io-index"
# Source commit recorded by the published core's .cargo_vcs_info.json.
# Runtime diagnostics name that commit, while all three crates use the registry.
ENGINE_REVISION = "ba77497023a5aed7a7da2d84e1bb47c142df0de8"
LIBEPHEMERIS_PACKAGES = [
    {"name": "chrono", "version": "0.4.42", "license": "MIT OR Apache-2.0", "source": REGISTRY_SOURCE},
    {"name": "md-5", "version": "0.10.6", "license": "MIT OR Apache-2.0", "source": REGISTRY_SOURCE},
    {"name": "libephemeris-core", "version": "2.1.0", "license": "AGPL-3.0", "source": REGISTRY_SOURCE},
    {"name": "libephemeris-core-data", "version": "1.0.0", "license": "AGPL-3.0", "source": REGISTRY_SOURCE},
    {"name": "libephemeris-harmonics", "version": "1.0.0", "license": "AGPL-3.0", "source": REGISTRY_SOURCE},
    {"name": "bytemuck", "version": "1.25.2", "license": "Zlib OR Apache-2.0 OR MIT", "source": REGISTRY_SOURCE},
    {"name": "safe_arch", "version": "0.7.4", "license": "Zlib OR Apache-2.0 OR MIT", "source": REGISTRY_SOURCE},
    {"name": "wide", "version": "0.7.33", "license": "Zlib OR Apache-2.0 OR MIT", "source": REGISTRY_SOURCE},
]
REPLACED_PACKAGES = frozenset({
    ("serde", "1.0.229"), ("serde_core", "1.0.229"), ("serde_derive", "1.0.229"),
    ("chrono", "0.4.45"), ("libephemeris", "0.1.0"),
    ("swisseph-rs", "0.2.1"), ("rust-swisseph-bindings", "1.0.0"), ("pin-project-lite", "0.2.17")})
HISTORICAL_SWISS_GRANT = {
    "name": "rust-swisseph-bindings", "version": "2.0.1",
    "license": "AGPL-3.0-only", "source": REGISTRY_SOURCE,
}
SUPPORT_PACKAGES = [
    # The 1.0.229 releases were yanked. Retain their original grant inventory.
    {"name": "serde", "version": "1.0.230", "license": "MIT OR Apache-2.0", "source": REGISTRY_SOURCE},
    {"name": "serde_core", "version": "1.0.230", "license": "MIT OR Apache-2.0", "source": REGISTRY_SOURCE},
    {"name": "serde_derive", "version": "1.0.230", "license": "MIT OR Apache-2.0", "source": REGISTRY_SOURCE},
    {"name": "pin-project-lite", "version": "0.2.19", "license": "Apache-2.0 OR MIT", "source": REGISTRY_SOURCE},
    {"name": "pyo3-log", "version": "0.13.4", "license": "Apache-2.0 OR MIT", "source": REGISTRY_SOURCE},
    {"name": "arc-swap", "version": "1.9.3", "license": "MIT OR Apache-2.0", "source": REGISTRY_SOURCE},
]
PACKAGES = [entry for entry in RETAINED_PACKAGES
            if (entry["name"], entry["version"]) not in
            (S1_REMOVED_PACKAGES - LIBEPHEMERIS4_RESTORED) | REPLACED_PACKAGES]
PACKAGES += LIBEPHEMERIS_PACKAGES + SUPPORT_PACKAGES
LOCKED = [(entry["name"], entry["version"]) for entry in PACKAGES]
LICENSES = {(entry["name"], entry["version"]): entry["license"] for entry in PACKAGES}
SOURCES = {(entry["name"], entry["version"]): entry["source"] for entry in PACKAGES}
# The original ureq grants are unchanged; only the consumed implementation moved
# from the deleted local fork to its exact registry release (checked by the packaged asset audit).
SOURCES[("ureq", "2.12.1")] = "registry+https://github.com/rust-lang/crates.io-index"
# The common API transition replaces the retired binding and comparison crate.
APPROVED_COPYLEFT = {
    ("libephemeris-core", "2.1.0"): "AGPL-3.0",
    ("libephemeris-core-data", "1.0.0"): "AGPL-3.0",
    ("libephemeris-harmonics", "1.0.0"): "AGPL-3.0",
}
PERMISSIVE_LICENSES = frozenset({
    "0BSD OR MIT OR Apache-2.0", "MIT OR Apache-2.0", "Apache-2.0 OR MIT", "Apache-2.0",
    "MIT/Apache-2.0", "MIT", "Unicode-3.0", "Unlicense OR MIT", "ISC",
    "Zlib OR Apache-2.0 OR MIT",
    "Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT",
    "MIT OR Zlib OR Apache-2.0", "MIT OR Apache-2.0 OR LGPL-2.1-or-later",
    "Apache-2.0 AND ISC", "Apache-2.0 OR ISC OR MIT", "BSD-3-Clause",
    "Apache-2.0 WITH LLVM-exception", "(MIT OR Apache-2.0) AND Unicode-3.0",
    "CDLA-Permissive-2.0", "Zlib",
    "(MIT OR Apache-2.0) AND Unicode-DFS-2016",
    "BSD-2-Clause OR Apache-2.0 OR MIT",
})


def adapted_license_failures(root, record):
    """Check the finite copied Python-algorithm/data notices without Cargo drift.

    Supplemental entries identify exact dependencies and interpreter metadata
    adapted into native code. Check their grant/source
    declaration and original notice bytes separately from the locked Cargo set;
    this neither changes dependency pins nor certifies legal compliance.
    """
    rows = record.get("adapted_python_algorithms", [])
    expected = {
        ('CPython string hash bootstrap', '3.14.7', 'Python-2.0', 'CPython v3.14.7 commit 823f0323ee6ec1402088b73bce1a38473cac36dc string-hash bootstrap, seed admission and native Unicode storage contract; Python/pyhash.c SHA256 aca23d14c3f4d5407eaacce66edb138167c26a2a89a947b941cd34de73e5680b; Python/bootstrap_hash.c SHA256 9edb0fc9f584f3f4534c58fca3d9a113a1ea00e7801de71c2cc5dad1c8f8cd05; Python/initconfig.c SHA256 c94ef9f01d252b494241e5bd27dcd30d49d33a9ad20b0f322bcc442e06a5e3a1; Python/preconfig.c SHA256 95a55659f2355bf9555b372b06297aa2c1df1b87de28a690c278d71860556674; Objects/unicodeobject.c SHA256 dc0da0c0379a64bf3e6277d53678c5eb8181a409ceec44868150ba47f89d11a3; Include/pyhash.h SHA256 d4f266b6e36fd4364b7945994f9d2046206e8ec660e37e557f7d1d79a9806a94; Lib/test/test_hash.py SHA256 a0e11ef01adbb1a48084a10064b4596cc3c1c6c207b40508bf3a705da6e4d830'): ('assets/licenses/CPython-3.14.7-LICENSE.txt', 'LICENSE', 'b0e25a78cffb43f4d92de8b61ccfa1f1f98ecbc22330b54b5251e7b6ba010231'),
        ('CPython raw Unicode escape decoder', '3.12.13',
         'LicenseRef-CPython-Unicode-String-Permission',
         'CPython v3.12.13 commit 3bb231a6a5dc02b95658877318bf61501a7209e9 Objects/unicodeobject.c _PyUnicode_DecodeRawUnicodeEscapeStateful complete-buffer raw Unicode escape decoding; SHA256 dd21107aaed90e06b85cae80de86f43f09e6c0bcb35b00037344cf96960bd431'): (
            'assets/licenses/CPython-3.12.13-unicode-string-NOTICE.txt',
            'Objects/unicodeobject.c original copyright/license header',
            '4031bb5ab62d449e28b426b312fc086391890cf3a0098f5dee1b148717697ec9',
        ),
        ('CPython Unicode full lowercase', '3.14.7',
         'LicenseRef-CPython-Unicode-String-Permission',
         'CPython v3.14.7 commit 823f0323ee6ec1402088b73bce1a38473cac36dc Objects/unicodeobject.c handle_capital_sigma/lower_ucs4/do_lower; SHA256 dc0da0c0379a64bf3e6277d53678c5eb8181a409ceec44868150ba47f89d11a3; Objects/unicodectype.c _PyUnicode_ToLowerFull SHA256 9d7a35ac40018ad087c5d2d15f8214d5831456947d858e5b5c0cd9d529e4ce61; original Unicode16 mapping declarations recorded separately'): (
            'assets/licenses/CPython-3.12.13-unicode-string-NOTICE.txt',
            'Objects/unicodeobject.c original copyright/license header; byte-identical in CPython v3.12.13 and v3.14.7',
            '4031bb5ab62d449e28b426b312fc086391890cf3a0098f5dee1b148717697ec9',
        ),
        ('CPython Unicode character declarations', '3.14.7', 'Python-2.0', 'CPython v3.14.7 commit 823f0323ee6ec1402088b73bce1a38473cac36dc Unicode character declarations and direct name/decomposition/type/lowercase-count services; Modules/unicodedata.c SHA256 d69558ad96a38932da9e9d596bea8cd91d54d9801e56f2cea77a6ecfccb47a6c; Objects/unicodectype.c SHA256 9d7a35ac40018ad087c5d2d15f8214d5831456947d858e5b5c0cd9d529e4ce61'): ('assets/licenses/CPython-3.14.7-LICENSE.txt', 'LICENSE', 'b0e25a78cffb43f4d92de8b61ccfa1f1f98ecbc22330b54b5251e7b6ba010231'),
        ('Unicode Character Database', '16.0.0', 'Unicode-3.0', 'Unicode Character Database 16.0.0 through CPython v3.14.7 commit 823f0323ee6ec1402088b73bce1a38473cac36dc generated character/type/name declarations; Modules/unicodedata_db.h SHA256 00a5ed9e602bb55e9f080333ac8cbc360352eea9de960eec69efdb0c3d68b110; Modules/unicodename_db.h SHA256 b756b8c66e7b73d4e177fa75e88c466322b158c1cbef276d5a4b5dea865c72b5; Objects/unicodetype_db.h SHA256 14ec556848551d98523554080f2d09f6d0a64c83854f43b92c51e10440af2134; original Unicode License V3 from Doc/license.rst SHA256 cd6f471c0bfdb099efefc25ddff9b3df8bf62e10428987f1f05e6f2f9e35d563'): ('assets/licenses/Unicode-16.0.0-LICENSE.txt', 'CPython v3.14.7 Doc/license.rst Unicode section; original text with two RST indentation spaces removed', 'e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96'),
        ('CPython detector container and alias primitives', '3.14.7', 'Python-2.0', 'CPython v3.14.7 commit 823f0323ee6ec1402088b73bce1a38473cac36dc consumed charset candidate stable nontransitive listsort, builtin-string insertion-set order and immutable encoding aliases; Objects/listobject.c SHA256 9bea0c5d2101a2619f34cab86b4895a1236e4cc19f55ce55694b5e7909bf6127; Objects/setobject.c SHA256 0068114a2f05d377f27a34942401d46eda83ef925e75f295364b9db5727c63be; Lib/encodings/aliases.py SHA256 1ee993f8eb4986999b6501381e53947be9a04443626cb48b4190bcff2e87d3b4'): ('assets/licenses/CPython-3.14.7-LICENSE.txt', 'LICENSE', 'b0e25a78cffb43f4d92de8b61ccfa1f1f98ecbc22330b54b5251e7b6ba010231'),
        ('charset-normalizer', '3.5.2', 'MIT', 'consumed charset-normalizer 3.5.2 default legacy.detect/from_bytes/best character metrics, complete consumed language-coherence/frequency comparison and native default candidate/alias order, all scalar-codec candidate loading, multiblock byte cutting, hash factoring, ranking and fallback services; installed METADATA SHA256 89ce6362bb7be88558f4be99a98f5d1b4da93d19cd0323e5ee0bac05cf883dfb; charset_normalizer/api.py SHA256 55455aa5898f169c803379b698a9fdf808d94002312b238968abb870fc427f81; charset_normalizer/legacy.py SHA256 6e091d12fb9b4c238f94c28ecee10d5c73226ab877e956866d1bd64a522bd4a0; charset_normalizer/models.py SHA256 f8350cead0964f25fc4d477ee0355a6005ce07f7311c686b45a4b66bf38e406b; charset_normalizer/utils.py SHA256 119ec0e7fb286ef4c8c58585b1f5ee56c9f6261c31c33addd3cb20105d05ae71; charset_normalizer/constant.py SHA256 b49d4ea5dbc4598665bc66f651caf81564cc1cca4f21a0e45d9491bd5833771b; charset_normalizer/md.py SHA256 cf596c0498a61f91f8d6fef54e296cba3204b178001deda9371f8a8084c378e3; charset_normalizer/cd.py SHA256 e9d24e66f774aeb1045af931e78900132f6a00ffee22e8963008b9c17f0e66c6'): (
            'assets/licenses/charset-normalizer-3.5.2-LICENSE.txt',
            'charset_normalizer-3.5.2.dist-info/licenses/LICENSE',
            '6d0d41bfe170ac6c7dc248c9a63e254d0fb45a60d50a8257d0af92c6e249b887',
        ),
        ('CPython standard cache primitives', '3.14.7', 'Python-2.0', 'consumed installed CPython 3.14.7 standard cache primitives; Lib/pickle.py SHA256 c9998751cf3b94536b4c2cffd6bb719fa1ee6027bd1bd37235d597c9ecf9f98c; Lib/urllib/parse.py SHA256 484b633b81d024da52649c7ff775c81b338de9f60585c94e5adfe335a27d9509; Lib/email/_parseaddr.py SHA256 ab5eb0af4e62eec9fbbf23db36c35d85ecdae49e1a653604d4af286a7daaab13; Lib/email/utils.py SHA256 1712b710b29fc7c9f22d8ee522be470695c6bf4d580458cfc7e32dcd5cc31c6e; Lib/fnmatch.py SHA256 ce582bc266922e4c682e2a85d72095124430a6bf58716c6f2537103480eae742; Lib/_pydatetime.py SHA256 00e8b7b2a3c8a75f15ac016c8f4f97101394d679cba63a055205358ff3df656b; CPython 3.14.7 commit 823f0323ee6ec1402088b73bce1a38473cac36dc Modules/_datetimemodule.c SHA256 28cf0fa897513c70abd050245048d42f8b3c5acec207e6c53fa679000f4e96d1; Python/pytime.c SHA256 8fff4455b238e8c028e0828973e01804dbdf708e0e7fda6ccaa9e749bfbbaf30; Lib/http/cookiejar.py SHA256 33cdcee4ec52171e50cd079da77923d1d0f6e523cefa39f296a8e1ec1b1acb64; Lib/urllib/request.py SHA256 f3464032de00c1fbc839f4657577065ea6efb30d99e5a86e204b1aefdcb77430'): ('assets/licenses/CPython-3.14.7-LICENSE.txt', 'LICENSE', 'b0e25a78cffb43f4d92de8b61ccfa1f1f98ecbc22330b54b5251e7b6ba010231'),
        ('requests-cache', '1.3.3', 'BSD-2-Clause', 'consumed requests-cache 1.3.3 canonical cache-key, SQLite, model and serializer declarations; installed METADATA SHA256 3d00b27eea1d3f0f923c7b4927a793307e73857b50b4a331572c4c4f79e6238e'): ('assets/licenses/requests-cache-1.3.3-LICENSE', 'requests_cache-1.3.3.dist-info/licenses/LICENSE', '1aedf075663a232d425816b8b6c6c852e7e7976b5f98b968643162ec593d0b69'),
        ('CPython SQLite DB-API exception declarations', '3.12.13', 'Zlib', 'CPython v3.12.13 commit 3bb231a6a5dc02b95658877318bf61501a7209e9 Modules/_sqlite/util.c native DB-API exception declarations; SHA256 49ab3d1ee334dc10feb4225a6f180a5484e860f4c88ed34bbfa551ffb3aa0381'): ('assets/licenses/CPython-3.12.13-sqlite-util-NOTICE.txt', 'Modules/_sqlite/util.c original copyright/license header', 'd2994737b579b0759b1b761e4f22ed61e04440616b5c5ae7672b5fa29b007c72'),
        ("urllib3", "2.8.0", "MIT", "installed Python distribution urllib3-2.8.0"): (
            "assets/licenses/urllib3-2.8.0-LICENSE.txt",
            "urllib3-2.8.0.dist-info/licenses/LICENSE.txt",
            "130e3a64d5fdd5d096a752694634a7d9df284469de86e5732100268041e3d686",
        ),
        ("CPython", "3.12.13", "Python-2.0",
         "consumed CPython3.12.13 standard library registration declarations, builtin single-byte charmap tables, unicode-escape/raw-unicode-escape scalar encoding and HZ incremental encoder behavior; original sources v3.12.13"): (
            "assets/licenses/CPython-3.12.13-LICENSE.txt",
            "lib/python3.12/LICENSE.txt",
            "3b2f81fe21d181c499c59a256c8e1968455d6689d269aa85373bfb6af41da3bf",
        ),
        ('CPython Unicode string padding', '3.12.13', 'LicenseRef-CPython-Unicode-String-Permission', 'CPython v3.12.13 commit 3bb231a6a5dc02b95658877318bf61501a7209e9 Objects/unicodeobject.c space-only rjust/center primitives; SHA256 dd21107aaed90e06b85cae80de86f43f09e6c0bcb35b00037344cf96960bd431'): ('assets/licenses/CPython-3.12.13-unicode-string-NOTICE.txt', 'Objects/unicodeobject.c original copyright/license header', '4031bb5ab62d449e28b426b312fc086391890cf3a0098f5dee1b148717697ec9'),
        ('CPython Unicode strict decoding', '3.12.13',
         'LicenseRef-CPython-Unicode-String-Permission',
         'CPython v3.12.13 commit 3bb231a6a5dc02b95658877318bf61501a7209e9 Objects/unicodeobject.c complete-buffer UTF-16/UTF-32 strict decoding; SHA256 dd21107aaed90e06b85cae80de86f43f09e6c0bcb35b00037344cf96960bd431'): (
            'assets/licenses/CPython-3.12.13-unicode-string-NOTICE.txt',
            'Objects/unicodeobject.c original copyright/license header',
            '4031bb5ab62d449e28b426b312fc086391890cf3a0098f5dee1b148717697ec9',
        ),
        ('CPython UTF-8 signature decoder', '3.12.13', 'Python-2.0',
         'CPython v3.12.13 Lib/encodings/utf_8_sig.py stateless decode; SHA256 1ef3da8d8aa08149e7f274dc64dbfce2155da812e5258ca8e8f832428d3b5c2d'): (
            'assets/licenses/CPython-3.12.13-LICENSE.txt',
            'lib/python3.12/LICENSE.txt',
            '3b2f81fe21d181c499c59a256c8e1968455d6689d269aa85373bfb6af41da3bf',
        ),
        ("Unicode Character Database", "3.2.0/15.0.0",
         "Unicode-DFS-2016 AND LicenseRef-Unicode-UCD-3.2-Terms",
         "Unicode Character Database 3.2.0 and 15.0.0 data through CPython v3.12.13 generated Unicode/type tables; original UCD release notices and Unicode ICU72 grant"): (
            "assets/licenses/Unicode-UCD-3.2.0-15.0.0-NOTICES.txt",
            "UCD15 ReadMe.txt + Unicode ICU ff3514f Unicode grant block + UCD3.2 UCD_Terms original section",
            "4d56b8bdf78b2ca85e120675a0856cc801fdff4167deef7b9c5ba6f39f4868aa",
        ),
        ('CPython TLS error-name declarations', '3.12.13', 'Python-2.0',
         'CPython v3.12.13 commit 3bb231a6a5dc02b95658877318bf61501a7209e9 Modules/_ssl.c and Modules/_ssl_data_31.h'): (
            'assets/licenses/CPython-3.12.13-LICENSE.txt',
            'LICENSE',
            '3b2f81fe21d181c499c59a256c8e1968455d6689d269aa85373bfb6af41da3bf',
        ),
        ('CPython TLS error-name declarations', '3.13.15', 'Python-2.0',
         'CPython v3.13.15 commit 4061bc4c35f7c26f25264666d4ba083b93d2f6f9 Modules/_ssl.c and Modules/_ssl_data_31.h'): (
            'assets/licenses/CPython-3.13.15-LICENSE.txt',
            'LICENSE',
            '78b12c3a81360b357002334f0e70ea0e92eebf7a9b358805c03c48484945f3bb',
        ),
        ('CPython TLS error-name declarations', '3.14.7', 'Python-2.0',
         'CPython v3.14.7 commit 823f0323ee6ec1402088b73bce1a38473cac36dc Modules/_ssl.c and Modules/_ssl_data_35.h'): (
            'assets/licenses/CPython-3.14.7-LICENSE.txt',
            'LICENSE',
            'b0e25a78cffb43f4d92de8b61ccfa1f1f98ecbc22330b54b5251e7b6ba010231',
        ),
        ('OpenSSL TLS error-code declarations', '3.5.7 / 3.6.3', 'Apache-2.0',
         'Immutable OpenSSL 8cf17aaeb4599f8af87fefd810b5b5fee90fe69e / aae016bfd52fcad2bc9657c2c782cfdf73b1ed5f include/openssl numeric metadata; exact per-file hashes in native metadata module'): (
            'assets/licenses/OpenSSL-3.6.4-LICENSE.txt',
            'LICENSE.txt (both immutable versions; byte-identical original grant)',
            '7d5450cb2d142651b8afa315b5f238efc805dad827d91ba367d8516bc9d49e7a',
        ),
    }
    observed = {(r["name"], r["version"], r["declared_license"], r["source"]) for r in rows}
    failures = []
    if observed != set(expected) or len(rows) != len(expected):
        failures.append("adapted Python algorithm license inventory differs")
    for row in rows:
        if not row["standalone_grant_present"] or len(row["files"]) != 1:
            failures.append("missing adapted Python algorithm grant")
        identity = (row["name"], row["version"], row["declared_license"], row["source"])
        notice = expected.get(identity)
        for entry in row["files"]:
            path = root / entry["file"]
            if (notice is None
                    or (entry["file"], entry["upstream_file"], entry["sha256"]) != notice
                    or not path.is_file()
                    or hashlib.sha256(path.read_bytes()).hexdigest() != notice[2]):
                failures.append(f"missing/changed adapted upstream notice: {entry['file']}")
    return failures


def primary_sdk_license_failures(root):
    """Verify current grants and the archived Swiss notices independently of the active lock."""
    path = root / "validation/dependencies/primary-api-license-files.json"
    rows = json.loads(path.read_text())["packages"]
    expected = {(r["name"], r["version"]): r for r in
                LIBEPHEMERIS_PACKAGES + [HISTORICAL_SWISS_GRANT] + SUPPORT_PACKAGES}
    failures = []
    if {(r["name"], r["version"]) for r in rows} != set(expected) or len(rows) != len(expected):
        failures.append("Primary SDK license package set differs")
    for row in rows:
        key = row["name"], row["version"]
        approved = expected.get(key, {})
        if (row["source"] != approved.get("source")
                or row["declared_license"] != approved.get("license")
                or row["standalone_grant_present"] is not True or not row["files"]):
            failures.append(f"unreviewed primary SDK grant/source: {key}")
        required_notices = {
            "libephemeris-core": {"COPYING", "THIRD_PARTY_NOTICES.md"},
            "libephemeris-core-data": {"COPYING", "THIRD_PARTY_NOTICES.md"},
            "libephemeris-harmonics": {"COPYING", "THIRD_PARTY_NOTICES.md"},
            "rust-swisseph-bindings": {
                "LICENSE", "swisseph/LICENSE", "swisseph/LICENSE.TXT", "swisseph/agpl-3.0.txt",
            },
        }.get(row["name"])
        if required_notices is not None and (
            {entry["upstream_file"] for entry in row["files"]} != required_notices
        ):
            failures.append(f"incomplete primary SDK attribution: {key}")
        for entry in row["files"]:
            text = root / entry["file"]
            prefix = f"assets/licenses/rust/{row['name']}-{row['version']}/"
            if (not entry["file"].startswith(prefix) or not text.is_file()
                    or hashlib.sha256(text.read_bytes()).hexdigest() != entry["sha256"]):
                failures.append(f"missing/changed primary SDK notice: {entry['file']}")
    return failures


def license_file_failures():
    """Validate exact upstream notice coverage and the shipped byte identities.

    Check the full retained catalog, declared grants/sources and every copied
    legal file against its stored SHA256. Missing or changed files fail. The
    sole recorded r-efi standalone-text absence retains its stated limit.
    Current LibEphemeris grants and its historical README/source attribution
    are checked independently. The standard-library bundle remains separate;
    this does not certify licensing or close upstream release debt.
    """
    root = RECORD.parents[2]
    record = json.loads((RECORD.parent / "packaged-license-files.json").read_text())
    rows = record["packages"]
    failures = []
    observed = {(r["name"], r["version"]) for r in rows}
    if observed != set(RETAINED_LOCKED) or len(rows) != len(RETAINED_LOCKED):
        failures.append("license-file inventory package set differs")
    missing = {r["name"] for r in rows if not r["standalone_grant_present"]}
    if missing != {"r-efi"}:
        failures.append("unreviewed standalone license absence")
    for row in rows:
        key = (row["name"], row["version"])
        if row["declared_license"] != RETAINED_LICENSES.get(key) or row["source"] != RETAINED_SOURCES.get(key):
            failures.append(f"license source/grant identity differs: {key}")
        if not row["files"]:
            failures.append(f"no declared grant/notice recorded: {key}")
        if key == ("libephemeris", "0.1.0"):
            current_source = (
                "git+https://github.com/g-battaglia/libephemeris-rust?rev="
                "cc8bc784d50dec4f362dc842fe809fceb843d07d"
                "#cc8bc784d50dec4f362dc842fe809fceb843d07d"
            )
            current_files = [
                ("README.md#License",
                 "assets/licenses/rust/libephemeris-0.1.0/README-license-cc8bc784.txt",
                 "7e5e7ed297a7a5791e26e0e84c7cf764ead99b6d9897a95067f557ca31d9aef0"),
                ("COPYING",
                 "assets/licenses/rust/libephemeris-0.1.0/COPYING-cc8bc784.txt",
                 "0d96a4ff68ad6d4b6f1f30f713b18d5184912ba8dd389f86aa7710db079abcb0"),
                ("THIRD_PARTY_NOTICES.md",
                 "assets/licenses/rust/libephemeris-0.1.0/THIRD_PARTY_NOTICES-cc8bc784.md",
                 "6c3a4b80d31c5a6d1578fb95a6d9a6b1b77ffe2419f5e49b40ee9d08d3fb208a"),
            ]
            observed_files = [
                (entry["upstream_file"], entry["file"], entry["sha256"])
                for entry in row["files"]
            ]
            if (row["source"] != current_source
                    or row["declared_license"] != "AGPL-3.0-only"
                    or row["standalone_grant_present"] is not True
                    or observed_files != current_files):
                failures.append("current LibEphemeris attribution differs")
            historical = [{
                "source": (
                    "git+https://github.com/g-battaglia/libephemeris-rust?rev="
                    "673e7e707708ab24feab57ea24a423b66a8c0312"
                    "#673e7e707708ab24feab57ea24a423b66a8c0312"
                ),
                "files": [{
                    "upstream_file": "README.md#License",
                    "file": "assets/licenses/rust/libephemeris-0.1.0/README-license.txt",
                    "sha256": "135db36019c905f737fc43dd6ce6935f78f7408c136f0c7ee6170e2a3c2088b4",
                }],
                "standalone_grant_present": False,
            }, {
                "source": (
                    "git+https://github.com/g-battaglia/libephemeris-rust?rev="
                    "a123e5af7b5a74fa1fc206274251ba4f2f37a2ac"
                    "#a123e5af7b5a74fa1fc206274251ba4f2f37a2ac"
                ),
                "files": [
                    {
                        "upstream_file": "README.md#License",
                        "file": "assets/licenses/rust/libephemeris-0.1.0/README-license-a123e5af.txt",
                        "sha256": "7e5e7ed297a7a5791e26e0e84c7cf764ead99b6d9897a95067f557ca31d9aef0",
                    },
                    {
                        "upstream_file": "COPYING",
                        "file": "assets/licenses/rust/libephemeris-0.1.0/COPYING-a123e5af.txt",
                        "sha256": "0d96a4ff68ad6d4b6f1f30f713b18d5184912ba8dd389f86aa7710db079abcb0",
                    },
                    {
                        "upstream_file": "THIRD_PARTY_NOTICES.md",
                        "file": "assets/licenses/rust/libephemeris-0.1.0/THIRD_PARTY_NOTICES-a123e5af.md",
                        "sha256": "6c3a4b80d31c5a6d1578fb95a6d9a6b1b77ffe2419f5e49b40ee9d08d3fb208a",
                    },
                ],
                "standalone_grant_present": True,
            }]
            if row.get("historical_attribution") != historical:
                failures.append("historical LibEphemeris attribution differs")
            # Check every historical grant even if its record was removed/changed.
            for attribution in historical:
                for entry in attribution["files"]:
                    historical_path = root / entry["file"]
                    if (not historical_path.is_file()
                            or hashlib.sha256(historical_path.read_bytes()).hexdigest()
                            != entry["sha256"]):
                        failures.append(f"missing/changed historical license text: {entry['file']}")
        for entry in row["files"]:
            path = root / entry["file"]
            if (not entry["file"].startswith("assets/licenses/rust/") or not path.is_file()
                    or hashlib.sha256(path.read_bytes()).hexdigest() != entry["sha256"]):
                failures.append(f"missing/changed upstream license text: {entry['file']}")
    standard = record["standard_library"]
    path = root / standard["file"]
    if (standard["file"] != "assets/licenses/RustStandardLibrary-COPYRIGHT.html"
            or not path.is_file() or path.stat().st_size != standard["bytes"]
            or hashlib.sha256(path.read_bytes()).hexdigest() != standard["sha256"]):
        failures.append("missing/changed standard-library copyright bundle")
    failures.extend(adapted_license_failures(root, record))
    failures.extend(primary_sdk_license_failures(root))
    return failures
