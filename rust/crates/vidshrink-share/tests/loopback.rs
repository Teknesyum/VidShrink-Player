use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    mpsc,
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use vidshrink_core::share_targets::{ShareTarget, ShareTargetTable};
use vidshrink_share::transport::{Cancel, HttpTransport, Request, Response, Transport};
use vidshrink_share::{ErrorKind, Failure, Provider, Step};

const VISITOR: &str = "fixture-private-visitor";
const SIGNATURE: &str = "fixture-private-signature";
const OWNER: &str = "fixture-private-owner";
const FIRST: &[u8] = b"synthetic video bytes";

struct Input(PathBuf);
impl Input {
    fn new(bytes: u64) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let base =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../.calisma/codex-yukleme");
        let folder = base.join(format!(
            "rust-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&base).unwrap();
        fs::create_dir(&folder).unwrap();
        let path = folder.join("demo name.mp4");
        let mut file = File::create(&path).unwrap();
        if bytes == FIRST.len() as u64 {
            file.write_all(FIRST).unwrap();
        } else {
            file.set_len(bytes).unwrap();
        }
        Self(path)
    }

    fn tiny() -> Self {
        Self::new(FIRST.len() as u64)
    }
}
impl Drop for Input {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
        let _ = fs::remove_dir(self.0.parent().unwrap());
    }
}

struct Wire {
    line: String,
    headers: BTreeMap<String, String>,
}
impl Wire {
    fn read(stream: &mut BufReader<TcpStream>) -> Self {
        let mut line = String::new();
        assert_ne!(stream.read_line(&mut line).unwrap(), 0);
        let mut headers = BTreeMap::new();
        loop {
            let mut header = String::new();
            assert_ne!(stream.read_line(&mut header).unwrap(), 0);
            let header = header.trim_end();
            if header.is_empty() {
                break;
            }
            let (key, value) = header.split_once(':').unwrap();
            headers.insert(key.to_ascii_lowercase(), value.trim().into());
        }
        Self {
            line: line.trim_end().into(),
            headers,
        }
    }

    fn length(&self) -> usize {
        self.headers
            .get("content-length")
            .map_or(0, |s| s.parse().unwrap())
    }

    fn body(&self, stream: &mut BufReader<TcpStream>) -> Vec<u8> {
        assert!(!self.headers.contains_key("transfer-encoding"));
        let mut data = vec![0; self.length()];
        stream.read_exact(&mut data).unwrap();
        data
    }

    fn assert_route(&self, expected: &str) {
        assert_eq!(
            self.line.split_once(" HTTP/").map(|(route, _)| route),
            Some(expected)
        );
    }
}

struct Fake {
    url: String,
    task: JoinHandle<()>,
}
impl Fake {
    fn run(
        count: usize,
        mut handle: impl FnMut(usize, &str, Wire, &mut BufReader<TcpStream>) + Send + 'static,
    ) -> Self {
        let listen = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listen.set_nonblocking(true).unwrap();
        let address = format!("http://{}", listen.local_addr().unwrap());
        let url = address.clone();
        let task = thread::spawn(move || {
            for index in 0..count {
                let start = Instant::now();
                let (socket, _) = loop {
                    match listen.accept() {
                        Ok(accepted) => break accepted,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(
                                start.elapsed() < Duration::from_secs(5),
                                "no request {index}"
                            );
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(e) => panic!("{e}"),
                    }
                };
                socket.set_nonblocking(false).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(4)))
                    .unwrap();
                socket
                    .set_write_timeout(Some(Duration::from_secs(4)))
                    .unwrap();
                let mut stream = BufReader::new(socket);
                let req = Wire::read(&mut stream);
                handle(index, &address, req, &mut stream);
            }
        });
        Self { url, task }
    }

    fn finish(self) {
        self.task.join().unwrap();
    }
}

fn response(stream: &mut BufReader<TcpStream>, status: u16, headers: &str, body: &str) {
    write!(stream.get_mut(), "HTTP/1.1 {status} Response\r\nConnection: close\r\nContent-Length: {}\r\n{headers}\r\n{body}", body.len()).unwrap();
    stream.get_mut().flush().unwrap();
}

fn target(url: &str, multipart: bool) -> ShareTarget {
    let (id, hours, max, delete) = if multipart {
        ("uguu.se", Some(3), 64 << 20, false)
    } else {
        ("storage.to", None, 128 << 20, true)
    };
    ShareTarget {
        id: id.into(),
        display_name: id.into(),
        max_bytes: max,
        can_delete: delete,
        retention_days: vec![1, 2, 7],
        default_retention_days: Some(1),
        fixed_retention_hours: hours,
        endpoints: [
            ("upload", "/upload"),
            ("init", "/init"),
            ("confirm", "/confirm"),
            ("delete", "/delete/{id}"),
        ]
        .into_iter()
        .map(|(key, path)| (key.into(), format!("{url}{path}")))
        .collect(),
        ..Default::default()
    }
}

#[test]
fn presigned_init_put_confirm_silme_ve_saglik() {
    let server = Fake::run(5, |n, url, request, stream| {
        let body = request.body(stream);
        assert!(request.headers["user-agent"].starts_with("VidShrink/0.0.3 "));
        match n {
            0 => {
                request.assert_route("HEAD /init");
                assert!(body.is_empty());
                assert!(!request.headers.contains_key("x-visitor-token"));
                response(stream, 404, "", "");
            }
            1 => {
                request.assert_route("POST /init");
                assert_eq!(request.headers["x-visitor-token"], VISITOR);
                assert_eq!(
                    serde_json::from_slice::<Value>(&body).unwrap(),
                    json!({
                        "filename":"demo name.mp4","size":FIRST.len(),"content_type":"video/mp4","expiry_days":7
                    })
                );
                let text = json!({"upload_url":format!("{url}/signed?sig={SIGNATURE}"),"r2_key":"storage-key"});
                response(stream, 200, "", &text.to_string());
            }
            2 => {
                request.assert_route(&format!("PUT /signed?sig={SIGNATURE}"));
                assert_eq!(request.headers["content-type"], "video/mp4");
                assert!(!request.headers.contains_key("x-visitor-token"));
                assert!(!request.headers.contains_key("authorization"));
                assert_eq!(body, FIRST);
                response(stream, 200, "", "");
            }
            3 => {
                request.assert_route("POST /confirm");
                assert_eq!(request.headers["x-visitor-token"], VISITOR);
                assert_eq!(
                    serde_json::from_slice::<Value>(&body).unwrap(),
                    json!({
                        "filename":"demo name.mp4","size":FIRST.len(),"content_type":"video/mp4","expiry_days":7,"r2_key":"storage-key"
                    })
                );
                let text = json!({"file":{"url":format!("{url}/public"),"id":"file/id ?","expires_at":"2027-01-01T12:00:00Z"},
                    "owner_token": OWNER, "cdn_url":format!("{url}/signed?sig={SIGNATURE}")});
                response(stream, 200, "", &text.to_string());
            }
            _ => {
                request.assert_route("DELETE /delete/file%2Fid%20%3F");
                assert_eq!(request.headers["authorization"], format!("Owner {OWNER}"));
                assert_eq!(request.headers["x-visitor-token"], VISITOR);
                response(stream, 204, "", "");
            }
        }
    });
    let target = target(&server.url, false);
    let transport = HttpTransport::loopback(Duration::from_secs(3));
    let provider = Provider::presigned(&target, None, &transport, "0.0.3", Some(VISITOR)).unwrap();
    let cancel = Cancel::default();
    assert!(provider.can_delete());
    provider.check_health(&cancel).unwrap();
    let input = Input::tiny();
    let mut seen = Vec::new();
    let link = provider
        .upload(&input.0, Some(7), Some(&mut |p| seen.push(p)), &cancel)
        .unwrap();
    assert_eq!(link.url, format!("{}/public", server.url));
    assert_eq!(link.owner_token.as_deref(), Some(OWNER));
    assert_eq!(link.expires_at.unwrap().to_string(), "2027-01-01T12:00:00Z");
    assert_eq!(seen.first().unwrap().bytes_sent, 0);
    assert_eq!(seen.last().unwrap().bytes_sent, FIRST.len() as u64);
    assert_eq!(seen.last().unwrap().fraction(), 1.0);
    assert!(seen.windows(2).all(|w| w[0].bytes_sent < w[1].bytes_sent));
    let debug = format!("{link:?}");
    for secret in [OWNER, SIGNATURE, VISITOR] {
        assert!(!debug.contains(secret));
    }
    provider.delete(&link, &cancel).unwrap();
    server.finish();
}

#[test]
fn multipart_dosya_akisi_sabit_omur_ve_silme_destegi_yok() {
    let server = Fake::run(1, |_, url, request, stream| {
        request.assert_route("POST /upload");
        assert_eq!(request.headers["accept"], "text/plain");
        assert!(!request.headers.contains_key("x-visitor-token"));
        let boundary = request.headers["content-type"]
            .strip_prefix("multipart/form-data; boundary=")
            .unwrap();
        let body = String::from_utf8(request.body(stream)).unwrap();
        assert!(body.starts_with(&format!("--{boundary}\r\n")));
        assert!(body.contains("name=\"files[]\"; filename=\"demo name.mp4\""));
        assert!(body.contains("Content-Type: video/mp4\r\n\r\nsynthetic video bytes\r\n"));
        assert!(body.ends_with(&format!("--{boundary}--\r\n")));
        response(
            stream,
            200,
            "",
            &format!("header\n {url}/shared.mp4 \n{url}/unused\n"),
        );
    });
    let target = target(&server.url, true);
    let transport = HttpTransport::loopback(Duration::from_secs(3));
    let provider = Provider::multipart(&target, None, &transport, "0.0.3");
    let input = Input::tiny();
    let mut last = None;
    let cancel = Cancel::default();
    let link = provider
        .upload(&input.0, Some(7), Some(&mut |p| last = Some(p)), &cancel)
        .unwrap();
    assert_eq!(link.file_id, "shared.mp4");
    assert_eq!(
        link.expires_at.unwrap().as_second() - link.shared_at.as_second(),
        3 * 3600
    );
    assert_eq!(last.unwrap().bytes_sent, FIRST.len() as u64);
    assert!(!link.can_delete());
    let error = provider.delete(&link, &cancel).unwrap_err();
    assert_eq!(error.key, "share.error.no-delete-token-hours");
    server.finish();
}

#[test]
fn sunucu_hatalari_adim_ve_bekleme_suresini_tasir() {
    for (status, failure, key, retry) in [
        (
            429,
            Failure::RateLimited,
            "share.error.rate-limited-wait",
            true,
        ),
        (
            503,
            Failure::ServiceError,
            "share.error.unavailable-wait",
            true,
        ),
        (403, Failure::NotAuthorized, "share.error.forbidden", false),
        (
            413,
            Failure::FileTooLarge,
            "share.error.server-too-large",
            false,
        ),
    ] {
        let server = Fake::run(1, move |_, _, request, stream| {
            request.assert_route("POST /init");
            request.body(stream);
            response(stream, status, "Retry-After: 9\r\n", "some response");
        });
        let share = target(&server.url, false);
        let http = HttpTransport::loopback(Duration::from_secs(3));
        let input = Input::tiny();
        let provider = Provider::presigned(&share, None, &http, "0.0.3", Some(VISITOR)).unwrap();
        let error = provider
            .upload(&input.0, None, None, &Cancel::default())
            .unwrap_err();
        assert_eq!(
            (error.failure, error.key, error.step, error.retryable()),
            (failure, key, Step::Init, retry)
        );
        if status != 413 {
            assert_eq!(error.retry_after, Some(Duration::from_secs(9)));
        }
        server.finish();
    }
}

#[test]
fn ham_govde_ve_tasimaci_hatasi_sirlari_tani_metnine_tasimaz() {
    let server = Fake::run(2, |phase, url, request, stream| {
        request.body(stream);
        if phase == 0 {
            let body =
                json!({"upload_url":format!("{url}/private?sig={SIGNATURE}"),"r2_key":"key"});
            response(stream, 200, "", &body.to_string());
        } else {
            request.assert_route(&format!("PUT /private?sig={SIGNATURE}"));
            response(
                stream,
                418,
                "",
                &format!("echo {url}/private?sig={SIGNATURE} {VISITOR} {OWNER}"),
            );
        }
    });
    let share = target(&server.url, false);
    let http = HttpTransport::loopback(Duration::from_secs(3));
    let provider = Provider::presigned(&share, None, &http, "0.0.3", Some(VISITOR)).unwrap();
    let error = provider
        .upload(&Input::tiny().0, None, None, &Cancel::default())
        .unwrap_err();
    assert_eq!(error.key, "share.error.unexpected");
    assert_eq!(error.step, Step::Upload);
    let diagnostic = format!("{error:?}");
    for private in [SIGNATURE, VISITOR, OWNER, "/private?sig="] {
        assert!(!diagnostic.contains(private));
    }
    server.finish();
}

#[test]
fn zaman_asimi_ve_yuklemenin_yarida_kopmasi() {
    let server = Fake::run(1, |_, _, request, stream| {
        request.body(stream);
        thread::sleep(Duration::from_millis(500));
    });
    let share = target(&server.url, false);
    let http = HttpTransport::loopback(Duration::from_millis(200));
    let provider = Provider::presigned(&share, None, &http, "0.0.3", Some(VISITOR)).unwrap();
    let error = provider
        .upload(&Input::tiny().0, None, None, &Cancel::default())
        .unwrap_err();
    assert_eq!(error.key, "share.error.timeout");
    assert!(error.retryable());
    server.finish();

    let server = Fake::run(1, |_, _, request, stream| {
        request.assert_route("POST /upload");
        assert!(request.length() > 1024);
        let mut prefix = [0u8; 1024];
        stream.read_exact(&mut prefix).unwrap();
    });
    let share = target(&server.url, true);
    let http = HttpTransport::loopback(Duration::from_secs(3));
    let provider = Provider::multipart(&share, None, &http, "0.0.3");
    let error = provider
        .upload(&Input::new(8 << 20).0, None, None, &Cancel::default())
        .unwrap_err();
    assert_eq!(
        (error.failure, error.step),
        (Failure::NetworkFailure, Step::Upload)
    );
    assert!(!error.retryable());
    server.finish();
}

#[test]
fn sunucu_okumayi_biraktiginda_iptal_bekleyen_aktarimi_keser() {
    let (ready, seen) = mpsc::channel();
    let (release, hold) = mpsc::channel();
    let server = Fake::run(1, move |_, _, request, stream| {
        assert!(request.length() > 1 << 20);
        let mut prefix = [0u8; 1024];
        stream.read_exact(&mut prefix).unwrap();
        ready.send(()).unwrap();
        hold.recv_timeout(Duration::from_secs(5)).unwrap();
    });
    let share = target(&server.url, true);
    let input = Input::new(32 << 20);
    let cancel = Cancel::default();
    thread::scope(|scope| {
        let worker = scope.spawn(|| {
            let http = HttpTransport::loopback(Duration::from_secs(9));
            Provider::multipart(&share, None, &http, "0.0.3").upload(&input.0, None, None, &cancel)
        });
        seen.recv_timeout(Duration::from_secs(4)).unwrap();
        let now = Instant::now();
        cancel.cancel();
        let error = worker.join().unwrap().unwrap_err();
        assert!(
            now.elapsed() < Duration::from_secs(1),
            "{:?}",
            now.elapsed()
        );
        assert_eq!(error.failure, Failure::Cancelled);
        assert!(!error.retryable());
        release.send(()).unwrap();
    });
    server.finish();
}

struct NoNetwork;
impl Transport for NoNetwork {
    fn send(&self, _: Request<'_>, _: &Cancel) -> Result<Response, ErrorKind> {
        panic!("ağa çıkılmamalı");
    }
}

#[test]
fn boyut_siniri_ve_on_iptal_agdan_once_sinanir() {
    let mut small = target("http://127.0.0.1:1", true);
    small.max_bytes = 1;
    let mut big = target("http://127.0.0.1:1", false);
    big.max_bytes = 128;
    let table = ShareTargetTable {
        targets: vec![small.clone(), big],
        ..Default::default()
    };
    let input = Input::tiny();
    let provider = Provider::multipart(&small, Some(&table), &NoNetwork, "0.0.3");
    let cancel = Cancel::default();
    let error = provider.upload(&input.0, None, None, &cancel).unwrap_err();
    assert_eq!(error.failure, Failure::FileTooLarge);
    assert_eq!(error.suggested_target_id.as_deref(), Some("storage.to"));
    cancel.cancel();
    let error = provider.upload(&input.0, None, None, &cancel).unwrap_err();
    assert_eq!(error.failure, Failure::Cancelled);
}
