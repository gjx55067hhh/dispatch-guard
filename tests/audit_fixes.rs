//! Audit must-fix regression suite (DispatchGuard 0.1.0 independent audit).
//! Written first against commit 37e43f4 (red), then satisfied by the fix commit.

mod common;
use common::*;
use dispatch_guard::config::Config;
use dispatch_guard::hook::{evaluate, is_spawn_tool};
use serde_json::json;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Barrier};
use std::thread;
use tempfile::tempdir;

fn ledger_open(dir: &Path, id: &str) -> std::path::PathBuf {
    let p = dir.join("dispatch-ledger.jsonl");
    let row = format!(
        "{{\"id\":\"{id}\",\"status\":\"open\",\"gate_output\":\"OK\",\"pool\":\"remote\",\"model\":\"m\",\"taskbook\":\"\"}}\n"
    );
    fs::write(&p, row).unwrap();
    p
}

fn state_dirs(dir: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
    let sd = dir.join("state");
    fs::create_dir_all(&sd).unwrap();
    let lp = ledger_open(&sd, "dsp-aaaaaaaa");
    (lp, sd)
}

#[test]
fn audit_hook_detects_camel_pascal_kebab_spawn_names() {
    for name in [
        "SpawnSubagent",
        "spawnSubagent",
        "SPAWN_SUBAGENT",
        "spawn-subagent",
        "TaskSpawn",
        "CreateSubagent",
        "sessionsSpawn",
        "AgentSpawn",
    ] {
        assert!(
            is_spawn_tool(name),
            "expected spawn tool recognition for {name}"
        );
    }
    assert!(!is_spawn_tool("read_file"));
    assert!(!is_spawn_tool("Write"));
}

#[test]
fn audit_hook_blocks_camelcase_spawn_without_id() {
    let td = tempdir().unwrap();
    let (lp, sd) = state_dirs(td.path());
    let cfg = Config::default();
    let (code, v) = evaluate(
        r#"{"tool_name":"SpawnSubagent","tool_input":{"prompt":"implement feature"}}"#,
        &lp,
        &sd,
        &cfg,
    );
    assert_eq!(code, 2, "{v}");
    assert_eq!(v["allowed"], false);
    assert_eq!(v["code"], "BARE_SPAWN_BLOCKED");
}

#[test]
fn audit_hook_denies_non_object_json() {
    let td = tempdir().unwrap();
    let (lp, sd) = state_dirs(td.path());
    let cfg = Config::default();
    for raw in [r#"[1,2]"#, r#""string""#, r#"42"#, r#"true"#, r#"null"#] {
        let (code, v) = evaluate(raw, &lp, &sd, &cfg);
        assert_eq!(code, 2, "raw={raw} v={v}");
        assert_eq!(v["allowed"], false, "{v}");
    }
}

#[test]
fn audit_hook_denies_object_without_tool_name() {
    let td = tempdir().unwrap();
    let (lp, sd) = state_dirs(td.path());
    let cfg = Config::default();
    let (code, v) = evaluate(r#"{"foo":1}"#, &lp, &sd, &cfg);
    assert_eq!(code, 2, "{v}");
    assert_eq!(v["allowed"], false);
    let (code, v) = evaluate(r#"{"tool_input":{"prompt":"x"}}"#, &lp, &sd, &cfg);
    assert_eq!(code, 2, "{v}");
    assert_eq!(v["allowed"], false);
}

#[test]
fn audit_hook_malformed_json_fails_closed() {
    let td = tempdir().unwrap();
    let (lp, sd) = state_dirs(td.path());
    let cfg = Config::default();
    let (code, v) = evaluate("{not json", &lp, &sd, &cfg);
    assert_eq!(code, 2, "{v}");
    assert_eq!(v["allowed"], false);
}

#[test]
fn audit_guard_blocks_concurrent_large_records_remain_parseable() {
    let td = tempdir().unwrap();
    let (lp, sd) = state_dirs(td.path());
    let long_name = format!("spawn_{}", "X".repeat(10_000));
    for wave in 0..4 {
        let barrier = Arc::new(Barrier::new(48));
        let mut handles = Vec::new();
        for i in 0..48 {
            let lp = lp.clone();
            let sd = sd.clone();
            let name = long_name.clone();
            let b = Arc::clone(&barrier);
            let cfg = Config::default();
            handles.push(thread::spawn(move || {
                b.wait();
                let raw = format!(
                    "{{\"tool_name\":\"{name}\",\"tool_input\":{{\"prompt\":\"wave{wave} #{i}\"}}}}"
                );
                evaluate(&raw, &lp, &sd, &cfg)
            }));
        }
        for h in handles {
            assert_eq!(h.join().unwrap().0, 2);
        }
    }
    let blocks = fs::read_to_string(sd.join("guard-blocks.jsonl")).unwrap();
    let mut n = 0;
    for (i, line) in blocks.lines().enumerate() {
        let v: serde_json::Value = serde_json::from_str(line).unwrap_or_else(|e| {
            panic!(
                "unparseable guard-blocks line {}: {e}; snippet={:?}",
                i + 1,
                &line[..line.len().min(80)]
            );
        });
        assert!(v.get("tool_name").is_some(), "line {}", i + 1);
        n += 1;
    }
    assert_eq!(n, 48 * 4, "expected 192 block records, got {n}");
}

#[test]
fn audit_drift_concurrent_appends_remain_parseable() {
    let td = tempdir().unwrap();
    let path = td.path().join("drift.jsonl");
    let barrier = Arc::new(Barrier::new(32));
    let mut handles = Vec::new();
    for i in 0..32 {
        let path = path.clone();
        let b = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            b.wait();
            let mut reg = dispatch_guard::drift::DriftRegister::load(&path).unwrap();
            let note = "N".repeat(8_000);
            reg.add(&format!("item-{i}"), "A", "B", &note).unwrap()
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    let text = fs::read_to_string(&path).unwrap();
    let mut n = 0;
    for (i, line) in text.lines().enumerate() {
        let _: serde_json::Value = serde_json::from_str(line)
            .unwrap_or_else(|e| panic!("drift line {} broken: {e}", i + 1));
        n += 1;
    }
    assert_eq!(n, 32);
}

#[test]
fn audit_pool_accepts_ratchet_manifest_with_peer() {
    let fixture = fixture("ratchet-pool-manifest.json");
    assert!(fixture.exists(), "missing ratchet fixture");
    let m: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&fixture).unwrap()).unwrap();
    let cfg = Config::default();
    let (fails, _warns) = dispatch_guard::pool::audit_manifest(&m, 0.0, &cfg);
    assert!(
        fails.is_empty(),
        "ratchet manifest should audit clean, fails={fails:?}"
    );
    let check = dispatch_guard::pool::pool_check(&m, &cfg);
    assert!(
        check.is_empty(),
        "ratchet manifest should pool_check clean, errs={check:?}"
    );
    let td = tempdir().unwrap();
    let dest = td.path().join("pool-manifest-ratchet.json");
    fs::copy(&fixture, &dest).unwrap();
    let o = run(&[
        "pool",
        "audit",
        "--dirs",
        td.path().to_str().unwrap(),
        "--max-age-h",
        "99999",
    ]);
    assert_eq!(code(&o), 0, "{}", all(&o));
}

fn issue_test_token(task_id: &str, secret: &str, ttl_s: i64) -> String {
    let td = tempdir().unwrap();
    let script = td.path().join("issue_token.py");
    let meta = td.path().join("meta.json");
    fs::write(
        &meta,
        serde_json::json!({"task_id": task_id, "secret": secret, "ttl_s": ttl_s}).to_string(),
    )
    .unwrap();
    fs::write(
        &script,
        r#"import base64,hashlib,hmac,json,time,sys
meta = json.load(open(sys.argv[1], encoding="utf-8"))
secret = meta["secret"].encode()
now = int(time.time())
payload = {
    "task_id": meta["task_id"],
    "pool": "subagent",
    "issued_at": now,
    "expires_at": now + int(meta["ttl_s"]),
    "nonce": "n%x" % now,
}
pb = json.dumps(payload, separators=(",", ":"), sort_keys=True).encode()
b64 = base64.urlsafe_b64encode(pb).rstrip(b"=").decode()
sig = base64.urlsafe_b64encode(hmac.new(secret, b64.encode(), hashlib.sha256).digest()).rstrip(b"=").decode()
print("dg_tok_%s.%s" % (b64, sig))
"#,
    )
    .unwrap();
    let out = Command::new("python3")
        .args([script.to_str().unwrap(), meta.to_str().unwrap()])
        .output()
        .expect("python3 hmac");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn audit_hook_accepts_valid_ratchet_dispatch_token() {
    let td = tempdir().unwrap();
    let sd = td.path().join("state");
    fs::create_dir_all(&sd).unwrap();
    fs::write(
        sd.join(".dispatch-secret"),
        "audit-test-secret-32bytes-xxxxxx\n",
    )
    .unwrap();
    let lp = sd.join("dispatch-ledger.jsonl");
    fs::write(
        &lp,
        "{\"id\":\"dsp-9e6d707b\",\"status\":\"open\",\"gate_output\":\"OK\",\"pool\":\"subagent\",\"model\":\"m\",\"taskbook\":\"\"}\n",
    )
    .unwrap();
    let token = issue_test_token("dsp-9e6d707b", "audit-test-secret-32bytes-xxxxxx", 600);
    let cfg = Config::default();
    let raw = json!({
        "tool_name": "spawn_subagent",
        "tool_input": { "prompt": "do work", "dispatch_token": token },
    })
    .to_string();
    let (c, v) = evaluate(&raw, &lp, &sd, &cfg);
    assert_eq!(c, 0, "{v}");
    assert_eq!(v["allowed"], true, "{v}");
}

#[test]
fn audit_hook_rejects_forged_dispatch_token() {
    let td = tempdir().unwrap();
    let sd = td.path().join("state");
    fs::create_dir_all(&sd).unwrap();
    fs::write(
        sd.join(".dispatch-secret"),
        "audit-test-secret-32bytes-xxxxxx\n",
    )
    .unwrap();
    let lp = sd.join("dispatch-ledger.jsonl");
    fs::write(
        &lp,
        "{\"id\":\"dsp-9e6d707b\",\"status\":\"open\",\"gate_output\":\"OK\",\"pool\":\"subagent\",\"model\":\"m\",\"taskbook\":\"\"}\n",
    )
    .unwrap();
    let cfg = Config::default();
    let (c, v) = evaluate(
        r#"{"tool_name":"spawn","tool_input":{"prompt":"x","dispatch_token":"dg_tok_forged.sig"}}"#,
        &lp,
        &sd,
        &cfg,
    );
    assert_eq!(c, 2, "{v}");
    assert_eq!(v["allowed"], false);
}

#[test]
fn audit_readme_hook_example_uses_dsp_id_and_runs() {
    let readme =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md")).unwrap();
    let zh =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("README.zh-CN.md")).unwrap();
    assert!(
        !readme.contains("\"prompt\": \"D-0007"),
        "README.md still shows invalid D-0007 example"
    );
    assert!(
        !zh.contains("\"prompt\": \"D-0007"),
        "README.zh-CN.md still shows invalid D-0007 example"
    );
    assert!(
        readme.contains("dsp-") && readme.contains("spawn"),
        "README.md should document a dsp-xxxxxxxx hook example"
    );
    let start = readme
        .find("{\"tool_name\"")
        .expect("README hook JSON example");
    let slice = &readme[start..];
    let end = slice.find("```").expect("closing fence");
    let example = slice[..end].trim();
    assert!(
        example.contains("dsp-"),
        "documented example must include dsp- id: {example}"
    );
    let td = tempdir().unwrap();
    let (lp, sd) = state_dirs(td.path());
    let v: serde_json::Value =
        serde_json::from_str(example).expect("README example must be valid JSON");
    let prompt = v["tool_input"]["prompt"].as_str().unwrap_or("");
    let id = dispatch_guard::spawn::find_dispatch_id(prompt.lines().next().unwrap_or(""));
    if let Some(ref id) = id {
        let mut f = fs::OpenOptions::new().append(true).open(&lp).unwrap();
        writeln!(
            f,
            "{{\"id\":\"{id}\",\"status\":\"open\",\"gate_output\":\"OK\",\"pool\":\"remote\",\"model\":\"m\",\"taskbook\":\"\"}}"
        )
        .unwrap();
    }
    let mut child = bin()
        .args([
            "hook",
            "--ledger",
            lp.to_str().unwrap(),
            "--state-dir",
            sd.to_str().unwrap(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(example.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let c = out.status.code().unwrap_or(-1);
    assert!(
        c == 0 || c == 2,
        "stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if example.contains("dsp-") && id.is_some() {
        assert_eq!(c, 0, "documented dsp example should pass spawn precheck");
    }
}

#[test]
fn audit_serve_refuses_non_loopback_bind() {
    let o = run(&["serve", "--bind", "0.0.0.0", "--port", "0"]);
    assert_ne!(code(&o), 0, "{}", all(&o));
}

#[test]
fn audit_workbench_serves_interactive_offline_ui() {
    let mut child = bin()
        .args(["serve", "--bind", "127.0.0.1", "--port", "0"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn serve");
    std::thread::sleep(std::time::Duration::from_millis(300));
    let mut stdout = child.stdout.take().unwrap();
    let mut buf = vec![0u8; 512];
    use std::io::Read;
    let n = stdout.read(&mut buf).unwrap_or(0);
    let banner = String::from_utf8_lossy(&buf[..n]).to_string();
    assert!(
        banner.contains("http://127.0.0.1:"),
        "missing listen banner: {banner:?}"
    );
    let url = banner
        .lines()
        .find(|l| l.contains("http://127.0.0.1:"))
        .unwrap()
        .split_whitespace()
        .find(|t| t.starts_with("http://"))
        .unwrap()
        .trim_end_matches('/')
        .to_string();
    let body = http_get(&format!("{url}/"));
    for needle in [
        "DispatchGuard",
        "preflight",
        "gate",
        "ledger",
        "pool",
        "guard-blocks",
        "<script",
        "</script>",
    ] {
        assert!(body.contains(needle), "workbench lacks {needle}");
    }
    let addr = url.trim_start_matches("http://").to_string();
    let out = Command::new("curl")
        .args([
            "-sS",
            "--max-time",
            "5",
            "-X",
            "POST",
            "-H",
            "X-Dispatch-Guard: 1",
            &format!("http://{addr}/api/shutdown"),
        ])
        .output()
        .expect("curl shutdown");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut exited = false;
    for _ in 0..100 {
        if child.try_wait().unwrap().is_some() {
            exited = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    if !exited {
        let _ = child.kill();
    }
    let _ = child.wait();
    assert!(
        exited,
        "serve did not exit gracefully after shutdown request"
    );
}

fn http_get(url: &str) -> String {
    let out = Command::new("curl")
        .args(["-fsS", "--max-time", "5", url])
        .output()
        .expect("curl");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

#[test]
fn audit_gate_decisions_are_recorded_append_only() {
    let td = tempdir().unwrap();
    let sd = td.path().join("state");
    fs::create_dir_all(&sd).unwrap();
    let brief = td.path().join("brief.md");
    fs::write(&brief, common::GOOD).unwrap();
    let out = bin()
        .env("DISPATCH_GUARD_STATE_DIR", &sd)
        .args(["gate", brief.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    let _ = out;
    let path = sd.join("gate-decisions.jsonl");
    assert!(
        path.exists(),
        "gate should append gate-decisions.jsonl under state dir"
    );
    let text = fs::read_to_string(&path).unwrap();
    let line = text.lines().next().expect("at least one decision");
    let v: serde_json::Value = serde_json::from_str(line).unwrap();
    assert_eq!(v["gate"], "gate");
    assert!(v.get("ok").is_some());
    assert!(v.get("at").is_some());
}
