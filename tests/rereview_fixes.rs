//! Re-review must-fix regressions: /api/watch on a fresh directory without a ledger,
//! and rejection of requests that carry more than one Host header.

mod common;
use common::*;
use dispatch_guard::config::Config;
use dispatch_guard::workbench::{route, serve, WorkbenchCtx};
use serde_json::Value;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;
use tempfile::tempdir;

/// Fresh directory as the README starts it: state dir exists, ledger does not.
fn fresh_ctx(dir: &Path) -> WorkbenchCtx {
    let state_dir = dir.join(".dispatch-guard");
    fs::create_dir_all(&state_dir).unwrap();
    WorkbenchCtx {
        cfg: Config::default(),
        ledger: state_dir.join("dispatch-ledger.jsonl"),
        state_dir,
    }
}

fn body_json(body: &[u8]) -> Value {
    serde_json::from_slice(body).unwrap()
}

#[test]
fn watch_on_fresh_directory_without_ledger_matches_ledger_endpoint() {
    let td = tempdir().unwrap();
    let c = fresh_ctx(td.path());
    assert!(!c.ledger.exists());

    let l = route("GET", "/api/ledger", b"", &c);
    assert_eq!(l.status, 200);
    assert_eq!(body_json(&l.body)["exists"], false);

    let w = route("GET", "/api/watch", b"", &c);
    assert_eq!(
        w.status,
        200,
        "watch without a ledger: {}",
        String::from_utf8_lossy(&w.body)
    );
    let v = body_json(&w.body);
    assert_eq!(v["exists"], false, "{v}");
    assert_eq!(v["missing"], true, "{v}");
    assert!(v["result"].is_object(), "{v}");
}

#[test]
fn watch_still_reports_unreadable_ledger_as_error() {
    let td = tempdir().unwrap();
    let mut c = fresh_ctx(td.path());
    // A directory at the ledger path exists but cannot be read as a file.
    c.ledger = c.state_dir.join("ledger-is-a-dir");
    fs::create_dir_all(&c.ledger).unwrap();
    let w = route("GET", "/api/watch", b"", &c);
    assert_eq!(w.status, 500, "{}", String::from_utf8_lossy(&w.body));
}

#[test]
fn watch_with_existing_ledger_still_reports_rows() {
    let td = tempdir().unwrap();
    let c = fresh_ctx(td.path());
    fs::write(
        &c.ledger,
        "{\"id\":\"dsp-aaaaaaaa\",\"status\":\"open\",\"pool\":\"remote\",\"model\":\"m\",\"taskbook\":\"\",\"report_interval_min\":10,\"last_report_at\":\"2026-12-23 10:00:00\"}\n",
    )
    .unwrap();
    let w = route("GET", "/api/watch", b"", &c);
    assert_eq!(w.status, 200);
    let v = body_json(&w.body);
    assert_ne!(v["missing"], true, "{v}");
}

// ---------- HTTP ----------

fn http(addr: &str, raw: &[u8]) -> String {
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    s.write_all(raw).unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    String::from_utf8_lossy(&out).to_string()
}

static START_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Server {
    child: std::process::Child,
    addr: String,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::process::Command::new("curl")
            .args([
                "-sS",
                "--max-time",
                "5",
                "-X",
                "POST",
                "-H",
                "X-Dispatch-Guard: 1",
                &format!("http://{}/api/shutdown", self.addr),
            ])
            .output();
        for _ in 0..100 {
            if self.child.try_wait().unwrap().is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start(dir: &Path) -> Server {
    let _g = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    drop(l);
    let child = bin()
        .current_dir(dir)
        .args(["serve", "--port", &port.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let addr = format!("127.0.0.1:{port}");
    for _ in 0..100 {
        if TcpStream::connect(&addr).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Server { child, addr }
}

#[test]
fn http_fresh_directory_watch_returns_200() {
    let td = tempdir().unwrap();
    let s = start(td.path());
    let r = http(
        &s.addr,
        b"GET /api/ledger HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
    );
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");
    let r = http(
        &s.addr,
        b"GET /api/watch HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
    );
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");
    assert!(r.contains("\"exists\": false"), "{r}");
}

#[test]
fn http_rejects_multiple_host_headers_on_every_method() {
    let td = tempdir().unwrap();
    let s = start(td.path());
    let port = s.addr.rsplit(':').next().unwrap().to_string();
    let bad = [
        format!("GET /api/ledger HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nHost: evil.example\r\n\r\n"),
        "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nHost: evil.example\r\n\r\n".to_string(),
        "GET / HTTP/1.1\r\nHost: evil.example\r\nHost: 127.0.0.1\r\n\r\n".to_string(),
        "GET /api/watch HTTP/1.1\r\nHost: 127.0.0.1\r\nHost: 127.0.0.1\r\nHost: localhost\r\n\r\n"
            .to_string(),
        "GET /api/meta HTTP/1.1\r\nhost: localhost\r\nHOST: 127.0.0.1\r\n\r\n".to_string(),
        "POST /api/preflight HTTP/1.1\r\nHost: 127.0.0.1\r\nHost: evil.example\r\nX-Dispatch-Guard: 1\r\nContent-Length: 2\r\n\r\n{}"
            .to_string(),
        "POST /api/shutdown HTTP/1.1\r\nHost: 127.0.0.1\r\nHost: evil.example\r\nX-Dispatch-Guard: 1\r\nContent-Length: 0\r\n\r\n"
            .to_string(),
    ];
    for req in &bad {
        let r = http(&s.addr, req.as_bytes());
        assert!(r.starts_with("HTTP/1.1 403"), "{req:?}: {r}");
    }
    // Server still up and a single Host still works.
    let r = http(
        &s.addr,
        b"GET /api/meta HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
    );
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");
}

#[test]
fn help_help_prints_help_and_exits_zero() {
    let o = run(&["help", "--help"]);
    assert_eq!(code(&o), 0, "{}", all(&o));
    assert!(stdout(&o).contains("Usage:"), "{}", all(&o));
}

#[test]
fn favicon_returns_204() {
    let td = tempdir().unwrap();
    let c = fresh_ctx(td.path());
    let r = route("GET", "/favicon.ico", b"", &c);
    assert_eq!(r.status, 204);
}

#[allow(dead_code)]
fn _use_serve() {
    let _ = serve;
}
