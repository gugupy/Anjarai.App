//! Detects local storage emulators so the app can offer to add them:
//!
//! | Backend    | Default address    | Recognised by                                    |
//! |------------|--------------------|--------------------------------------------------|
//! | Azure Blob | `127.0.0.1:10000`  | `Server: Azurite-Blob/<version>` header          |
//! | S3         | `127.0.0.1:9000`   | S3-style error with an `x-amz-request-id` header |
//! | GCS        | `127.0.0.1:4443`   | `GET /storage/v1/b` returns `storage#buckets`    |
//!
//! Each probe is a tiny blocking HTTP/1.1 request over `std::net` — call
//! [`detect_all`] off the UI thread. Matching on response *content* (not just
//! an open port) means unrelated programs on these ports are ignored.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use super::BackendKind;

/// Azurite's well-known development account. Public and documented by
/// Microsoft — not a secret.
pub const AZURITE_ACCOUNT: &str = "devstoreaccount1";
pub const AZURITE_KEY: &str =
    "Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/K1SZFPTOtr/KBHBeksoGMGw==";

/// Out-of-the-box credentials of known S3 servers (public defaults, not secrets).
const RUSTFS_DEFAULT_KEY: &str = "rustfsadmin";
const MINIO_DEFAULT_KEY: &str = "minioadmin";

pub const AZURITE_PORT: u16 = 10000;
pub const S3_PORT: u16 = 9000;
pub const FAKE_GCS_PORT: u16 = 4443;

fn local(port: u16) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], port))
}

/// A local emulator found by a probe, plus what to pre-fill in the form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detected {
    pub backend: BackendKind,
    /// Product name, e.g. `Azurite`, `RustFS`, `MinIO`, `fake-gcs-server`.
    pub product: String,
    pub version: Option<String>,
    pub addr: SocketAddr,
    /// Form values by OpenDAL option key (may include secret fields).
    pub prefill: Vec<(&'static str, String)>,
    /// Field the cursor should land in after pre-filling.
    pub focus: &'static str,
    /// Buckets/containers the emulator listed (only when it allows that anonymously).
    pub buckets: Vec<String>,
    /// Short extra detail for the banner, e.g. "default keys" or bucket names.
    pub note: Option<String>,
}

impl Detected {
    pub fn title(&self) -> String {
        match &self.version {
            Some(v) => format!("{} v{v}", self.product),
            None => self.product.clone(),
        }
    }
}

/// Probe all known emulators on their default ports, in parallel.
pub fn detect_all(timeout: Duration) -> Vec<Detected> {
    std::thread::scope(|s| {
        let probes = [
            s.spawn(move || probe_azurite(local(AZURITE_PORT), timeout)),
            s.spawn(move || probe_s3(local(S3_PORT), timeout)),
            s.spawn(move || probe_fake_gcs(local(FAKE_GCS_PORT), timeout)),
        ];
        probes
            .into_iter()
            .filter_map(|p| p.join().ok().flatten())
            .collect()
    })
}

pub fn probe_azurite(addr: SocketAddr, timeout: Duration) -> Option<Detected> {
    let resp = http_get(addr, &format!("/{AZURITE_ACCOUNT}?comp=list"), timeout)?;
    let server = resp.header("server")?;
    if !server.starts_with("Azurite") {
        return None;
    }
    Some(Detected {
        backend: BackendKind::Azblob,
        product: "Azurite".into(),
        version: version_after_slash(server),
        addr,
        prefill: vec![
            ("account_name", AZURITE_ACCOUNT.into()),
            ("account_key", AZURITE_KEY.into()),
            ("endpoint", format!("http://{addr}/{AZURITE_ACCOUNT}")),
        ],
        focus: "container",
        buckets: Vec::new(),
        note: None,
    })
}

pub fn probe_s3(addr: SocketAddr, timeout: Duration) -> Option<Detected> {
    let resp = http_get(addr, "/", timeout)?;
    // Any S3 API answers an anonymous ListBuckets with an S3 error document
    // (or a bucket list) and an `x-amz-request-id` header.
    let s3_like = resp.header("x-amz-request-id").is_some()
        && (resp.body.contains("<Error>") || resp.body.contains("ListAllMyBucketsResult"));
    if !s3_like {
        return None;
    }

    let (product, version, key) = if resp
        .header("server")
        .is_some_and(|s| s.to_ascii_lowercase().contains("minio"))
    {
        ("MinIO".to_string(), None, Some(MINIO_DEFAULT_KEY))
    } else if let Some(version) = rustfs_version(addr, timeout) {
        ("RustFS".to_string(), version, Some(RUSTFS_DEFAULT_KEY))
    } else {
        ("S3-compatible server".to_string(), None, None)
    };

    let mut prefill = vec![("endpoint", format!("http://{addr}"))];
    let note = match key {
        Some(k) => {
            prefill.push(("access_key_id", k.to_string()));
            prefill.push(("secret_access_key", k.to_string()));
            "default keys"
        }
        None => "keys required",
    };
    Some(Detected {
        backend: BackendKind::S3,
        product,
        version,
        addr,
        prefill,
        focus: "bucket",
        buckets: Vec::new(),
        note: Some(note.into()),
    })
}

/// RustFS exposes `GET /health` → `{"service":"rustfs-endpoint","version":"…"}`.
/// Returns `Some(version)` if this is RustFS.
fn rustfs_version(addr: SocketAddr, timeout: Duration) -> Option<Option<String>> {
    let resp = http_get(addr, "/health", timeout)?;
    let json: serde_json::Value = serde_json::from_str(resp.json_body()?).ok()?;
    if !json["service"].as_str()?.starts_with("rustfs") {
        return None;
    }
    Some(json["version"].as_str().map(str::to_string))
}

pub fn probe_fake_gcs(addr: SocketAddr, timeout: Duration) -> Option<Detected> {
    let resp = http_get(addr, "/storage/v1/b?project=local", timeout)?;
    if resp.status != 200 {
        return None;
    }
    let json: serde_json::Value = serde_json::from_str(resp.json_body()?).ok()?;
    if json["kind"] != "storage#buckets" {
        return None;
    }
    let buckets: Vec<String> = json["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|b| b["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    let mut prefill = vec![("endpoint", format!("http://{addr}"))];
    if let Some(first) = buckets.first() {
        prefill.push(("bucket", first.clone()));
    }
    let note = if buckets.is_empty() {
        "no buckets yet".to_string()
    } else {
        buckets.join(", ")
    };
    Some(Detected {
        backend: BackendKind::Gcs,
        product: "fake-gcs-server".into(),
        version: None,
        addr,
        prefill,
        focus: "bucket",
        buckets,
        note: Some(note),
    })
}

// ---- minimal HTTP client --------------------------------------------------

struct Response {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl Response {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// The JSON document in the body (also skips chunked-encoding size lines).
    fn json_body(&self) -> Option<&str> {
        let start = self.body.find(['{', '['])?;
        let end = self.body.rfind(['}', ']'])?;
        (start <= end).then(|| &self.body[start..=end])
    }
}

/// `GET path` with `Connection: close`; reads at most 256 KB.
fn http_get(addr: SocketAddr, path: &str, timeout: Duration) -> Option<Response> {
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    stream.set_read_timeout(Some(timeout)).ok()?;
    stream.set_write_timeout(Some(timeout)).ok()?;
    // One write: `write!` on an unbuffered stream would send several small
    // segments, and a server that reads once could see a partial request.
    let request =
        format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nAccept: */*\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).ok()?;

    let mut raw = Vec::new();
    // A read timeout after some data still leaves a usable response.
    let _ = stream.take(256 * 1024).read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text.split_once("\r\n\r\n")?;
    let mut lines = head.lines();
    let status = lines.next()?.split_whitespace().nth(1)?.parse().ok()?;
    let headers = lines
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            Some((k.trim().to_string(), v.trim().to_string()))
        })
        .collect();
    Some(Response {
        status,
        headers,
        body: body.to_string(),
    })
}

fn version_after_slash(server: &str) -> Option<String> {
    server
        .split_once('/')
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Does `endpoint` (a saved connection option) point at `addr`?
/// Treats `localhost` and `127.0.0.1` as the same host.
pub fn endpoint_matches(endpoint: &str, addr: SocketAddr) -> bool {
    let host_port = endpoint
        .trim()
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .split('/')
        .next()
        .unwrap_or_default()
        .replace("localhost", "127.0.0.1");
    host_port == addr.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    /// Build a raw HTTP response with a correct Content-Length.
    fn http(status: &str, headers: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
    }

    /// Serve canned responses on a random local port; each request gets the
    /// response of the first route whose path prefix matches.
    fn fake_server(routes: Vec<(&'static str, String)>) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            for mut s in listener.incoming().flatten() {
                // Read the whole request head before answering; closing with
                // unread input would make the OS reset the connection.
                let mut req = Vec::new();
                let mut buf = [0u8; 512];
                while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => req.extend_from_slice(&buf[..n]),
                    }
                }
                let req = String::from_utf8_lossy(&req);
                let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                let resp = routes
                    .iter()
                    .find(|(prefix, _)| path.starts_with(prefix))
                    .map_or_else(|| http("404 Not Found", "", ""), |(_, r)| r.clone());
                let _ = s.write_all(resp.as_bytes());
            }
        });
        addr
    }

    const T: Duration = Duration::from_secs(2);

    fn value<'a>(d: &'a Detected, key: &str) -> Option<&'a str> {
        d.prefill
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.as_str())
    }

    #[test]
    fn detects_azurite() {
        let addr = fake_server(vec![(
            "/",
            http("403 Forbidden", "Server: Azurite-Blob/3.38.0\r\n", ""),
        )]);
        let d = probe_azurite(addr, T).expect("should detect");
        assert_eq!(d.backend, BackendKind::Azblob);
        assert_eq!(d.title(), "Azurite v3.38.0");
        assert_eq!(
            value(&d, "endpoint"),
            Some(format!("http://{addr}/devstoreaccount1").as_str())
        );
        assert_eq!(d.focus, "container");
    }

    #[test]
    fn detects_rustfs_with_default_keys() {
        let addr = fake_server(vec![
            (
                "/health",
                http(
                    "200 OK",
                    "Content-Type: application/json\r\n",
                    r#"{"service":"rustfs-endpoint","status":"ok","version":"1.0.7"}"#,
                ),
            ),
            (
                "/",
                http(
                    "403 Forbidden",
                    "x-amz-request-id: abc\r\n",
                    "<Error><Code>AccessDenied</Code></Error>",
                ),
            ),
        ]);
        let d = probe_s3(addr, T).expect("should detect");
        assert_eq!(d.backend, BackendKind::S3);
        assert_eq!(d.title(), "RustFS v1.0.7");
        assert_eq!(value(&d, "access_key_id"), Some("rustfsadmin"));
        assert_eq!(
            value(&d, "endpoint"),
            Some(format!("http://{addr}").as_str())
        );
    }

    #[test]
    fn detects_minio_by_server_header() {
        let addr = fake_server(vec![(
            "/",
            http(
                "403 Forbidden",
                "Server: MinIO\r\nx-amz-request-id: abc\r\n",
                "<Error></Error>",
            ),
        )]);
        let d = probe_s3(addr, T).expect("should detect");
        assert_eq!(d.product, "MinIO");
        assert_eq!(value(&d, "secret_access_key"), Some("minioadmin"));
    }

    #[test]
    fn unknown_s3_server_gets_no_keys() {
        let addr = fake_server(vec![(
            "/",
            http(
                "403 Forbidden",
                "x-amz-request-id: abc\r\n",
                "<Error></Error>",
            ),
        )]);
        let d = probe_s3(addr, T).expect("should detect");
        assert_eq!(d.product, "S3-compatible server");
        assert_eq!(value(&d, "access_key_id"), None);
    }

    #[test]
    fn detects_fake_gcs_and_lists_buckets() {
        let addr = fake_server(vec![(
            "/storage/v1/b",
            http(
                "200 OK",
                "Content-Type: application/json\r\n",
                r#"{"kind":"storage#buckets","items":[{"name":"demo"},{"name":"explorer-test"}]}"#,
            ),
        )]);
        let d = probe_fake_gcs(addr, T).expect("should detect");
        assert_eq!(d.backend, BackendKind::Gcs);
        assert_eq!(d.buckets, ["demo", "explorer-test"]);
        assert_eq!(value(&d, "bucket"), Some("demo"));
    }

    #[test]
    fn ignores_other_servers() {
        let addr = fake_server(vec![("/", http("200 OK", "Server: nginx\r\n", "hi"))]);
        assert_eq!(probe_azurite(addr, T), None);
        assert_eq!(probe_s3(addr, T), None);
        assert_eq!(probe_fake_gcs(addr, T), None);
    }

    #[test]
    fn nothing_listening() {
        // Bind then drop to get a port that is (almost certainly) closed.
        let addr = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let t = Duration::from_millis(200);
        assert_eq!(probe_azurite(addr, t), None);
        assert_eq!(probe_s3(addr, t), None);
        assert_eq!(probe_fake_gcs(addr, t), None);
    }

    /// Needs the docker-compose emulators running (`docker compose up -d`).
    #[test]
    #[ignore]
    fn real_local_emulators() {
        let found = detect_all(Duration::from_millis(500));
        for d in &found {
            println!(
                "detected: {} at {} ({:?}) buckets={:?}",
                d.title(),
                d.addr,
                d.backend,
                d.buckets
            );
        }
        assert_eq!(found.len(), 3, "expected Azurite, S3 and fake-gcs");
    }

    #[test]
    fn endpoint_matching() {
        let addr = local(AZURITE_PORT);
        assert!(endpoint_matches(
            "http://127.0.0.1:10000/devstoreaccount1",
            addr
        ));
        assert!(endpoint_matches(
            "http://localhost:10000/devstoreaccount1/",
            addr
        ));
        assert!(!endpoint_matches(
            "http://127.0.0.1:10010/devstoreaccount1",
            addr
        ));
        assert!(!endpoint_matches(
            "https://acct.blob.core.windows.net",
            addr
        ));
    }
}
