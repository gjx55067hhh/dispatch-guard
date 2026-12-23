//! Coverage for audit-fix code paths: dispatch_token verification and hook
//! token branches, Agent Ratchet manifest validation errors, JSONL writer
//! error paths, and workbench error paths.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use dispatch_guard::config::Config;
use dispatch_guard::token::{looks_like_token, verify_token};
use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha2::Sha256;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use tempfile::tempdir;

const SECRET: &str = "coverage-test-secret";

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

fn sign_payload(secret: &str, payload: &Value) -> String {
    let bytes = serde_json::to_vec(payload).unwrap();
    let b64 = URL_SAFE_NO_PAD.encode(bytes);
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(b64.as_bytes());
    format!(
        "dg_tok_{}.{}",
        b64,
        URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
    )
}

fn token(task: &str, pool: &str, exp_delta: i64, nonce: &str) -> String {
    let n = now();
    sign_payload(
        SECRET,
        &json!({"task_id": task, "pool": pool, "issued_at": n, "expires_at": n + exp_delta, "nonce": nonce}),
    )
}

fn state_with_secret(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join(".dispatch-secret"), format!("{SECRET}\n")).unwrap();
}

#[test]
fn token_verification_covers_every_failure_code() {
    let td = tempdir().unwrap();
    let sd = td.path().join("state");
    state_with_secret(&sd);

    assert!(looks_like_token(" dg_tok_abc"));
    assert!(!looks_like_token("dsp-aaaaaaaa"));

    // malformed shapes
    assert_eq!(
        verify_token("", &sd, None, false).code,
        "TOKEN_INVALID_SIGNATURE"
    );
    assert_eq!(
        verify_token("dg_tok_nodot", &sd, None, false).code,
        "TOKEN_INVALID_SIGNATURE"
    );
    assert_eq!(
        verify_token("dg_tok_.sig", &sd, None, false).code,
        "TOKEN_INVALID_SIGNATURE"
    );
    assert_eq!(
        verify_token("dg_tok_abc.", &sd, None, false).code,
        "TOKEN_INVALID_SIGNATURE"
    );
    // forged signature
    assert_eq!(
        verify_token("dg_tok_abc.def", &sd, None, false).code,
        "TOKEN_INVALID_SIGNATURE"
    );

    // correctly signed but payload is not valid base64 / not JSON
    for raw in ["!!!notb64!!!", &URL_SAFE_NO_PAD.encode(b"not json")] {
        let mut mac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
        mac.update(raw.as_bytes());
        let tok = format!(
            "dg_tok_{}.{}",
            raw,
            URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
        );
        let v = verify_token(&tok, &sd, None, false);
        assert!(!v.ok, "{raw}");
        assert_eq!(v.code, "TOKEN_INVALID_SIGNATURE");
    }

    // pool mismatch in token
    let v = verify_token(
        &token("dsp-9e6d707b", "remote", 600, "n1"),
        &sd,
        None,
        false,
    );
    assert_eq!(v.code, "TOKEN_POOL_MISMATCH");
    // expired
    let v = verify_token(
        &token("dsp-9e6d707b", "subagent", -10, "n2"),
        &sd,
        None,
        false,
    );
    assert_eq!(v.code, "TOKEN_EXPIRED");
    // ledger pool mismatch
    let v = verify_token(
        &token("dsp-9e6d707b", "subagent", 600, "n3"),
        &sd,
        Some("remote"),
        false,
    );
    assert_eq!(v.code, "TOKEN_POOL_MISMATCH");

    // valid, consume, then replay
    let t = token("dsp-9e6d707b", "subagent", 600, "n4");
    let v = verify_token(&t, &sd, Some("subagent"), true);
    assert!(v.ok, "{}", v.detail);
    assert_eq!(v.task_id, "dsp-9e6d707b");
    let v = verify_token(&t, &sd, Some("subagent"), true);
    assert_eq!(v.code, "TOKEN_REPLAYED");
    // state file now exists and is reloaded
    assert!(sd.join("token-guard-state.json").exists());

    // corrupt state file falls back to empty state
    fs::write(sd.join("token-guard-state.json"), "{broken").unwrap();
    let v = verify_token(
        &token("dsp-9e6d707b", "subagent", 600, "n5"),
        &sd,
        None,
        false,
    );
    assert!(v.ok);
    fs::write(sd.join("token-guard-state.json"), "[1,2]").unwrap();
    let v = verify_token(
        &token("dsp-9e6d707b", "subagent", 600, "n6"),
        &sd,
        None,
        true,
    );
    assert!(v.ok);

    // missing secret
    let sd2 = td.path().join("nosecret");
    fs::create_dir_all(&sd2).unwrap();
    if std::env::var_os("DISPATCH_GATEWAY_SECRET").is_none() {
        let v = verify_token(
            &token("dsp-9e6d707b", "subagent", 600, "n7"),
            &sd2,
            None,
            false,
        );
        assert_eq!(v.code, "TOKEN_SECRET_MISSING");
        fs::write(sd2.join(".dispatch-secret"), "  \n").unwrap();
        let v = verify_token(
            &token("dsp-9e6d707b", "subagent", 600, "n8"),
            &sd2,
            None,
            false,
        );
        assert_eq!(v.code, "TOKEN_SECRET_MISSING");
    }
}

#[test]
fn token_secret_from_environment_is_accepted() {
    // Runs in its own process-independent way only if env is unset beforehand.
    let td = tempdir().unwrap();
    let sd = td.path().join("envstate");
    fs::create_dir_all(&sd).unwrap();
    if std::env::var_os("DISPATCH_GATEWAY_SECRET").is_none() {
        std::env::set_var("DISPATCH_GATEWAY_SECRET", SECRET);
        let v = verify_token(
            &token("dsp-9e6d707b", "subagent", 600, "env1"),
            &sd,
            None,
            false,
        );
        std::env::remove_var("DISPATCH_GATEWAY_SECRET");
        assert!(v.ok, "{}", v.detail);
    }
}

fn ledger_rows(path: &Path) {
    fs::write(
        path,
        concat!(
            "{\"id\":\"dsp-9e6d707b\",\"status\":\"open\",\"gate_output\":\"OK\",\"pool\":\"subagent\",\"model\":\"m\",\"taskbook\":\"\"}\n",
            "{\"id\":\"dsp-cccccccc\",\"status\":\"closed\",\"gate_output\":\"OK\",\"pool\":\"subagent\",\"model\":\"m\",\"taskbook\":\"\"}\n",
            "{\"id\":\"dsp-dddddddd\",\"status\":\"open\",\"gate_output\":\"OK\",\"pool\":\"remote\",\"model\":\"m\",\"taskbook\":\"\"}\n"
        ),
    )
    .unwrap();
}

#[test]
fn hook_token_branches_fail_closed() {
    let td = tempdir().unwrap();
    let sd = td.path().join("state");
    state_with_secret(&sd);
    let lp = sd.join("dispatch-ledger.jsonl");
    ledger_rows(&lp);
    let cfg = Config::default();
    let ev = |tok: &str, ledger: &Path| {
        let raw = json!({"tool_name": "spawn_subagent", "tool_input": {"prompt": "do work", "dispatch_token": tok}})
            .to_string();
        dispatch_guard::hook::evaluate(&raw, ledger, &sd, &cfg)
    };

    let (c, v) = ev(
        &token("dsp-9e6d707b", "subagent", 600, "h1"),
        &sd.join("none.jsonl"),
    );
    assert_eq!((c, v["code"].as_str()), (2, Some("LEDGER_MISSING")));

    let dirledger = sd.join("adir");
    fs::create_dir_all(&dirledger).unwrap();
    let (c, v) = ev(&token("dsp-9e6d707b", "subagent", 600, "h2"), &dirledger);
    assert_eq!(c, 2, "{v}");

    let (c, v) = ev("dg_tok_forged.sig", &lp);
    assert_eq!(
        (c, v["code"].as_str()),
        (2, Some("TOKEN_INVALID_SIGNATURE"))
    );

    let (c, v) = ev(&token("dsp-9e6d707b", "subagent", -5, "h3"), &lp);
    assert_eq!((c, v["code"].as_str()), (2, Some("TOKEN_EXPIRED")));

    let (c, v) = ev(&token("", "subagent", 600, "h4"), &lp);
    assert_eq!(
        (c, v["code"].as_str()),
        (2, Some("TOKEN_INVALID_SIGNATURE")),
        "{v}"
    );

    let (c, v) = ev(&token("dsp-eeeeeeee", "subagent", 600, "h5"), &lp);
    assert_eq!((c, v["code"].as_str()), (2, Some("TOKEN_LEDGER_MISMATCH")));

    let (c, v) = ev(&token("dsp-dddddddd", "subagent", 600, "h6"), &lp);
    assert_eq!((c, v["code"].as_str()), (2, Some("TOKEN_POOL_MISMATCH")));

    // closed task fails the spawn precheck even with a valid token
    let (c, v) = ev(&token("dsp-cccccccc", "subagent", 600, "h7"), &lp);
    assert_eq!((c, v["code"].as_str()), (2, Some("SPAWN_PRECHECK_FAILED")));

    // valid token whose prompt already cites the id on the first line
    let tok = token("dsp-9e6d707b", "subagent", 600, "h8");
    let raw = json!({"tool_name": "SpawnSubagent", "tool_input": {"prompt": "dsp-9e6d707b do work", "dispatch_token": tok}}).to_string();
    let (c, v) = dispatch_guard::hook::evaluate(&raw, &lp, &sd, &cfg);
    assert_eq!(c, 0, "{v}");
    // replay of the same token is blocked
    let (c, v) = dispatch_guard::hook::evaluate(&raw, &lp, &sd, &cfg);
    assert_eq!((c, v["code"].as_str()), (2, Some("TOKEN_REPLAYED")));

    // token in the top-level payload field
    let tok = token("dsp-9e6d707b", "subagent", 600, "h9");
    let raw = json!({"tool_name": "spawn", "dispatch_token": tok, "tool_input": {"prompt": "x"}})
        .to_string();
    let (c, v) = dispatch_guard::hook::evaluate(&raw, &lp, &sd, &cfg);
    assert_eq!(c, 0, "{v}");

    // secret missing
    let sd3 = td.path().join("nosecret");
    fs::create_dir_all(&sd3).unwrap();
    let lp3 = sd3.join("dispatch-ledger.jsonl");
    ledger_rows(&lp3);
    if std::env::var_os("DISPATCH_GATEWAY_SECRET").is_none() {
        let raw = json!({"tool_name": "spawn", "tool_input": {"prompt": "x", "dispatch_token": token("dsp-9e6d707b", "subagent", 600, "h10")}}).to_string();
        let (c, v) = dispatch_guard::hook::evaluate(&raw, &lp3, &sd3, &cfg);
        assert_eq!((c, v["code"].as_str()), (2, Some("TOKEN_SECRET_MISSING")));
    }

    // unreadable ledger for id path
    let (c, v) = dispatch_guard::hook::evaluate(
        r#"{"tool_name":"spawn","tool_input":{"prompt":"dsp-9e6d707b go"}}"#,
        &dirledger,
        &sd,
        &cfg,
    );
    assert_eq!(c, 2, "{v}");
}

#[test]
fn spawn_tool_detection_camel_acronym_and_separators() {
    use dispatch_guard::hook::is_spawn_tool;
    for n in [
        "XMLSpawnAgent",
        "spawn",
        "Task",
        "Agent",
        "mcp__spawn_subagent",
        "SpawnHTTPTask",
    ] {
        let _ = is_spawn_tool(n);
    }
    assert!(is_spawn_tool("XMLSpawnAgent"));
    assert!(is_spawn_tool("spawn2Subagent"));
    assert!(!is_spawn_tool("   "));
    assert!(!is_spawn_tool("ReadFile"));
}

fn ratchet_fixture() -> Value {
    serde_json::from_str(
        &fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ratchet-pool-manifest.json"),
        )
        .unwrap(),
    )
    .unwrap()
}

#[test]
fn ratchet_manifest_validation_errors_are_reported() {
    let cfg = Config::default();
    let audit = |m: &Value| dispatch_guard::pool::audit_manifest(m, 0.0, &cfg).0;

    let mut m = ratchet_fixture();
    m["pools"].as_object_mut().unwrap().remove("api");
    assert!(
        audit(&m).iter().any(|f| f.contains("api")),
        "{:?}",
        audit(&m)
    );

    let mut m = ratchet_fixture();
    m["pools"]["api"] = json!({"closed": 0});
    assert!(audit(&m)
        .iter()
        .any(|f| f.contains("缺 total/open") || f.contains("api")));

    let mut m = ratchet_fixture();
    m["pools"]["subagent"]["open"] = json!(5);
    assert!(audit(&m).iter().any(|f| f.contains("len(open_items)")));

    let mut m = ratchet_fixture();
    m["pools"]["remote"]["closed"] = json!(9);
    assert!(audit(&m).iter().any(|f| f.contains("open+closed")));

    let mut m = ratchet_fixture();
    m["pools"]["legacy-x"] = json!({"total": 0, "open": 0, "closed": 0, "open_items": []});
    assert!(audit(&m).iter().any(|f| f.contains("legacy-x")));

    // detection without schema_version / generated_at
    let mut m = ratchet_fixture();
    let o = m.as_object_mut().unwrap();
    o.remove("schema_version");
    o.remove("generated_at");
    assert!(dispatch_guard::pool::is_ratchet_manifest(&m));
    assert!(audit(&m).is_empty(), "{:?}", audit(&m));
    assert!(!dispatch_guard::pool::is_ratchet_manifest(&json!([1])));
}

#[test]
fn jsonl_writer_reports_errors() {
    let td = tempdir().unwrap();
    let f = td.path().join("afile");
    fs::write(&f, "x").unwrap();
    // parent path is a file, so directory creation fails
    assert!(dispatch_guard::jsonl::append_jsonl(&f.join("sub/x.jsonl"), &json!({"a": 1})).is_err());
    // target is a directory, so opening fails
    let d = td.path().join("adir");
    fs::create_dir_all(&d).unwrap();
    assert!(dispatch_guard::jsonl::append_jsonl(&d, &json!({"a": 1})).is_err());
    // parent creation succeeds for new nested dir; relative name without parent also works
    let nested = td.path().join("n1/n2/x.jsonl");
    dispatch_guard::jsonl::append_jsonl(&nested, &json!({"a": 1})).unwrap();
    assert_eq!(fs::read_to_string(&nested).unwrap().lines().count(), 1);
}

#[test]
fn decisions_ledger_limits_and_missing_file() {
    let td = tempdir().unwrap();
    let sd = td.path().join("s");
    assert!(dispatch_guard::decisions::load_recent(&sd, 10).is_empty());
    for i in 0..5 {
        dispatch_guard::decisions::record(&sd, "gate", i % 2 == 0, &[], json!({"i": i})).unwrap();
    }
    let rows = dispatch_guard::decisions::load_recent(&sd, 2);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1]["i"], 4);
    assert!(dispatch_guard::decisions::decisions_path(&sd).ends_with("gate-decisions.jsonl"));
}
