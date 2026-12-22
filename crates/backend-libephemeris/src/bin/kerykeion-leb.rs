//! Backend-isolated fixed-input subject/SVG diagnostic, not the full CLI.
//! Example: `kerykeion-leb natal --json --data /data/base_core.leb2`.
//! `--grouped --data DIR` explicitly binds all Base groups; ordinary use binds
//! only the selected file. Owned snapshots are the default. `--immutable-release`
//! explicitly admits mmap: no writes/truncation of selected inodes while mapped.
//! No Python runtime dependencies.
// Application-only immutable release admission; the numerical adapter denies unsafe.
#![allow(unsafe_code)]
mod product {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tools/benchmarks/product.rs"
    ));
}
use kerykeion_backend_libephemeris::{
    BACKEND_ID, LebSourceSelection, LebValidationPolicy, LibEphemerisBackend,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (immutable_release, args) = admission_args(std::env::args().skip(1));
    product::run_with_args(
        BACKEND_ID,
        args,
        |path, grouped, cache_bytes| {
            let mut backend = if !immutable_release {
                if grouped {
                    LibEphemerisBackend::with_leb_directory(
                        path.ok_or("--grouped needs --data DIR")?,
                        "base",
                    )?
                } else if let Some(path) = path {
                    LibEphemerisBackend::with_leb_file(path)?
                } else {
                    LibEphemerisBackend::with_default_leb_file()?
                }
            } else {
                // SAFETY: --immutable-release explicitly asserts host-managed
                // immutable inodes until the process and all readers exit.
                // This diagnostic never writes or truncates the supplied files.
                unsafe {
                    if grouped {
                        LibEphemerisBackend::with_immutable_release(
                            LebSourceSelection::Directory {
                                directory: path.ok_or("--grouped needs --data DIR")?,
                                tier: "base".into(),
                            },
                            LebValidationPolicy::Compatible,
                        )?
                    } else if let Some(path) = path {
                        LibEphemerisBackend::with_immutable_release(
                            LebSourceSelection::File(path),
                            LebValidationPolicy::Compatible,
                        )?
                    } else {
                        LibEphemerisBackend::with_default_immutable_release()?
                    }
                }
            };
            if let Some(bytes) = cache_bytes {
                backend.set_decoded_cache_budget(bytes)?;
            }
            Ok(backend)
        },
        |backend| {
            let (images, resident, limit) = backend.memory_usage();
            serde_json::json!({"image_bytes":images,"resident_decoded_bytes":resident,"decoded_byte_limit":limit,"cache_stats":backend.decoded_cache_stats(),"chunk_index_bytes":backend.retained_chunk_index_bytes(),"mapped_file_bytes":backend.mapped_file_bytes()})
        },
    )
}

/// Consume only an explicit storage switch, never an option's pathname/value.
fn admission_args(args: impl IntoIterator<Item = String>) -> (bool, Vec<String>) {
    let mut immutable = false;
    let mut forwarded = Vec::new();
    let mut value = false;
    for arg in args {
        if !value && arg == "--immutable-release" {
            immutable = true;
        } else {
            value = !value && matches!(arg.as_str(), "--data" | "--cache-bytes" | "--iterations");
            forwarded.push(arg);
        }
    }
    (immutable, forwarded)
}

#[cfg(test)]
mod tests {
    use super::admission_args;

    #[test]
    fn mapping_requires_explicit_admission_not_an_option_value() {
        for args in [
            vec!["natal"],
            vec!["natal", "--data", "--immutable-release"],
        ] {
            let args: Vec<String> = args.into_iter().map(String::from).collect();
            assert_eq!(admission_args(args.clone()), (false, args));
        }
        assert_eq!(
            admission_args(["natal", "--immutable-release", "--json"].map(String::from)),
            (true, vec!["natal".into(), "--json".into()]),
        );
    }
}
