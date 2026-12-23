mod common;
use common::*;
use dispatch_guard::config::Config;
use dispatch_guard::gate::{dispatch_gate, GateOptions};
use dispatch_guard::ledger::Ledger;
use dispatch_guard::preflight::preflight;
use std::fs;

#[test]
fn adversarial_unicode_and_huge_inputs_do_not_panic() {
    let cfg = Config::default();
    for t in [
        "",
        "\u{0}",
        "𝔘𝔫𝔦𝔠𝔬𝔡𝔢 §",
        &"目标".repeat(50_000),
        "\r\n## 目标\r\n",
        "🙂".repeat(3000).as_str(),
    ] {
        let _ = preflight(t, Some("browser"), &cfg);
        let _ = dispatch_guard::brief::brief_content(t);
        let _ = dispatch_guard::pack::pack_check(t, &cfg);
        let _ = dispatch_guard::acceptance::acceptance(t);
        let _ = dispatch_guard::closure::closure_check(t, (12, 0));
    }
}

#[test]
fn adversarial_crlf_taskbook_still_parsed() {
    let t = GOOD.replace('\n', "\r\n");
    let v = preflight(&t, None, &Config::default());
    assert!(v.ok, "{:?}", v.findings);
}

#[test]
fn adversarial_binary_taskbook_is_io_error_not_panic() {
    let td = tempfile::tempdir().unwrap();
    let p = td.path().join("bin-brief.md");
    fs::write(&p, [0xff, 0xfe, 0x00, 0x80]).unwrap();
    let o = run(&["gate", p.to_str().unwrap()]);
    assert_eq!(code(&o), 1, "{}", all(&o));
    let v = dispatch_gate(&p, &GateOptions::default(), &Config::default());
    assert!(!v.ok);
}

#[test]
fn adversarial_directory_as_taskbook() {
    let td = tempfile::tempdir().unwrap();
    let o = run(&["preflight", td.path().to_str().unwrap()]);
    assert_eq!(code(&o), 1, "{}", all(&o));
}

#[test]
fn adversarial_ledger_wrong_types_do_not_panic() {
    let td = tempfile::tempdir().unwrap();
    let p = td.path().join("l.jsonl");
    fs::write(&p, "{\"id\": 5}\n{\"id\": \"dsp-1\", \"status\": 3, \"amendments\": \"x\", \"a2a\": 7}\n{\"event\": \"bind\"}\n").unwrap();
    let l = Ledger::load(&p).unwrap();
    let _ = dispatch_guard::spawn::spawn_precheck("dsp-1", "dsp-1", &l);
    let _ = dispatch_guard::spawn::spawn_audit(&[serde_json::json!({"tool": 1})], &l, true);
}

#[test]
fn adversarial_pool_manifest_wrong_shapes() {
    let cfg = Config::default();
    for v in [
        serde_json::json!(null),
        serde_json::json!([]),
        serde_json::json!({"pools": [], "open_items": "x", "assignments": 3}),
        serde_json::json!({"pools": {"subagent": "busy"}, "open_items": [1, null]}),
    ] {
        let e = dispatch_guard::pool::pool_check(&v, &cfg);
        assert!(!e.is_empty());
    }
}

#[test]
fn adversarial_config_file_errors_exit_1() {
    let td = tempfile::tempdir().unwrap();
    let c = td.path().join("bad.toml");
    fs::write(&c, "pools = [").unwrap();
    let o = run(&[
        "--config",
        c.to_str().unwrap(),
        "preflight",
        fixture("good-brief.md").to_str().unwrap(),
    ]);
    assert_eq!(code(&o), 1, "{}", all(&o));
}
