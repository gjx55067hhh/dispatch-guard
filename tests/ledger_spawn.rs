mod common;
use common::*;
use dispatch_guard::ledger::Ledger;
use dispatch_guard::spawn::{spawn_audit, spawn_precheck};
use serde_json::json;
use std::fs;

fn ledger_text(rows: &[serde_json::Value]) -> String {
    rows.iter()
        .map(|r| serde_json::to_string(r).unwrap() + "\n")
        .collect()
}

fn setup() -> (tempfile::TempDir, std::path::PathBuf) {
    let td = tempfile::tempdir().unwrap();
    let book = td.path().join("good-brief-1.md");
    fs::write(&book, "x").unwrap();
    let good = json!({"id": "dsp-aaaaaaaa", "status": "open", "gate_output": "OK: 过门",
        "pool": "remote", "model": "model-r", "kind": "code", "taskbook": book.to_str().unwrap(),
        "title": "好单", "a2a": {"state": "TASK_STATE_SUBMITTED"}});
    let mut closed = good.clone();
    closed["id"] = json!("dsp-bbbbbbbb");
    closed["status"] = json!("closed");
    let mut nopool = good.clone();
    nopool["id"] = json!("dsp-cccccccc");
    nopool["pool"] = json!("");
    let ledger = td.path().join("dispatch-ledger.jsonl");
    fs::write(&ledger, ledger_text(&[good, closed, nopool])).unwrap();
    (td, ledger)
}

fn load(p: &std::path::Path) -> Ledger {
    Ledger::load(p).unwrap()
}

#[test]
fn precheck_green_and_red_cases() {
    let (_td, lp) = setup();
    let l = load(&lp);
    assert!(spawn_precheck(
        "dsp-aaaaaaaa",
        "dispatch_id: dsp-aaaaaaaa\n执行 good-brief-1.md",
        &l
    )
    .is_empty());
    let e = spawn_precheck(
        "dsp-dddddddd",
        "dispatch_id: dsp-dddddddd\n执行 good-brief-1.md",
        &l,
    );
    assert!(e.iter().any(|x| x.contains("不在台账")), "{e:?}");
    let e = spawn_precheck(
        "dsp-bbbbbbbb",
        "dispatch_id: dsp-bbbbbbbb\n执行 good-brief-1.md",
        &l,
    );
    assert!(e.iter().any(|x| x.contains("非 open")), "{e:?}");
    let e = spawn_precheck(
        "dsp-cccccccc",
        "dispatch_id: dsp-cccccccc\n执行 good-brief-1.md",
        &l,
    );
    assert!(e.iter().any(|x| x.contains("pool/model")), "{e:?}");
    let e = spawn_precheck("dsp-aaaaaaaa", "执行 good-brief-1.md\ndsp-aaaaaaaa", &l);
    assert!(e.iter().any(|x| x.contains("首行")), "{e:?}");
    let e = spawn_precheck(
        "dsp-aaaaaaaa",
        "dispatch_id: dsp-aaaaaaaa\n执行 other-brief.md",
        &l,
    );
    assert!(e.iter().any(|x| x.contains("不符")), "{e:?}");
}

#[test]
fn precheck_gate_not_ok_audit_on_subagent_and_missing_book() {
    let td = tempfile::tempdir().unwrap();
    let lp = td.path().join("l.jsonl");
    fs::write(&lp, ledger_text(&[
        json!({"id": "dsp-00000001", "status": "open", "gate_output": "FAIL: x", "pool": "remote", "model": "m", "taskbook": ""}),
        json!({"id": "dsp-00000002", "status": "open", "gate_output": "OK", "pool": "subagent", "model": "m", "kind": "audit", "taskbook": ""}),
        json!({"id": "dsp-00000003", "status": "open", "gate_output": "OK", "pool": "remote", "model": "m", "taskbook": "/nope/zz-brief.md"}),
    ])).unwrap();
    let l = load(&lp);
    assert!(spawn_precheck("dsp-00000001", "dsp-00000001 go", &l)
        .iter()
        .any(|x| x.contains("gate_output")));
    assert!(spawn_precheck("dsp-00000002", "dsp-00000002 go", &l)
        .iter()
        .any(|x| x.contains("独立审计")));
    assert!(spawn_precheck("dsp-00000003", "dsp-00000003 go", &l)
        .iter()
        .any(|x| x.contains("任务书文件不存在")));
}

#[test]
fn amendment_brief_names_are_accepted() {
    let td = tempfile::tempdir().unwrap();
    let lp = td.path().join("l.jsonl");
    fs::write(&lp, ledger_text(&[json!({"id": "dsp-00000004", "status": "open", "gate_output": "OK",
        "pool": "remote", "model": "m", "taskbook": "", "amendments": [{"taskbook": "/x/fixed-brief-2.md"}]})])).unwrap();
    let l = load(&lp);
    assert!(spawn_precheck("dsp-00000004", "dsp-00000004 执行 fixed-brief-2.md", &l).is_empty());
}

#[test]
fn event_style_ledger_is_folded() {
    let td = tempfile::tempdir().unwrap();
    let lp = td.path().join("events.jsonl");
    fs::write(&lp, ledger_text(&[
        json!({"event": "open", "id": "dsp-eeeeeeee", "status": "open", "gate_output": "OK", "pool": "remote", "model": "m", "taskbook": ""}),
        json!({"event": "bind", "id": "dsp-eeeeeeee", "worker_id": "w1"}),
        json!({"event": "report", "id": "dsp-eeeeeeee", "note": "halfway"}),
        json!({"event": "open", "id": "dsp-ffffffff", "status": "open", "gate_output": "OK", "pool": "api", "model": "m", "taskbook": ""}),
        json!({"event": "close", "id": "dsp-ffffffff", "evidence": "done with evidence"}),
    ])).unwrap();
    let l = load(&lp);
    let a = l.get("dsp-eeeeeeee").unwrap();
    assert_eq!(a["worker_id"], "w1");
    assert_eq!(a["status"], "open");
    assert_eq!(a["a2a"]["state"], "TASK_STATE_WORKING");
    assert_eq!(l.get("dsp-ffffffff").unwrap()["status"], "closed");
    assert_eq!(
        l.get("dsp-ffffffff").unwrap()["a2a"]["state"],
        "TASK_STATE_COMPLETED"
    );
    assert!(spawn_precheck("dsp-ffffffff", "dsp-ffffffff go", &l)
        .iter()
        .any(|x| x.contains("非 open")));
}

#[test]
fn malformed_ledger_lines_are_reported_not_ignored() {
    let td = tempfile::tempdir().unwrap();
    let lp = td.path().join("l.jsonl");
    fs::write(
        &lp,
        "{\"id\": \"dsp-1\", \"status\": \"open\"}\n{broken\n[1,2]\n",
    )
    .unwrap();
    let l = load(&lp);
    assert_eq!(l.malformed.len(), 2);
    let o = run(&["ledger", "inspect", "--ledger", lp.to_str().unwrap()]);
    assert_eq!(code(&o), 2, "{}", all(&o));
}

#[test]
fn audit_bare_spawns_and_warn_buckets() {
    let ledger_rows = json!({"dsp-aaaaaaaa": {"id": "dsp-aaaaaaaa", "title": "好单",
        "taskbook": "/x/good-brief-1.md", "status": "closed",
        "amendments": [{"taskbook": "/x/good-brief-2.md"}]}});
    let mut l = Ledger::default();
    for (k, v) in ledger_rows.as_object().unwrap() {
        l.rows.insert(k.clone(), v.clone());
    }
    let green = json!([{"session": "s1", "seq": 1, "at": "t", "tool": "subagent.spawn",
        "dispatch_id": "dsp-aaaaaaaa", "brief": "good-brief-2.md"}]);
    let sp = |v: &serde_json::Value| v.as_array().unwrap().clone();
    assert!(spawn_audit(&sp(&green), &l, false).fails.is_empty());

    let mut red = green.clone();
    red[0]["dispatch_id"] = json!(null);
    assert!(!spawn_audit(&sp(&red), &l, false).fails.is_empty());
    let mut red = green.clone();
    red[0]["dispatch_id"] = json!("dsp-bbbbbbbb");
    assert!(!spawn_audit(&sp(&red), &l, false).fails.is_empty());
    let mut red = green.clone();
    red[0]["brief"] = json!("other-brief.md");
    assert!(!spawn_audit(&sp(&red), &l, false).fails.is_empty());

    let mut b = green.clone();
    b[0]["tool"] = json!("browser.browse");
    b[0]["dispatch_id"] = json!(null);
    let r = spawn_audit(&sp(&b), &l, false);
    assert!(r.fails.is_empty() && r.warns.len() == 1);
    assert!(!spawn_audit(&sp(&b), &l, true).fails.is_empty());

    let mut n = green.clone();
    n[0]["session"] = json!(null);
    n[0]["dispatch_id"] = json!(null);
    let r = spawn_audit(&sp(&n), &l, false);
    assert!(r.fails.is_empty() && r.warns.len() == 1);
    // ledger row referenced -> not unreferenced
    assert!(spawn_audit(&sp(&green), &l, false).unreferenced.is_empty());
    assert_eq!(spawn_audit(&[], &l, false).unreferenced.len(), 1);
}

#[test]
fn cli_spawn_commands() {
    let (td, lp) = setup();
    let o = run(&[
        "spawn-precheck",
        "--id",
        "dsp-aaaaaaaa",
        "--message",
        "dsp-aaaaaaaa 执行 good-brief-1.md",
        "--ledger",
        lp.to_str().unwrap(),
    ]);
    assert_eq!(code(&o), 0, "{}", all(&o));
    let mf = td.path().join("msg.txt");
    fs::write(&mf, "no id here").unwrap();
    let o = run(&[
        "spawn-precheck",
        "--id",
        "dsp-aaaaaaaa",
        "--message-file",
        mf.to_str().unwrap(),
        "--ledger",
        lp.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(code(&o), 2, "{}", all(&o));

    let ex = td.path().join("export.json");
    fs::write(&ex, json!({"window": "t", "spawns": [
        {"session": "s", "seq": 1, "at": "t", "tool": "subagent.spawn", "dispatch_id": null, "brief": null}
    ]}).to_string()).unwrap();
    let o = run(&[
        "spawn-audit",
        "--export",
        ex.to_str().unwrap(),
        "--ledger",
        lp.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(code(&o), 2, "{}", all(&o));
    let j: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(j["fails"].as_array().unwrap().len(), 1);
    let o = run(&["spawn-audit", "--export", "/nonexistent.json"]);
    assert_eq!(code(&o), 2);
    fs::write(&ex, "{\"window\": 1}").unwrap();
    let o = run(&["spawn-audit", "--export", ex.to_str().unwrap()]);
    assert_eq!(code(&o), 2);
    let o = run(&["spawn-audit", "self-test"]);
    assert_eq!(code(&o), 0, "{}", all(&o));
}
