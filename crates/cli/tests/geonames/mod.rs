//! Real loopback HTTP for invocation-owned native GeoNames command tests.
pub(super) mod stack;

use kerykeion_cli::invocation_services::{CommandEnvironment, CommandServices};
use kerykeion_core::subjects::location::HttpGeonamesTransport;
use std::{
    io::{BufRead, BufReader, Write},
    net::{SocketAddr, TcpListener},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

struct Environment(PathBuf);
impl CommandEnvironment for Environment {
    fn var_os(&self, name: &str) -> Option<std::ffi::OsString> {
        match name {
            "HOME" | "XDG_CONFIG_HOME" => Some(self.0.clone().into_os_string()),
            "KERYKEION_GEONAMES_USERNAME" => Some("owned-offline-user".into()),
            "KERYKEION_GEONAMES_CACHE_NAME" => {
                Some(self.0.join("native-geonames").into_os_string())
            }
            _ => None,
        }
    }
}

pub struct Peer {
    address: SocketAddr,
    transport: Arc<HttpGeonamesTransport>,
    stopped: Arc<AtomicBool>,
    requests: Arc<Mutex<Vec<String>>>,
    thread: Option<JoinHandle<()>>,
}
impl Peer {
    pub fn new(status: u16) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let endpoint = format!("http://{address}");
        let stopped = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (stop, captured) = (stopped.clone(), requests.clone());
        let thread = thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let (mut stream, _) = match listener.accept() {
                    Ok(stream) => stream,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(error) => panic!("loopback accept failed: {error}"),
                };
                // macOS inherits the listener's nonblocking mode on accept.
                // Poll the listener for shutdown, but wait for each request's
                // bytes within the existing bounded read deadline.
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let request = line.clone();
                for _ in 0..100 {
                    line.clear();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                }
                captured.lock().unwrap().push(request.clone());
                let body = if status != 200 {
                    r#"{"status":{"value":18,"message":"fixture refusal"}}"#
                } else if request.contains("/searchJSON?") {
                    r#"{"geonames":[{"name":"Rome","lat":"41.9","lng":"12.5","countryCode":"IT"}]}"#
                } else {
                    r#"{"timezoneId":"Europe/Rome"}"#
                };
                write!(stream, "HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        Self {
            address,
            transport: Arc::new(HttpGeonamesTransport::with_endpoints(
                &format!("{endpoint}/searchJSON"),
                &format!("{endpoint}/timezoneJSON"),
            )),
            stopped,
            requests,
            thread: Some(thread),
        }
    }

    pub fn run(&self, args: &[&str], home: &Path) -> (String, String, i32) {
        let services = Arc::new(CommandServices {
            environment: Some(Arc::new(Environment(home.into()))),
            geonames_transport: Some(self.transport.clone()),
            ..Default::default()
        });
        let result = stack::run(|| {
            kerykeion_cli::run_command_with_services(
                &args.iter().map(|value| (*value).into()).collect::<Vec<_>>(),
                false,
                services,
            )
        });
        (result.stdout, result.stderr, result.code)
    }

    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}
impl Drop for Peer {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        if let Err(failure) = self.thread.take().unwrap().join()
            && !thread::panicking()
        {
            std::panic::resume_unwind(failure);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Peer;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    /// An accepted connection must wait for bytes within the existing timeout.
    /// Exercise real socket readiness without running an astronomical operation.
    #[test]
    fn accepted_connection_waits_for_request_bytes() {
        use std::io::{Read, Write};
        let peer = Peer::new(503);
        let mut client = std::net::TcpStream::connect(peer.address).unwrap();
        client
            .set_read_timeout(Some(std::time::Duration::from_secs(10)))
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        client
            .write_all(b"GET /searchJSON? HTTP/1.1\r\nHost: fixture\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut reply = String::new();
        client.read_to_string(&mut reply).unwrap();
        assert!(reply.starts_with("HTTP/1.1 503 Fixture\r\n"));
        assert_eq!(peer.requests(), ["GET /searchJSON? HTTP/1.1\r\n"]);
    }

    fn failed_server() -> Peer {
        let mut peer = Peer::new(200);
        peer.stopped
            .store(true, std::sync::atomic::Ordering::Relaxed);
        peer.thread.take().unwrap().join().unwrap();
        peer.thread = Some(std::thread::spawn(|| panic!("server fixture failure")));
        peer
    }

    #[test]
    fn server_failure_propagates_without_an_existing_client_failure() {
        let failure = catch_unwind(AssertUnwindSafe(|| drop(failed_server()))).unwrap_err();
        assert_eq!(
            failure.downcast_ref::<&str>(),
            Some(&"server fixture failure")
        );
    }

    #[test]
    fn cleanup_preserves_original_client_failure_when_server_also_panics() {
        let failure = catch_unwind(AssertUnwindSafe(|| {
            let _peer = failed_server();
            panic!("original client fixture failure");
        }))
        .unwrap_err();
        assert_eq!(
            failure.downcast_ref::<&str>(),
            Some(&"original client fixture failure")
        );
    }
}
