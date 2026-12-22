/// One request-local TZif fixture; copied host data is input, not a stored vector.
pub(crate) struct HostIsoPaths {
    root: std::path::PathBuf,
    pub(crate) paths: kerykeion_core::foundation::host_timezone::HostTimezonePaths,
}
impl HostIsoPaths {
    pub(crate) fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "kerykeion-host-iso-api-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let first = root.join("first");
        let second = root.join("second");
        for (directory, key) in [(&first, "Europe/Rome"), (&second, "UTC")] {
            std::fs::create_dir_all(directory.join("Scope")).unwrap();
            std::fs::copy(
                std::path::Path::new("/usr/share/zoneinfo").join(key),
                directory.join("Scope/Zone"),
            )
            .unwrap();
        }
        let paths = kerykeion_core::foundation::host_timezone::HostTimezonePaths {
            directories: vec![first, second],
            package_fallback: None,
            ignored_relative: vec![],
        };
        Self { root, paths }
    }
}
impl Drop for HostIsoPaths {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
