//! Stack policy shared by in-process CLI integration fixtures.

/// Give integration dispatch the same 64 MiB stack as the CLI unit fixture.
/// Scoped execution retains borrowed arguments, while spawn/join failures
/// propagate as test panics with the existing unit helper's messages.
pub fn run<T: Send>(operation: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn_scoped(scope, operation)
            .expect("test thread spawns")
            .join()
            .expect("test thread runs")
    })
}
