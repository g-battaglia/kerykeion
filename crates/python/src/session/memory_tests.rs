//! Checked private-session memory controls, without installing a Python wheel.

/// Whether a selected file stays on disk instead of being copied to memory.
fn reads_by_blocks() -> bool {
    cfg!(unix)
        && std::env::var("LIBEPHEMERIS_LEB_READER").map_or(true, |reader| reader.trim() != "owned")
}

#[test]
fn immutable_release_session_keeps_mapping_mode_across_reopen() {
    let path = std::env::var_os("KERYKEION_LEB_FILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap())
                .join(".libephemeris/leb/base_core.leb2")
        });
    // Deployment-owned release asset: this test never modifies its inode.
    let mut session = LebSession::from_immutable_release(path.clone(), Some(65536)).unwrap();
    let owned = LebSession::new(path, Some(65536)).unwrap();
    assert_eq!(session.memory_usage(), (0, 0, 65536));
    assert_eq!(owned.mapped_file_bytes(), 0);
    let length = session.mapped_file_bytes();
    assert!(length > 0);
    let birth = kerykeion_core::subjects::subject::BirthData {
        name: "Mapped session".into(),
        year: Some(1990),
        month: Some(7),
        day: Some(15),
        hour: Some(10),
        minute: Some(30),
        lng: Some(12.5),
        lat: Some(41.9),
        tz_str: Some("Europe/Rome".into()),
        active_points: Some(vec![
            kerykeion_core::foundation::points::AstrologicalPoint::Sun,
        ]),
        ..Default::default()
    };
    let expected =
        kerykeion_core::subjects::subject::create_subject(&owned.backend, &birth).unwrap();
    for _ in 0..3 {
        assert_eq!(
            kerykeion_core::subjects::subject::create_subject(&session.backend, &birth).unwrap(),
            expected
        );
        session.release_data_cache();
        session.close();
        assert_eq!(session.mapped_file_bytes(), 0);
        session.reopen().unwrap();
        assert_eq!(session.mapped_file_bytes(), length);
        assert_eq!(session.memory_usage(), (0, 0, 65536));
    }
}
use super::*;

#[test]
fn grouped_native_session_keeps_owned_selection_and_per_image_budget() {
    let core = std::env::var_os("KERYKEION_LEB_FILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap())
                .join(".libephemeris/leb/base_core.leb2")
        });
    let directory = core.parent().unwrap().to_owned();
    let mut session = LebSession::from_directory(directory.clone(), "base", Some(0)).unwrap();
    let identity = session.backend.data_identity();
    assert_eq!(
        identity.data_path,
        Some(directory.to_string_lossy().into_owned())
    );
    assert_eq!(session.mapped_file_bytes(), 0);
    assert_eq!(session.memory_usage().0 == 0, reads_by_blocks());
    assert_eq!(session.memory_usage().2, 0);
    session.set_decoded_cache_budget(65536).unwrap();
    assert_eq!(session.memory_usage().2, 4 * 65536);
    session.close();
    assert_eq!(session.memory_usage(), (0, 0, 0));
    session.reopen().unwrap();
    assert_eq!(session.backend.data_identity(), identity);
    assert_eq!(session.memory_usage().2, 4 * 65536);
    assert_eq!(session.mapped_file_bytes(), 0);
}

#[test]
fn discovered_cumulative_native_session_reopens_preserved_setup() {
    // The setup reads the configuration published to Python.
    Python::initialize();
    let core = std::env::var_os("KERYKEION_LEB_FILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap())
                .join(".libephemeris/leb/base_core.leb2")
        });
    let mut session = LebSession::from_setup(
        Some(core.parent().unwrap().to_owned()),
        Some("base".to_owned()),
        None,
        Some(0),
        true,
        "leb",
    )
    .unwrap();
    let identity = session.backend.data_identity();
    session.close();
    assert_eq!(session.memory_usage(), (0, 0, 0));
    session.reopen().unwrap();
    assert_eq!(session.backend.data_identity(), identity);
    assert_eq!(session.memory_usage().2, 0);
    assert_eq!(session.mapped_file_bytes(), 0);
}

#[test]
fn native_session_cache_budget_is_bounded_and_survives_reopen() {
    let path = std::env::var_os("KERYKEION_LEB_FILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap())
                .join(".libephemeris/leb/base_core.leb2")
        });
    let mut session = LebSession::new(path, Some(0)).unwrap();
    assert_eq!(session.memory_usage().0 == 0, reads_by_blocks());
    assert_eq!(session.memory_usage().2, 0);
    assert_eq!(session.retained_chunk_index_bytes(), 0);
    let birth = kerykeion_core::subjects::subject::BirthData {
        name: "Memory test".into(),
        year: Some(1990),
        month: Some(7),
        day: Some(15),
        hour: Some(10),
        minute: Some(30),
        lng: Some(12.5),
        lat: Some(41.9),
        tz_str: Some("Europe/Rome".into()),
        active_points: Some(vec![
            kerykeion_core::foundation::points::AstrologicalPoint::Sun,
        ]),
        ..Default::default()
    };
    kerykeion_core::subjects::subject::create_subject(&session.backend, &birth).unwrap();
    let metadata = session.retained_chunk_index_bytes();
    assert!(metadata > 0);
    assert_eq!(session.memory_usage().1, 0); // coefficient budget zero
    session.set_decoded_cache_budget(65536).unwrap();
    assert_eq!(session.memory_usage().2, 65536);
    session.release_data_cache();
    session.release_data_cache();
    assert_eq!(session.retained_chunk_index_bytes(), metadata);
    session.close();
    assert_eq!(session.memory_usage(), (0, 0, 0));
    assert_eq!(session.retained_chunk_index_bytes(), 0);
    session.reopen().unwrap();
    assert_eq!(session.retained_chunk_index_bytes(), 0);
    assert_eq!(session.memory_usage().2, 65536);
}

#[test]
fn the_borrowed_backend_forwards_the_proof_of_continuous_motion() {
    let core = std::env::var_os("KERYKEION_LEB_FILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap())
                .join(".libephemeris/leb/base_core.leb2")
        });
    let session = LebSession::new(core, None).unwrap();
    let year = [2_451_545.0, 2_451_910.0];
    // Enough requested work to hash the selected file.
    let direct = session.backend.continuous_motion(year, usize::MAX);
    assert!(direct.is_some());
    Python::initialize();
    Python::attach(|py| {
        let owner = Bound::new(py, session).unwrap();
        let borrowed = with_subject_backend(owner.as_any(), |backend| {
            backend.continuous_motion(year, usize::MAX)
        });
        assert_eq!(borrowed, Some(direct));
    });
}
