//! Verify real process discovery without changing the parent test environment.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use kerykeion_backend_libephemeris::discovery::{LEB_CONFIG_ENV, LEB_DATA_DIR_ENV};
use kerykeion_backend_libephemeris::{
    LEB_MODE_ENV, LebDiscoveryEnv, LebDiscoveryOptions, LebValidationPolicy, LibEphemerisBackend,
    POSITION_FORMAT_METADATA,
};
use kerykeion_core::backend::diagnostics::LebInventoryService;
use kerykeion_core::foundation::error::KerykeionError;
use libephemeris_core::constants::{FLG_RADIANS, FLG_XYZ};
use libephemeris_core::context::TIER_ENV_VAR;
use libephemeris_core::leb::LEB2_GROUPS;
use sha2::{Digest, Sha256};

const CHILD: &str = "KERYKEION_DISCOVERY_CONTRACT_CHILD";
const DISCOVERY_TEST: &str = "process_discovery_uses_environment_root_and_checks_manifest";

fn assert_base_selection(backend: LibEphemerisBackend, paths: &[PathBuf]) {
    assert_eq!(backend.precision_tier().unwrap(), "base");
    let inventory = backend.leb_inventory().unwrap();
    assert!(inventory.is_ready(), "{inventory:?}");
    assert_eq!(
        inventory.files,
        paths
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
    );
}

fn expect_strict_digest_failure(result: Result<LibEphemerisBackend, KerykeionError>, path: &Path) {
    let Err(KerykeionError::BackendFailure(message)) = result else {
        panic!("discovery must reject a modified digest");
    };
    assert!(
        message.starts_with(&format!(
            "LEB manifest digest mismatch for {}:",
            path.display()
        )),
        "{message}"
    );
}

#[test]
fn process_discovery_uses_environment_root_and_checks_manifest() {
    match std::env::var(CHILD).as_deref() {
        Ok("valid") => {
            let root = PathBuf::from(std::env::var_os(LEB_DATA_DIR_ENV).unwrap());
            let paths: Vec<_> = LEB2_GROUPS
                .map(|group| root.join("leb").join(format!("base_{group}.leb2")))
                .into();
            let options = LebDiscoveryOptions::default();
            assert_base_selection(
                LibEphemerisBackend::with_discovered_setup(options.clone()).unwrap(),
                &paths,
            );
            assert_base_selection(
                LibEphemerisBackend::with_discovered_cumulative_setup(options.clone()).unwrap(),
                &paths,
            );

            let mut identities = BTreeMap::new();
            for path in &paths {
                let bytes = fs::read(path).unwrap();
                let digest = Sha256::digest(bytes)
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>();
                identities.insert(path.clone(), digest);
            }
            let policy = LebValidationPolicy::StrictManifest(identities.clone());
            assert_base_selection(
                LibEphemerisBackend::with_discovered_setup_with_validation(
                    options.clone(),
                    policy.clone(),
                )
                .unwrap(),
                &paths,
            );
            assert_base_selection(
                LibEphemerisBackend::with_discovered_cumulative_setup_with_validation(
                    options.clone(),
                    policy,
                )
                .unwrap(),
                &paths,
            );

            let first = &paths[0];
            identities.insert(first.clone(), "0".repeat(64));
            let mismatch = LebValidationPolicy::StrictManifest(identities);
            expect_strict_digest_failure(
                LibEphemerisBackend::with_discovered_setup_with_validation(
                    options.clone(),
                    mismatch.clone(),
                ),
                first,
            );
            expect_strict_digest_failure(
                LibEphemerisBackend::with_discovered_cumulative_setup_with_validation(
                    options, mismatch,
                ),
                first,
            );
        }
        Ok("invalid") => {
            let options = LebDiscoveryOptions::default();
            for result in [
                LibEphemerisBackend::with_discovered_setup(options.clone()),
                LibEphemerisBackend::with_discovered_cumulative_setup(options),
            ] {
                let Err(KerykeionError::InvalidConfiguration(message)) = result else {
                    panic!("invalid calculation mode must be rejected before reading TOML");
                };
                assert!(message.contains("invalid_contract_mode"), "{message}");
            }
        }
        _ => {
            let owner = PathBuf::from(std::env::var_os("HOME").unwrap()).join(".libephemeris");
            assert!(
                owner.join("leb/base_core.leb2").is_file(),
                "existing Base groups required"
            );
            let scratch = std::env::temp_dir().join(format!(
                "kerykeion-discovery-contract-{}",
                std::process::id()
            ));
            fs::create_dir(&scratch).unwrap();
            let toml = scratch.join("precision.toml");
            fs::write(&toml, "precision = 'extended'\n").unwrap();
            for (case, mode, config) in [
                ("valid", "leb", toml),
                (
                    "invalid",
                    "invalid_contract_mode",
                    scratch.join("missing.toml"),
                ),
            ] {
                let child = Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", DISCOVERY_TEST, "--nocapture"])
                    .env(CHILD, case)
                    .env("HOME", &scratch)
                    .env(LEB_DATA_DIR_ENV, &owner)
                    .env(TIER_ENV_VAR, " bAsE ")
                    .env(LEB_MODE_ENV, mode)
                    .env(LEB_CONFIG_ENV, config)
                    .output()
                    .unwrap();
                if !child.status.success() {
                    fs::remove_dir_all(&scratch).unwrap();
                    panic!(
                        "discovery child {case} failed\n{}\n{}",
                        String::from_utf8_lossy(&child.stdout),
                        String::from_utf8_lossy(&child.stderr)
                    );
                }
                assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
            }
            fs::remove_dir_all(scratch).unwrap();
        }
    }
}

#[test]
fn normalize_setup_data_root_trims_and_resolves_relative_components() {
    let mut env = LebDiscoveryEnv {
        data_dir: Some(" fixtures/../local/./data ".into()),
        ..LebDiscoveryEnv::default()
    };
    env.normalize_setup_data_root().unwrap();
    let expected = std::env::current_dir().unwrap().join("local/data");
    assert_eq!(env.data_dir.as_deref(), expected.to_str());
    for value in [Some("   ".into()), None] {
        env.data_dir = value;
        env.normalize_setup_data_root().unwrap();
        assert_eq!(env.data_dir, None);
    }
}

#[test]
fn position_format_exports_use_sdk_names_and_masks_in_order() {
    assert_eq!(
        POSITION_FORMAT_METADATA,
        [("FLG_XYZ", FLG_XYZ), ("FLG_RADIANS", FLG_RADIANS)]
    );
}
