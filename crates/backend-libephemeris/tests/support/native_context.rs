//! Independent public SDK configuration for the explicitly selected test images.

use libephemeris_core::context::{EphemerisContext, NetworkPolicy, ProviderMode, Tier};
use libephemeris_core::leb::{LEB2_GROUPS, LebFile, LebTier, file_tier};
use std::path::{Path, PathBuf};

/// Locate explicit test assets without treating a discovery label as a filename.
/// The optional file override also selects its companion directory.
pub fn leb_directory() -> PathBuf {
    if let Some(path) = configured_path("KERYKEION_LEB_FILE") {
        return path.parent().expect("LEB file has a parent").to_owned();
    }
    let root = configured_path("LIBEPHEMERIS_DATA_DIR").unwrap_or_else(|| {
        configured_path("HOME")
            .expect("real LEB tests require HOME or an explicit data directory")
            .join(".libephemeris")
    });
    root.join("leb")
}

/// Select the physical core image needed by bound-image tests, not a Runtime.
pub fn core_file() -> PathBuf {
    let path = configured_path("KERYKEION_LEB_FILE")
        .unwrap_or_else(|| leb_directory().join("base_core.leb2"));
    admit_image(&path);
    path
}

/// Require every live SDK group in native order for the explicitly tested tier.
pub fn group_files(tier: &str) -> Vec<PathBuf> {
    LEB2_GROUPS
        .into_iter()
        .map(|group| {
            let path = leb_directory().join(format!("{tier}_{group}.leb2"));
            admit_image(&path);
            path
        })
        .collect()
}

fn configured_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Fixture admission follows the owner's selected local filenames and exact byte sizes.
/// Hash review remains a separate native metadata property: Compatible images
/// must not be rejected solely because their digest differs from a release hash.
fn admit_image(path: &Path) {
    let expected = match path.file_name().and_then(|name| name.to_str()) {
        Some("base_core.leb2") => 10_232_271,
        Some("base_asteroids.leb2") => 2_147_422,
        Some("base_exotics.leb2") => 28_244_456,
        Some("base_apogee.leb2") => 9_860_592,
        Some("medium_core.leb2") => 37_267_685,
        Some("medium_asteroids.leb2") => 6_476_624,
        Some("medium_exotics.leb2") => 92_325_051,
        Some("medium_apogee.leb2") => 35_890_238,
        _ => panic!("test image must name an admitted Base or Medium asset"),
    };
    let metadata = std::fs::metadata(path).expect("required LEB test image must exist");
    assert!(metadata.is_file(), "LEB test input must be a regular file");
    assert_eq!(metadata.len(), expected, "LEB test image byte size");
}

/// Bind the supplied images in order under sealed LEB, without implicit discovery.
///
/// Infer the same tier as the adapter from the first filename and leave model,
/// observer and sidereal defaults untouched. Missing or corrupt files fail the
/// test; this helper performs no calculations or alternate-provider fallback.
pub fn bound_context(paths: impl IntoIterator<Item = PathBuf>) -> EphemerisContext {
    let mut paths = paths.into_iter();
    let first = paths.next().expect("at least one identified LEB image");
    let mut context = EphemerisContext::new()
        .with_mode(ProviderMode::SealedLeb)
        .with_network_policy(Some(NetworkPolicy::Sealed));
    context = match first
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(file_tier)
    {
        Some(LebTier::Base) => context.with_tier(Tier::Base),
        Some(LebTier::Medium) => context.with_tier(Tier::Medium),
        Some(LebTier::Extended) => context.with_tier(Tier::Extended),
        None => context,
    };
    for path in std::iter::once(first).chain(paths) {
        context.attach_leb_file(LebFile::open(&path).expect("identified LEB image must open"));
    }
    context
}
