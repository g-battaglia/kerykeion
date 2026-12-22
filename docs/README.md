# Kerykeion 7 documentation

Start with the [offline natal chart](../README.md#quick-start) to save an SVG
from birth data. The Python API, Rust library and CLI share the same Core.

## Using Kerykeion

| Task | Guide |
| --- | --- |
| Install a local wheel or build from source | [Installation and verification](install.md) |
| Upgrade a Python application | [Migration from 6.x](migration.md) |
| Calculate subjects, synastry, returns or transits | [Python workflows](../README.md#core-workflows) |
| Draw and customize charts | [Styles and themes](../README.md#chart-styles-and-themes) and [rendering options](../README.md#output-controls) |
| Compare relationship scores | [Discepolo V2 and V1](discepolo-v2.md) |
| Select ephemeris data | [Offline data](migration.md#real-offline-libephemeris-library-paths) and [provenance](../README.md#precision-coverage-and-provenance) |
| Use a shell or script | [CLI guide](../cli/README.md) and [manual](../cli/man/man1/kerykeion.1) |
| Call the library from Rust | [Rust example](../README.md#rust) and [Rust API for Python users](rustdoc-for-python-users.md) |

## Development and verification

- [Contributing](../CONTRIBUTING.md), [local development](../DEVELOPMENT.md)
  and [testing](../TEST.md)
- [Subject calculation flow](subject-calculation-flow.md) and [typed backend contract](backend-contract.md)
- [Native CLI resources](cli-native-resources.md) and [documentation guidelines](documentation-contract.md)
- [Change review](contributing.md), [changelog](../CHANGELOG.md) and [release preparation](release-7.0.0.md)
