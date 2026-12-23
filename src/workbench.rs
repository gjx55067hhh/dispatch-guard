//! Local interactive workbench: loopback-only HTTP server.
//! Offline, zero secrets, zero outbound network. The page is embedded; all
//! gate logic reuses the library.

use crate::brief;
use crate::config::Config;
use crate::decisions;
use crate::gate::{dispatch_gate, GateOptions};
use crate::ledger::Ledger;
use crate::pool::{audit_manifest, pool_check};
use crate::preflight::preflight;
use crate::watch;
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub const MAX_BODY: usize = 2 * 1024 * 1024;
const MAX_HEADER_BYTES: usize = 16 * 1024;

pub const INDEX_HTML: &str = include_str!("workbench.html");

/// Loopback-only shutdown request path. The server is only reachable on
/// loopback, so this lets operators and tests stop it with a normal exit
/// (coverage profiles and buffers are flushed) instead of killing it.
pub const SHUTDOWN_PATH: &str = "/api/shutdown";

pub struct Response {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

fn json_response(status: u16, v: &Value) -> Response {
    Response {
        status,
        content_type: "application/json; charset=utf-8",
        body: serde_json::to_vec_pretty(v).unwrap_or_default(),
    }
}

fn error(status: u16, msg: impl Into<String>) -> Response {
    json_response(status, &json!({"error": msg.into()}))
}

/// Escape text for safe inclusion in HTML (all five significant characters).
pub fn escape_html(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            '\'' => "&#39;".into(),
            _ => c.to_string(),
        })
        .collect()
}

#[derive(Deserialize)]
struct TextBookIn {
    taskbook: String,
}

#[derive(Deserialize)]
struct ManifestIn {
    manifest: Value,
}

pub struct WorkbenchCtx {
    pub cfg: Config,
    pub ledger: PathBuf,
    pub state_dir: PathBuf,
}

fn load_jsonl_tail(path: &Path, limit: usize) -> Vec<Value> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            out.push(v);
        }
    }
    if out.len() > limit {
        out.split_off(out.len() - limit)
    } else {
        out
    }
}

/// Route one request against the workbench context.
pub fn route(method: &str, path: &str, body: &[u8], ctx: &WorkbenchCtx) -> Response {
    let path = path.split('?').next().unwrap_or(path);
    match (method, path) {
        ("GET", "/") | ("GET", "/index.html") => Response {
            status: 200,
            content_type: "text/html; charset=utf-8",
            body: INDEX_HTML.as_bytes().to_vec(),
        },
        ("GET", "/favicon.ico") => Response {
            status: 204,
            content_type: "image/x-icon",
            body: Vec::new(),
        },
        ("GET", "/api/meta") => json_response(
            200,
            &json!({
                "version": crate::version(),
                "pools": ctx.cfg.pools,
                "state_dir": ctx.state_dir.display().to_string(),
                "ledger": ctx.ledger.display().to_string(),
            }),
        ),
        ("POST", "/api/preflight") => match serde_json::from_slice::<TextBookIn>(body) {
            Ok(inp) => {
                // Write to a temp file because preflight expects text; keep in-memory via helper.
                let v = preflight(&inp.taskbook, None, &ctx.cfg);
                let _ = decisions::record(
                    &ctx.state_dir,
                    "preflight",
                    v.ok,
                    &v.findings,
                    json!({"source": "workbench"}),
                );
                json_response(
                    200,
                    &json!({"ok": v.ok, "findings": v.findings, "notes": v.notes}),
                )
            }
            Err(e) => error(400, format!("bad request (need taskbook): {e}")),
        },
        ("POST", "/api/gate") => match serde_json::from_slice::<TextBookIn>(body) {
            Ok(inp) => {
                let td = tempfile_path(&ctx.state_dir, "wb-brief.md");
                if let Err(e) = std::fs::write(&td, &inp.taskbook) {
                    return error(500, e.to_string());
                }
                let v = dispatch_gate(&td, &GateOptions::default(), &ctx.cfg);
                let _ = decisions::record(
                    &ctx.state_dir,
                    "gate",
                    v.ok,
                    &v.findings,
                    json!({"source": "workbench"}),
                );
                let _ = std::fs::remove_file(&td);
                json_response(
                    200,
                    &json!({"ok": v.ok, "findings": v.findings, "notes": v.notes}),
                )
            }
            Err(e) => error(400, format!("bad request (need taskbook): {e}")),
        },
        ("POST", "/api/brief-content") => match serde_json::from_slice::<TextBookIn>(body) {
            Ok(inp) => {
                let findings = brief::brief_content(&inp.taskbook);
                let ok = findings.is_empty();
                let _ = decisions::record(
                    &ctx.state_dir,
                    "brief-content",
                    ok,
                    &findings,
                    json!({"source": "workbench"}),
                );
                json_response(200, &json!({"ok": ok, "findings": findings}))
            }
            Err(e) => error(400, format!("bad request (need taskbook): {e}")),
        },
        ("GET", "/api/ledger") => match Ledger::load(&ctx.ledger) {
            Ok(l) => {
                let open: Vec<Value> = l
                    .rows
                    .values()
                    .filter(|r| r.get("status").and_then(|s| s.as_str()) == Some("open"))
                    .cloned()
                    .collect();
                json_response(
                    200,
                    &json!({
                        "exists": l.exists,
                        "rows": l.rows.len(),
                        "open": open.len(),
                        "malformed": l.malformed.len(),
                        "open_rows": open,
                        "open_ids_html": open
                            .iter()
                            .map(|r| escape_html(r.get("id").and_then(|v| v.as_str()).unwrap_or("")))
                            .collect::<Vec<_>>(),
                    }),
                )
            }
            Err(e) => error(500, e),
        },
        ("GET", "/api/watch") => {
            let now = crate::timeutil::now_local();
            // A missing ledger is a normal state for a fresh directory: answer like
            // /api/ledger (200, exists:false) with an empty watch result. A ledger
            // that exists but cannot be read is still a real error (500).
            match Ledger::load(&ctx.ledger) {
                Err(e) => return error(500, e),
                Ok(l) if !l.exists => {
                    return json_response(
                        200,
                        &json!({
                            "exit": 0,
                            "exists": false,
                            "missing": true,
                            "result": {"open": 0, "silent": [], "rows": []},
                            "note": "台账文件不存在：尚无派工记录",
                        }),
                    );
                }
                Ok(_) => {}
            }
            match watch::check(&ctx.ledger, now, 10.0, None) {
                Ok((code, v)) => json_response(200, &json!({"exit": code, "result": v})),
                Err(e) => error(500, e),
            }
        }
        ("GET", "/api/blocks") => {
            let rows = load_jsonl_tail(&ctx.state_dir.join("guard-blocks.jsonl"), 100);
            json_response(200, &json!({"count": rows.len(), "rows": rows}))
        }
        ("POST", SHUTDOWN_PATH) => json_response(200, &json!({"stopping": true})),
        ("GET", "/api/decisions") => {
            let rows = decisions::load_recent(&ctx.state_dir, 100);
            json_response(200, &json!({"count": rows.len(), "rows": rows}))
        }
        ("POST", "/api/pool-check") => match serde_json::from_slice::<ManifestIn>(body) {
            Ok(inp) => {
                let errs = pool_check(&inp.manifest, &ctx.cfg);
                json_response(200, &json!({"ok": errs.is_empty(), "findings": errs}))
            }
            Err(e) => error(400, format!("bad request (need manifest): {e}")),
        },
        ("POST", "/api/pool-audit") => match serde_json::from_slice::<ManifestIn>(body) {
            Ok(inp) => {
                let (fails, warns) = audit_manifest(&inp.manifest, 0.0, &ctx.cfg);
                json_response(
                    200,
                    &json!({"ok": fails.is_empty(), "fails": fails, "warns": warns}),
                )
            }
            Err(e) => error(400, format!("bad request (need manifest): {e}")),
        },
        (
            _,
            "/api/preflight" | "/api/gate" | "/api/brief-content" | "/api/pool-check"
            | "/api/pool-audit",
        ) => error(405, "该接口只接受 POST"),
        (
            _,
            "/" | "/index.html" | "/api/meta" | "/api/ledger" | "/api/watch" | "/api/blocks"
            | "/api/decisions",
        ) => error(405, "该接口只接受 GET"),
        _ => error(404, "not found"),
    }
}

fn tempfile_path(state_dir: &Path, name: &str) -> PathBuf {
    let _ = std::fs::create_dir_all(state_dir);
    state_dir.join(format!(".{}-{}", std::process::id(), name))
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        500 => "Internal Server Error",
        _ => "Error",
    }
}

fn write_response(stream: &mut TcpStream, r: &Response) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'none'\r\n\r\n",
        r.status,
        reason(r.status),
        r.content_type,
        r.body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(&r.body)?;
    stream.flush()
}

type ParsedRequest = (String, String, Vec<(String, String)>, Vec<u8>);

fn read_request(stream: &TcpStream) -> Result<ParsedRequest, Response> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let mut total = 0usize;
    reader
        .read_line(&mut line)
        .map_err(|e| error(400, e.to_string()))?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").to_string();
    if method.is_empty() || path.is_empty() {
        return Err(error(400, "malformed request line"));
    }
    let mut len = 0usize;
    let mut headers: Vec<(String, String)> = Vec::new();
    loop {
        let mut h = String::new();
        let n = reader
            .read_line(&mut h)
            .map_err(|e| error(400, e.to_string()))?;
        if n == 0 || h == "\r\n" || h == "\n" {
            break;
        }
        total += n;
        if total > MAX_HEADER_BYTES {
            return Err(error(400, "headers too large"));
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
            if k.trim().eq_ignore_ascii_case("content-length") {
                len = v
                    .trim()
                    .parse()
                    .map_err(|_| error(400, "bad Content-Length"))?;
            }
            if k.trim().eq_ignore_ascii_case("transfer-encoding") {
                return Err(error(400, "chunked bodies are not supported"));
            }
        }
    }
    if len > MAX_BODY {
        return Err(error(413, format!("请求体超过上限 {MAX_BODY} 字节")));
    }
    let mut body = vec![0u8; len];
    reader
        .read_exact(&mut body)
        .map_err(|e| error(400, format!("请求体不完整: {e}")))?;
    Ok((method, path, headers, body))
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

/// Split a Host value into lowercase host and optional port.
fn split_host(value: &str) -> (String, Option<String>) {
    let v = value.trim();
    if let Some(rest) = v.strip_prefix('[') {
        if let Some((h, tail)) = rest.split_once(']') {
            let port = tail.strip_prefix(':').map(|p| p.to_string());
            return (format!("[{}]", h.to_ascii_lowercase()), port);
        }
        return (v.to_ascii_lowercase(), None);
    }
    match v.rsplit_once(':') {
        Some((h, port)) if !h.contains(':') => (h.to_ascii_lowercase(), Some(port.to_string())),
        _ => (v.to_ascii_lowercase(), None),
    }
}

/// Only loopback host names are accepted (DNS-rebinding defence).
pub fn host_allowed(value: &str) -> bool {
    let (host, port) = split_host(value);
    if let Some(p) = port {
        if p.is_empty() || !p.chars().all(|c| c.is_ascii_digit()) {
            return false;
        }
    }
    matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]")
}

/// An Origin is acceptable only if it is an http loopback origin.
pub fn origin_allowed(value: &str) -> bool {
    let v = value.trim();
    match v.strip_prefix("http://") {
        Some(rest) if !rest.contains('/') => host_allowed(rest),
        _ => false,
    }
}

/// The Origin must name the same loopback host and port as the request's Host header
/// (a missing port means 80), so another local origin cannot post to the workbench.
pub fn origin_matches_host(origin: &str, host: &str) -> bool {
    let Some(rest) = origin.trim().strip_prefix("http://") else {
        return false;
    };
    let (oh, op) = split_host(rest);
    let (hh, hp) = split_host(host);
    let norm = |p: Option<String>| {
        p.filter(|s| !s.is_empty())
            .unwrap_or_else(|| "80".to_string())
    };
    oh == hh && norm(op) == norm(hp)
}

/// Request-level checks applied before routing. Returns an error response to send.
pub fn check_request_headers(method: &str, headers: &[(String, String)]) -> Option<Response> {
    if headers.iter().filter(|(k, _)| k == "host").count() > 1 {
        return Some(error(403, "多个 Host 头，拒绝"));
    }
    match header(headers, "host") {
        Some(h) if host_allowed(h) => {}
        Some(_) => {
            return Some(error(
                403,
                "Host 不是回环地址（仅接受 127.0.0.1 / localhost / [::1]），拒绝",
            ))
        }
        None => return Some(error(403, "缺少 Host 头，拒绝")),
    }
    if let Some(site) = header(headers, "sec-fetch-site") {
        if !matches!(site.to_ascii_lowercase().as_str(), "same-origin" | "none") {
            return Some(error(403, "跨站请求被拒绝"));
        }
    }
    if method == "POST" {
        if let Some(o) = header(headers, "origin") {
            let host = header(headers, "host").unwrap_or("");
            if !origin_allowed(o) || !origin_matches_host(o, host) {
                return Some(error(403, "跨站 Origin 被拒绝"));
            }
        }
        // A custom header cannot be set by a cross-site form or simple request
        // without a CORS preflight, which this server never approves.
        if header(headers, "x-dispatch-guard") != Some("1") {
            return Some(error(
                403,
                "POST 须携带 X-Dispatch-Guard: 1 请求头（防止跨站请求）",
            ));
        }
    }
    None
}

fn handle(mut stream: TcpStream, ctx: Arc<WorkbenchCtx>, stop: &AtomicBool) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
    let mut shutdown = false;
    let resp = match read_request(&stream) {
        Ok((m, p, h, b)) => {
            if let Some(deny) = check_request_headers(&m, &h) {
                deny
            } else {
                // Only an accepted shutdown request stops the server.
                shutdown = m == "POST" && p.split('?').next() == Some(SHUTDOWN_PATH);
                route(&m, &p, &b, &ctx)
            }
        }
        Err(r) => r,
    };
    let _ = write_response(&mut stream, &resp);
    if shutdown && resp.status == 200 {
        stop.store(true, Ordering::SeqCst);
    }
}

/// Bind `bind:port` (loopback only) and serve until the process is stopped.
pub fn serve(bind: &str, port: u16, ctx: WorkbenchCtx) -> Result<(), String> {
    let ip: IpAddr = bind
        .parse()
        .map_err(|_| format!("--bind 须为 IP 地址，收到 {bind:?}"))?;
    if !ip.is_loopback() {
        return Err(format!(
            "工作台只允许绑定回环地址（127.0.0.1 / ::1），拒绝 {bind}"
        ));
    }
    let _ = std::fs::create_dir_all(&ctx.state_dir);
    let listener =
        TcpListener::bind((ip, port)).map_err(|e| format!("无法监听 {bind}:{port}: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    let host = if addr.is_ipv6() {
        format!("[{}]", addr.ip())
    } else {
        addr.ip().to_string()
    };
    println!(
        "DispatchGuard workbench listening on http://{}:{}/",
        host,
        addr.port()
    );
    let _ = std::io::stdout().flush();
    let ctx = Arc::new(ctx);
    let pool = Arc::new(Pool::new(8));
    let stop = Arc::new(AtomicBool::new(false));
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("无法设置非阻塞监听: {e}"))?;
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((conn, _)) => {
                let _ = conn.set_nonblocking(false);
                let ctx = Arc::clone(&ctx);
                let stop = Arc::clone(&stop);
                pool.run(move || handle(conn, ctx, &stop));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(format!("接受连接失败: {e}")),
        }
    }
    // Let in-flight responses finish before returning.
    std::thread::sleep(Duration::from_millis(50));
    Ok(())
}

struct Pool {
    tx: std::sync::mpsc::SyncSender<Box<dyn FnOnce() + Send>>,
}

impl Pool {
    fn new(n: usize) -> Self {
        let (tx, rx) = std::sync::mpsc::sync_channel::<Box<dyn FnOnce() + Send>>(64);
        let rx = Arc::new(std::sync::Mutex::new(rx));
        for _ in 0..n {
            let rx = Arc::clone(&rx);
            std::thread::spawn(move || loop {
                let job = {
                    let guard = match rx.lock() {
                        Ok(g) => g,
                        Err(p) => p.into_inner(),
                    };
                    guard.recv()
                };
                match job {
                    Ok(j) => j(),
                    Err(_) => break,
                }
            });
        }
        Pool { tx }
    }
    fn run(&self, job: impl FnOnce() + Send + 'static) {
        if let Err(e) = self.tx.try_send(Box::new(job)) {
            match e {
                std::sync::mpsc::TrySendError::Full(j)
                | std::sync::mpsc::TrySendError::Disconnected(j) => j(),
            }
        }
    }
}
