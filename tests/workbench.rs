//! In-process workbench tests: router endpoints, error paths, escaping,
//! read-only behaviour, HTTP-level limits, and graceful shutdown.

mod common;
use common::*;
use dispatch_guard::config::Config;
use dispatch_guard::workbench::{escape_html, route, serve, WorkbenchCtx, INDEX_HTML, MAX_BODY};
use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tempfile::tempdir;

fn ctx(dir: &Path) -> WorkbenchCtx {
    let state_dir = dir.join("state");
    fs::create_dir_all(&state_dir).unwrap();
    let ledger = state_dir.join("dispatch-ledger.jsonl");
    fs::write(
        &ledger,
        concat!(
            "{\"id\":\"dsp-<b>&x\",\"status\":\"open\",\"gate_output\":\"OK\",\"pool\":\"remote\",\"model\":\"m\",\"taskbook\":\"\"}\n",
            "{\"id\":\"dsp-bbbbbbbb\",\"status\":\"closed\",\"pool\":\"api\",\"model\":\"m\",\"taskbook\":\"\"}\n",
            "not json\n"
        ),
    )
    .unwrap();
    WorkbenchCtx {
        cfg: Config::default(),
        ledger,
        state_dir,
    }
}

fn body_json(r: &dispatch_guard::workbench::Response) -> Value {
    serde_json::from_slice(&r.body).unwrap()
}

#[test]
fn router_serves_page_and_meta() {
    let td = tempdir().unwrap();
    let c = ctx(td.path());
    for p in ["/", "/index.html", "/?x=1"] {
        let r = route("GET", p, b"", &c);
        assert_eq!(r.status, 200, "{p}");
        assert!(r.content_type.starts_with("text/html"));
        let html = String::from_utf8(r.body).unwrap();
        assert_eq!(html, INDEX_HTML);
        assert!(html.contains("DispatchGuard"));
        assert!(
            !html.contains("https://"),
            "page must not reference external hosts"
        );
    }
    let r = route("GET", "/api/meta", b"", &c);
    assert_eq!(r.status, 200);
    let v = body_json(&r);
    assert_eq!(v["version"], dispatch_guard::version());
    assert!(v["pools"].as_array().unwrap().iter().any(|p| p == "peer"));
}

#[test]
fn router_gate_endpoints_match_library_and_record_decisions() {
    let td = tempdir().unwrap();
    let c = ctx(td.path());
    let good = json!({"taskbook": common::GOOD}).to_string();
    let bad = json!({"taskbook": "# 任务书：空"}).to_string();

    let r = route("POST", "/api/preflight", good.as_bytes(), &c);
    assert_eq!(r.status, 200);
    let lib = dispatch_guard::preflight::preflight(common::GOOD, None, &Config::default());
    assert_eq!(body_json(&r)["ok"], lib.ok);
    assert!(lib.ok, "{:?}", lib.findings);

    let r = route("POST", "/api/preflight", bad.as_bytes(), &c);
    assert_eq!(body_json(&r)["ok"], false);

    let r = route("POST", "/api/gate", good.as_bytes(), &c);
    assert_eq!(r.status, 200);
    assert!(body_json(&r)["ok"].is_boolean());

    let r = route("POST", "/api/brief-content", good.as_bytes(), &c);
    assert_eq!(r.status, 200);
    let lib = dispatch_guard::brief::brief_content(common::GOOD);
    assert_eq!(body_json(&r)["ok"], lib.is_empty());
    let r = route("POST", "/api/brief-content", bad.as_bytes(), &c);
    assert_eq!(body_json(&r)["ok"], false);

    let v = body_json(&route("GET", "/api/decisions", b"", &c));
    let gates: Vec<String> = v["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["gate"].as_str().unwrap().to_string())
        .collect();
    for g in ["preflight", "gate", "brief-content"] {
        assert!(gates.iter().any(|x| x == g), "{gates:?}");
    }
    assert_eq!(v["count"], 5);
}

#[test]
fn router_rejects_bad_json_bodies() {
    let td = tempdir().unwrap();
    let c = ctx(td.path());
    for p in ["/api/preflight", "/api/gate", "/api/brief-content"] {
        for b in [
            &b"not json"[..],
            &b"[1]"[..],
            &b"{}"[..],
            &b"{\"taskbook\": 3}"[..],
        ] {
            let r = route("POST", p, b, &c);
            assert_eq!(r.status, 400, "{p} {:?}", String::from_utf8_lossy(b));
            assert!(body_json(&r)["error"].is_string());
        }
    }
    for p in ["/api/pool-check", "/api/pool-audit"] {
        let r = route("POST", p, b"{bad", &c);
        assert_eq!(r.status, 400, "{p}");
    }
}

#[test]
fn router_ledger_watch_blocks_and_escaping() {
    let td = tempdir().unwrap();
    let c = ctx(td.path());
    let r = route("GET", "/api/ledger", b"", &c);
    assert_eq!(r.status, 200);
    let v = body_json(&r);
    assert_eq!(v["exists"], true);
    assert_eq!(v["open"], 1);
    assert_eq!(v["malformed"], 1);
    assert_eq!(v["open_ids_html"][0], "dsp-&lt;b&gt;&amp;x");

    let r = route("GET", "/api/watch", b"", &c);
    assert_eq!(r.status, 200);
    assert!(body_json(&r)["result"].is_object());

    let r = route("GET", "/api/blocks", b"", &c);
    assert_eq!(body_json(&r)["count"], 0);
    fs::write(
        c.state_dir.join("guard-blocks.jsonl"),
        "{\"code\":\"A\"}\n\nbroken\n{\"code\":\"B\"}\n",
    )
    .unwrap();
    let v = body_json(&route("GET", "/api/blocks", b"", &c));
    assert_eq!(v["count"], 2);

    // decisions tail keeps only the newest rows and skips malformed lines
    let mut lines = String::from("bad\n\n");
    for i in 0..120 {
        lines.push_str(&format!("{{\"gate\":\"g{i}\"}}\n"));
    }
    fs::write(c.state_dir.join("gate-decisions.jsonl"), lines).unwrap();
    let v = body_json(&route("GET", "/api/decisions", b"", &c));
    assert_eq!(v["count"], 100);
    assert_eq!(v["rows"][0]["gate"], "g20");
}

#[test]
fn router_pool_endpoints_support_both_manifest_formats() {
    let td = tempdir().unwrap();
    let c = ctx(td.path());
    let ratchet: Value =
        serde_json::from_str(&fs::read_to_string(fixture("ratchet-pool-manifest.json")).unwrap())
            .unwrap();
    let body = json!({"manifest": ratchet}).to_string();
    let v = body_json(&route("POST", "/api/pool-check", body.as_bytes(), &c));
    assert_eq!(v["ok"], true, "{v}");
    let v = body_json(&route("POST", "/api/pool-audit", body.as_bytes(), &c));
    assert_eq!(v["ok"], true, "{v}");
    let bad = json!({"manifest": {"pools": {}, "open_items": ["x"]}}).to_string();
    let v = body_json(&route("POST", "/api/pool-check", bad.as_bytes(), &c));
    assert_eq!(v["ok"], false);
    let v = body_json(&route("POST", "/api/pool-audit", bad.as_bytes(), &c));
    assert_eq!(v["ok"], false);
}

#[test]
fn router_unknown_path_and_wrong_method() {
    let td = tempdir().unwrap();
    let c = ctx(td.path());
    assert_eq!(route("GET", "/nope", b"", &c).status, 404);
    assert_eq!(route("DELETE", "/api/other", b"", &c).status, 404);
    for p in [
        "/api/preflight",
        "/api/gate",
        "/api/brief-content",
        "/api/pool-check",
        "/api/pool-audit",
    ] {
        assert_eq!(route("GET", p, b"", &c).status, 405, "{p}");
    }
    for p in [
        "/",
        "/index.html",
        "/api/meta",
        "/api/ledger",
        "/api/watch",
        "/api/blocks",
        "/api/decisions",
    ] {
        assert_eq!(route("POST", p, b"{}", &c).status, 405, "{p}");
    }
}

#[test]
fn router_is_read_only_for_ledger_and_escape_covers_all_chars() {
    let td = tempdir().unwrap();
    let c = ctx(td.path());
    let before = fs::read(&c.ledger).unwrap();
    for (m, p, b) in [
        ("GET", "/api/ledger", &b""[..]),
        ("GET", "/api/watch", &b""[..]),
        ("POST", "/api/preflight", b"{\"taskbook\":\"x\"}"),
    ] {
        route(m, p, b, &c);
    }
    assert_eq!(
        fs::read(&c.ledger).unwrap(),
        before,
        "ledger must not be rewritten"
    );
    assert_eq!(
        escape_html("<a href=\"x\">&'</a>"),
        "&lt;a href=&quot;x&quot;&gt;&amp;&#39;&lt;/a&gt;"
    );
    assert_eq!(escape_html("plain 文本"), "plain 文本");
}

#[test]
fn ledger_endpoint_reports_missing_ledger_without_error() {
    let td = tempdir().unwrap();
    let mut c = ctx(td.path());
    c.ledger = td.path().join("missing.jsonl");
    let r = route("GET", "/api/ledger", b"", &c);
    assert_eq!(r.status, 200);
    assert_eq!(body_json(&r)["exists"], false);
}

// ---------- HTTP level ----------

fn http(addr: &str, raw: &[u8]) -> String {
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    s.write_all(raw).unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    String::from_utf8_lossy(&out).to_string()
}

/// The probe listener is dropped before `serve` binds the same port, so server
/// starts are serialised to keep parallel tests from taking each other's port.
static START_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn start(dir: &Path) -> (std::thread::JoinHandle<Result<(), String>>, String) {
    let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    drop(l);
    let c = ctx(dir);
    let h = std::thread::spawn(move || serve("127.0.0.1", port, c));
    let addr = format!("127.0.0.1:{port}");
    for _ in 0..100 {
        if TcpStream::connect(&addr).is_ok() && !h.is_finished() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    (h, addr)
}

#[test]
fn http_server_handles_limits_concurrency_and_graceful_shutdown() {
    let td = tempdir().unwrap();
    let (h, addr) = start(td.path());

    let r = http(&addr, b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    assert!(r.starts_with("HTTP/1.1 200 OK"), "{r}");
    assert!(r.contains("Content-Security-Policy"));

    let r = http(&addr, b"\r\n");
    assert!(r.starts_with("HTTP/1.1 400"), "{r}");

    let big = format!(
        "POST /api/preflight HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Dispatch-Guard: 1\r\nContent-Length: {}\r\n\r\n",
        MAX_BODY + 1
    );
    let r = http(&addr, big.as_bytes());
    assert!(r.starts_with("HTTP/1.1 413"), "{r}");

    let r = http(
        &addr,
        b"POST /api/preflight HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Dispatch-Guard: 1\r\nContent-Length: abc\r\n\r\n",
    );
    assert!(r.starts_with("HTTP/1.1 400"), "{r}");

    let r = http(
        &addr,
        b"POST /api/preflight HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Dispatch-Guard: 1\r\nTransfer-Encoding: chunked\r\n\r\n",
    );
    assert!(r.starts_with("HTTP/1.1 400"), "{r}");

    let huge_header = format!(
        "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Pad: {}\r\n\r\n",
        "a".repeat(20_000)
    );
    let r = http(&addr, huge_header.as_bytes());
    assert!(r.starts_with("HTTP/1.1 400"), "{}", &r[..r.len().min(200)]);

    let r = http(
        &addr,
        b"POST /api/preflight HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Dispatch-Guard: 1\r\nContent-Length: 50\r\n\r\n{\"taskbook\"",
    );
    assert!(r.starts_with("HTTP/1.1 400"), "{r}");

    let body = json!({"taskbook": common::GOOD}).to_string();
    let req = format!(
        "POST /api/preflight HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Dispatch-Guard: 1\r\nContent-Length: {}\r\n\r\n{}",
        body.len(),
        body
    );
    let mut hs = Vec::new();
    for _ in 0..16 {
        let addr = addr.clone();
        let req = req.clone();
        hs.push(std::thread::spawn(move || http(&addr, req.as_bytes())));
    }
    for x in hs {
        let r = x.join().unwrap();
        assert!(r.starts_with("HTTP/1.1 200"), "{r}");
    }

    let r = http(
        &addr,
        b"GET /api/shutdown HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
    );
    assert!(r.starts_with("HTTP/1.1 404"), "{r}");
    assert!(!h.is_finished(), "GET must not stop the server");

    let r = http(
        &addr,
        b"POST /api/shutdown HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Dispatch-Guard: 1\r\nContent-Length: 0\r\n\r\n",
    );
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");
    let res = h.join().unwrap();
    assert!(res.is_ok(), "{res:?}");
}

#[test]
fn serve_rejects_bad_bind_addresses_and_busy_ports() {
    let td = tempdir().unwrap();
    assert!(serve("not-an-ip", 0, ctx(td.path())).is_err());
    let e = serve("0.0.0.0", 0, ctx(td.path())).unwrap_err();
    assert!(e.contains("回环"), "{e}");
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    assert!(serve("127.0.0.1", port, ctx(td.path())).is_err());
}

#[test]
fn cli_serve_stops_gracefully_on_shutdown_request() {
    let td = tempdir().unwrap();
    let mut child = bin()
        .args(["serve", "--bind", "127.0.0.1", "--port", "0"])
        .env("DISPATCH_GUARD_STATE_DIR", td.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    std::io::BufRead::read_line(&mut stdout, &mut line).unwrap();
    let addr = line
        .split_whitespace()
        .find(|t| t.starts_with("http://"))
        .expect("banner")
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .to_string();
    let r = http(&addr, b"GET /api/meta HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");
    let r = http(
        &addr,
        b"POST /api/shutdown HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Dispatch-Guard: 1\r\nContent-Length: 0\r\n\r\n",
    );
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");
    let mut status = None;
    for _ in 0..100 {
        if let Some(s) = child.try_wait().unwrap() {
            status = Some(s);
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let Some(s) = status else {
        let _ = child.kill();
        let _ = child.wait();
        panic!("serve did not exit after shutdown request");
    };
    assert_eq!(s.code(), Some(0));
}

// ---------- Host allowlist (DNS rebinding) and cross-site POST protection ----------

fn post_raw(path: &str, headers: &str, body: &str) -> Vec<u8> {
    format!(
        "POST {path} HTTP/1.1\r\n{headers}Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

#[test]
fn host_allowlist_accepts_loopback_names_only() {
    use dispatch_guard::workbench::{host_allowed, origin_allowed};
    for ok in [
        "127.0.0.1",
        "127.0.0.1:18787",
        "localhost",
        "LOCALHOST:80",
        "LocalHost",
        "[::1]",
        "[::1]:18787",
    ] {
        assert!(host_allowed(ok), "{ok} should be allowed");
    }
    for bad in [
        "",
        "evil.example",
        "evil.example:18787",
        "127.0.0.1.evil.example",
        "localhost.evil.example",
        "0.0.0.0",
        "127.0.0.2",
        "[::2]",
        "::1",
        "127.0.0.1:",
        "127.0.0.1:abc",
        "127.0.0.1:80:80",
    ] {
        assert!(!host_allowed(bad), "{bad:?} should be rejected");
    }
    assert!(origin_allowed("http://127.0.0.1:18787"));
    assert!(origin_allowed("http://localhost"));
    assert!(origin_allowed("http://[::1]:9"));
    for bad in [
        "null",
        "http://evil.example",
        "https://127.0.0.1",
        "http://127.0.0.1/x",
        "file://",
    ] {
        assert!(!origin_allowed(bad), "{bad:?} should be rejected");
    }
}

#[test]
fn http_rejects_foreign_or_missing_host_with_403() {
    let td = tempdir().unwrap();
    let (h, addr) = start(td.path());
    for host in [
        "Host: evil.example\r\n",
        "Host: evil.example:18787\r\n",
        "host: attacker.test\r\n",
        "",
    ] {
        let req = format!("GET /api/meta HTTP/1.1\r\n{host}\r\n");
        let r = http(&addr, req.as_bytes());
        assert!(r.starts_with("HTTP/1.1 403"), "{host:?}: {r}");
    }
    let r = http(
        &addr,
        &post_raw(
            "/api/shutdown",
            "Host: evil.example\r\nX-Dispatch-Guard: 1\r\n",
            "",
        ),
    );
    assert!(r.starts_with("HTTP/1.1 403"), "{r}");
    assert!(
        !h.is_finished(),
        "rebinding shutdown must not stop the server"
    );

    for host in ["127.0.0.1", "LOCALHOST:1234", "[::1]:80", "localhost"] {
        let req = format!("GET /api/meta HTTP/1.1\r\nHost: {host}\r\n\r\n");
        let r = http(&addr, req.as_bytes());
        assert!(r.starts_with("HTTP/1.1 200"), "{host}: {r}");
    }

    let r = http(
        &addr,
        &post_raw(
            "/api/shutdown",
            "Host: localhost\r\nX-Dispatch-Guard: 1\r\n",
            "",
        ),
    );
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");
    assert!(h.join().unwrap().is_ok());
}

#[test]
fn http_rejects_cross_site_shutdown_and_other_posts() {
    let td = tempdir().unwrap();
    let (h, addr) = start(td.path());
    let body = json!({"taskbook": common::GOOD}).to_string();

    // Reproduction from the review: simple cross-site POST with text/plain.
    let r = http(
        &addr,
        &post_raw(
            "/api/shutdown",
            "Host: 127.0.0.1\r\nContent-Type: text/plain\r\nOrigin: http://evil.example\r\n",
            "x",
        ),
    );
    assert!(r.starts_with("HTTP/1.1 403"), "{r}");

    let cases: Vec<(&str, String)> = vec![
        // foreign Origin even with the custom header
        (
            "/api/shutdown",
            "Host: 127.0.0.1\r\nOrigin: http://evil.example\r\nX-Dispatch-Guard: 1\r\n".into(),
        ),
        (
            "/api/shutdown",
            "Host: 127.0.0.1\r\nOrigin: null\r\nX-Dispatch-Guard: 1\r\n".into(),
        ),
        // no custom header (cross-site form / no-cors fetch)
        (
            "/api/shutdown",
            "Host: 127.0.0.1\r\nContent-Type: text/plain\r\n".into(),
        ),
        (
            "/api/shutdown",
            "Host: 127.0.0.1\r\nSec-Fetch-Site: cross-site\r\nX-Dispatch-Guard: 1\r\n".into(),
        ),
        (
            "/api/preflight",
            "Host: 127.0.0.1\r\nContent-Type: text/plain\r\nOrigin: http://evil.example\r\n".into(),
        ),
        ("/api/gate", "Host: 127.0.0.1\r\n".into()),
        (
            "/api/brief-content",
            "Host: 127.0.0.1\r\nOrigin: http://evil.example\r\nX-Dispatch-Guard: 1\r\n".into(),
        ),
        ("/api/pool-check", "Host: 127.0.0.1\r\n".into()),
        // another loopback origin (different port) is still cross-origin
        (
            "/api/shutdown",
            "Host: 127.0.0.1\r\nOrigin: http://127.0.0.1:1\r\nX-Dispatch-Guard: 1\r\n".into(),
        ),
        (
            "/api/gate",
            "Host: localhost:8787\r\nOrigin: http://localhost:9999\r\nX-Dispatch-Guard: 1\r\n"
                .into(),
        ),
        (
            "/api/pool-audit",
            "Host: 127.0.0.1\r\nOrigin: http://localhost.evil.example\r\nX-Dispatch-Guard: 1\r\n"
                .into(),
        ),
    ];
    for (path, headers) in &cases {
        let b = if *path == "/api/shutdown" {
            ""
        } else {
            body.as_str()
        };
        let r = http(&addr, &post_raw(path, headers, b));
        assert!(r.starts_with("HTTP/1.1 403"), "{path} {headers:?}: {r}");
    }
    std::thread::sleep(Duration::from_millis(100));
    assert!(
        !h.is_finished(),
        "rejected shutdown must not stop the server"
    );

    // Same-origin UI request: loopback Origin plus custom header.
    let port = addr.rsplit(':').next().unwrap().to_string();
    let hdr = format!(
        "Host: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nX-Dispatch-Guard: 1\r\nSec-Fetch-Site: same-origin\r\n"
    );
    let r = http(&addr, &post_raw("/api/preflight", &hdr, &body));
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");
    let r = http(&addr, &post_raw("/api/shutdown", &hdr, ""));
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");
    assert!(h.join().unwrap().is_ok());
}
