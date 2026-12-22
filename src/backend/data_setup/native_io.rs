//! Native filesystem and bounded HTTP services for the shared setup workflow.
use super::{FETCH_TIMEOUT_SECS, SetupFailure, SetupIo};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

/// Filesystem/HTTP setup service with a caller-selected transcript writer.
/// Network transfers use a 30-second timeout and replace destinations only
/// after a complete transfer. Failed `.part` files are cleaned by the workflow.
pub struct NativeSetupIo<W> {
    output: W,
    agent: ureq::Agent,
}
impl<W: Write> NativeSetupIo<W> {
    /// Create one request-local service; no filesystem or network IO occurs.
    pub fn new(output: W) -> Self {
        Self {
            output,
            agent: ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(FETCH_TIMEOUT_SECS))
                .build(),
        }
    }
    /// Recover the supplied writer and any original error state it retains.
    pub fn into_output(self) -> W {
        self.output
    }
}
fn partial(dest: &Path) -> PathBuf {
    let mut path = dest.as_os_str().to_os_string();
    path.push(".part");
    PathBuf::from(path)
}
impl<W: Write> SetupIo for NativeSetupIo<W> {
    fn create_dir_all(&mut self, dir: &Path) -> Result<(), String> {
        fs::create_dir_all(dir).map_err(|e| e.to_string())
    }
    fn file_nonempty(&self, path: &Path) -> bool {
        fs::metadata(path).is_ok_and(|m| m.len() > 0)
    }
    fn file_nonempty_checked(&self, path: &Path) -> Result<bool, SetupFailure> {
        match fs::metadata(path) {
            Ok(m) => Ok(m.len() > 0),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(SetupFailure::Service(e.to_string())),
        }
    }
    fn write_atomic(&mut self, dest: &Path, data: &[u8]) -> Result<(), String> {
        fs::write(partial(dest), data)
            .and_then(|()| fs::rename(partial(dest), dest))
            .map_err(|e| e.to_string())
    }
    fn fetch(&self, url: &str) -> Result<Vec<u8>, String> {
        let mut reader = self
            .agent
            .get(url)
            .call()
            .map_err(|e| e.to_string())?
            .into_reader();
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        Ok(bytes)
    }
    fn transfer_checked(&mut self, url: &str, dest: &Path) -> Result<usize, SetupFailure> {
        let response = self
            .agent
            .get(url)
            .call()
            .map_err(|e| SetupFailure::Download(e.to_string()))?;
        let mut reader = response.into_reader();
        let mut output =
            fs::File::create(partial(dest)).map_err(|e| SetupFailure::Download(e.to_string()))?;
        let count = io::copy(&mut reader, &mut output)
            .map_err(|e| SetupFailure::Download(e.to_string()))?;
        output
            .flush()
            .map_err(|e| SetupFailure::Download(e.to_string()))?;
        drop(output);
        drop(reader);
        fs::rename(partial(dest), dest).map_err(|e| SetupFailure::Download(e.to_string()))?;
        usize::try_from(count)
            .map_err(|_| SetupFailure::Download("downloaded file exceeds addressable size".into()))
    }
    fn emit(&mut self, line: &str) {
        let _ = self.emit_checked(line);
    }
    fn emit_checked(&mut self, line: &str) -> Result<(), SetupFailure> {
        writeln!(self.output, "{line}").map_err(|e| SetupFailure::Service(e.to_string()))
    }
    fn emit_progress_checked(&mut self, text: &str) -> Result<(), SetupFailure> {
        self.output
            .write_all(text.as_bytes())
            .and_then(|()| self.output.flush())
            .map_err(|e| SetupFailure::Service(e.to_string()))
    }
    fn downloaded_size(&self, dest: &Path, _transferred: usize) -> Result<u64, SetupFailure> {
        fs::metadata(dest)
            .map(|m| m.len())
            .map_err(|e| SetupFailure::Service(e.to_string()))
    }
    fn cleanup_failed(&mut self, dest: &Path) -> Result<(), SetupFailure> {
        match fs::remove_file(partial(dest)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(SetupFailure::Service(e.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        net::TcpListener,
        sync::atomic::{AtomicU64, Ordering},
        thread,
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Directory(PathBuf);
    impl Directory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "setup-io-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn server(response: &'static [u8]) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/fixture", listener.local_addr().unwrap());
        let worker = thread::spawn(move || {
            let (mut peer, _) = listener.accept().unwrap();
            peer.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut request = [0u8; 4096];
            let count = peer.read(&mut request).unwrap();
            assert!(count > 0);
            peer.write_all(response).unwrap();
        });
        (url, worker)
    }
    #[test]
    fn streamed_transfer_replaces_only_complete_destination() {
        let dir = Directory::new();
        let dest = dir.0.join("fixture.bin");
        fs::write(&dest, b"old").unwrap();
        let (url, worker) =
            server(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\nConnection: close\r\n\r\nsetup-io!");
        let mut io = NativeSetupIo::new(Vec::new());
        assert_eq!(io.transfer_checked(&url, &dest).unwrap(), 9);
        worker.join().unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"setup-io!");
        assert!(!partial(&dest).exists());
        assert!(io.file_nonempty_checked(&dest).unwrap());
        assert_eq!(io.downloaded_size(&dest, 0).unwrap(), 9);
    }
    #[test]
    fn failed_transfer_cleanup_keeps_existing_destination() {
        let dir = Directory::new();
        let dest = dir.0.join("fixture.bin");
        fs::write(&dest, b"old").unwrap();
        fs::write(partial(&dest), b"stale").unwrap();
        let (url, worker) =
            server(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let mut io = NativeSetupIo::new(Vec::new());
        assert!(matches!(
            io.transfer_checked(&url, &dest),
            Err(SetupFailure::Download(_))
        ));
        worker.join().unwrap();
        io.cleanup_failed(&dest).unwrap();
        assert!(!partial(&dest).exists());
        assert_eq!(fs::read(&dest).unwrap(), b"old");
    }
}
