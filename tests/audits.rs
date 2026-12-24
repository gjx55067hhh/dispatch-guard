mod common;
use common::*;
use dispatch_guard::acceptance::acceptance;
use dispatch_guard::closure::closure_check;
use dispatch_guard::compliance::compliance;
use dispatch_guard::drift::DriftRegister;
use dispatch_guard::liveness::{last_step_evidence, liveness_paths};
use serde_json::json;
use std::fs;

// ---------- closure ----------
#[test]
fn closure_counts_and_exit_codes() {
    let text = "- [x] 甲（证据 e）\n- [ ] 乙（判时:10:00）\n- [ ] 丙\nnot an item\n";
    let r = closure_check(text, (9, 0));
    assert_eq!((r.open, r.done, r.overdue), (2, 1, 0));
    assert_eq!(r.exit_code(), 1);
    let r = closure_check(text, (10, 30));
    assert_eq!(r.overdue, 1);
    assert_eq!(r.exit_code(), 2);
    let r = closure_check("- [X] 甲\n- [x] 乙\n", (23, 59));
    assert_eq!(r.exit_code(), 0);
    // due exactly now is not yet overdue (source: now > due)
    let r = closure_check("- [ ] 乙（判时：10:00）\n", (10, 0));
    assert_eq!(r.exit_code(), 1);
}

#[test]
fn cli_closure_exit_codes() {
    let td = tempfile::tempdir().unwrap();
    let p = td.path().join("ledger.md");
    fs::write(&p, "- [ ] 乙（判时:10:00）\n").unwrap();
    assert_eq!(
        code(&run(&["closure", p.to_str().unwrap(), "--now", "09:00"])),
        1
    );
    assert_eq!(
        code(&run(&["closure", p.to_str().unwrap(), "--now", "11:00"])),
        2
    );
    fs::write(&p, "- [x] 乙\n").unwrap();
    assert_eq!(code(&run(&["closure", p.to_str().unwrap()])), 0);
    assert_eq!(code(&run(&["closure", "/nonexistent.md"])), 3);
    assert_eq!(
        code(&run(&["closure", p.to_str().unwrap(), "--now", "99:99"])),
        3
    );
}

// ---------- acceptance ----------
const ACC_OK: &str = "总数对账：声明总数 3 件，实际清单独立去重 2 件。\nEXP-07 缺失，清单中无此文件。\nBK-02.zip 重复登记，按一件计。\n产物 3602747B，ffprobe 实测通过，组装完成。\n不合格项：EXP-07, BK-02.zip\n裁决：不合格，差异 2 条\n";

#[test]
fn acceptance_good_report_passes() {
    let r = acceptance(ACC_OK);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
}

#[test]
fn acceptance_legacy_pass_form() {
    let r = acceptance("总数 2 件，实际清单 2 件，一致。\n不合格项：无\n");
    assert!(r.failures.is_empty(), "{:?}", r.failures);
}

#[test]
fn acceptance_prose_tokens_rejected() {
    let t = ACC_OK.replace("不合格项：EXP-07, BK-02.zip", "不合格项：总数、通过数");
    let r = acceptance(t.as_str());
    assert!(
        r.failures
            .iter()
            .any(|(i, m)| i == "①" && m.contains("总数")),
        "{:?}",
        r.failures
    );
}

#[test]
fn acceptance_last_line_must_be_verdict() {
    let r = acceptance("总数 2 实际清单 2\n完\n");
    assert!(r.failures.iter().any(|(i, _)| i == "①"));
    let r = acceptance("\n\n");
    assert!(!r.failures.is_empty());
}

#[test]
fn acceptance_missing_total_reconciliation() {
    let t = "EXP-07 缺失。\n不合格项：EXP-07\n";
    let r = acceptance(t);
    assert!(r.failures.iter().any(|(i, _)| i == "②"), "{:?}", r.failures);
}

#[test]
fn acceptance_derived_mismatch_requires_total_token() {
    let t = "总数 3 实际清单 3。\n通过率 90% 与明细不符。\nEXP-07 缺失。\n不合格项：EXP-07\n";
    let r = acceptance(t);
    assert!(
        r.failures
            .iter()
            .any(|(i, m)| i == "②" && m.contains("总数不符")),
        "{:?}",
        r.failures
    );
    let t = t.replace("不合格项：EXP-07", "不合格项：EXP-07、总数不符");
    let r = acceptance(&t);
    assert!(
        !r.failures.iter().any(|(i, _)| i == "②"),
        "{:?}",
        r.failures
    );
}

#[test]
fn acceptance_template_n_must_equal_token_count() {
    let t = ACC_OK.replace("差异 2 条", "差异 3 条");
    let r = acceptance(&t);
    assert!(r.failures.iter().any(|(i, _)| i == "②"), "{:?}", r.failures);
}

#[test]
fn acceptance_duplicate_registration_must_be_in_verdict() {
    let t = ACC_OK
        .replace("不合格项：EXP-07, BK-02.zip", "不合格项：EXP-07")
        .replace("差异 2 条", "差异 1 条");
    let r = acceptance(&t);
    assert!(
        r.failures
            .iter()
            .any(|(i, m)| i == "③" && m.contains("BK-02")),
        "{:?}",
        r.failures
    );
}

#[test]
fn acceptance_token_without_body_enumeration() {
    let t = ACC_OK.replace("EXP-07 缺失，清单中无此文件。\n", "");
    let r = acceptance(&t);
    assert!(
        r.failures
            .iter()
            .any(|(i, m)| i == "④" && m.contains("EXP-07")),
        "{:?}",
        r.failures
    );
}

#[test]
fn acceptance_completion_claim_needs_bytes_and_content_check() {
    let base = "总数 2 实际清单 2。\n";
    let r = acceptance(&format!("{base}计划已定版落盘。\n不合格项：无\n"));
    assert!(
        r.failures
            .iter()
            .any(|(i, m)| i == "⑤" && m.contains("字节")),
        "{:?}",
        r.failures
    );
    let r = acceptance(&format!(
        "{base}seg07 过门、全 7 段完成，产物 1200 字节。\n不合格项：无\n"
    ));
    assert!(
        r.failures
            .iter()
            .any(|(i, m)| i == "⑤" && m.contains("内容检")),
        "{:?}",
        r.failures
    );
    let r = acceptance(&format!(
        "{base}生成成功，首帧目视正常，460 帧，18.40 秒，产物 99KB。\n不合格项：无\n"
    ));
    assert!(
        r.failures
            .iter()
            .any(|(i, m)| i == "⑤" && m.contains("内容检")),
        "{:?}",
        r.failures
    );
    let r = acceptance(&format!(
        "{base}已交付，产物 99KB，抽帧核过，但待终审。\n不合格项：无\n"
    ));
    assert!(
        r.failures
            .iter()
            .any(|(i, m)| i == "⑤" && m.contains("终审")),
        "{:?}",
        r.failures
    );
    let r = acceptance(&format!(
        "{base}已交付，产物 99KB，抽帧核过。\n不合格项：无\n"
    ));
    assert!(r.failures.is_empty(), "{:?}", r.failures);
}

#[test]
fn cli_acceptance_exit_codes() {
    let td = tempfile::tempdir().unwrap();
    let p = td.path().join("r.md");
    fs::write(&p, ACC_OK).unwrap();
    assert_eq!(code(&run(&["acceptance", p.to_str().unwrap()])), 0);
    fs::write(&p, "nothing").unwrap();
    assert_eq!(code(&run(&["acceptance", p.to_str().unwrap()])), 2);
    assert_eq!(code(&run(&["acceptance", "/nonexistent"])), 1);
    assert_eq!(code(&run(&["acceptance"])), 1);
}

// ---------- liveness ----------
#[test]
fn liveness_paths_missing_empty_stale() {
    let td = tempfile::tempdir().unwrap();
    let fresh = td.path().join("fresh.log");
    fs::write(&fresh, "data").unwrap();
    let empty = td.path().join("empty.log");
    fs::write(&empty, "").unwrap();
    let stale = td.path().join("stale.log");
    fs::write(&stale, "data").unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(1000);
    fs::File::options()
        .write(true)
        .open(&stale)
        .unwrap()
        .set_modified(old)
        .unwrap();
    assert!(liveness_paths(std::slice::from_ref(&fresh), 120.0, None).is_empty());
    let d = liveness_paths(&[empty, stale, td.path().join("nope")], 120.0, None);
    assert_eq!(d.len(), 3, "{d:?}");
    // directory uses newest file: make fresh unambiguously the newest entry,
    // since file systems with fine timestamps order empty after fresh.
    let newer = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    fs::File::options()
        .write(true)
        .open(&fresh)
        .unwrap()
        .set_modified(newer)
        .unwrap();
    assert!(liveness_paths(&[td.path().to_path_buf()], 120.0, None).is_empty());
}

#[test]
fn liveness_report_step_evidence() {
    let now = dispatch_guard::timeutil::parse_minute("2026-12-07 23:41").unwrap();
    let (t, _) = last_step_evidence("23:30 产物 1200 字节落盘。23:50 之后的条目。", now);
    assert_eq!(t.map(|m| m.format_hm()), Some("23:30".into()));
    let (t, _) = last_step_evidence("23:40 无产物，10 秒前有活动。", now);
    assert!(t.is_none());
    let (t, _) = last_step_evidence("在代码工作区，33 分钟。", now);
    assert!(t.is_none());
}

#[test]
fn cli_liveness_modes() {
    let td = tempfile::tempdir().unwrap();
    let f = td.path().join("o.log");
    fs::write(&f, "x").unwrap();
    assert_eq!(code(&run(&["liveness", f.to_str().unwrap()])), 0);
    assert_eq!(code(&run(&["liveness"])), 1);
    let r = td.path().join("r.txt");
    fs::write(&r, "23:00 日志显示产物 10 字节").unwrap();
    let o = run(&[
        "liveness",
        "--report-text-file",
        r.to_str().unwrap(),
        "--now",
        "2026-12-07 23:41",
    ]);
    assert_eq!(code(&o), 2, "{}", all(&o));
    let o = run(&[
        "liveness",
        "--report-text-file",
        r.to_str().unwrap(),
        "--now",
        "2026-12-07 23:10",
    ]);
    assert_eq!(code(&o), 0, "{}", all(&o));
    let o = run(&["liveness", "--report-text-file", r.to_str().unwrap()]);
    assert_eq!(code(&o), 1);
}

// ---------- compliance ----------
#[test]
fn compliance_rates_first_follow_split() {
    let data = json!({"window": "w",
      "dispatches": [
        {"session": "s1", "seq": 5, "tool": "subagent.spawn", "brief": "a-brief.md"},
        {"session": "s1", "seq": 9, "tool": "subagent.send", "brief": "a-brief.md"},
        {"session": "s2", "seq": 2, "tool": "chat.send_message", "brief": null},
        {"session": "s2", "seq": 3, "tool": "browser.browse", "brief": "b-brief.md"}],
      "preflights": [{"session": "s1", "seq": 4, "brief": "a-brief.md"},
                     {"session": "s2", "seq": 7, "brief": "b-brief.md"}]});
    let out = compliance(&data).unwrap();
    let g = &out["groups"];
    assert_eq!(g["ALL|all"]["n"], 4);
    assert_eq!(g["ALL|all"]["cites"], 3);
    assert_eq!(g["ALL|all"]["full"], 2); // b-brief preflight happened after dispatch
    assert_eq!(g["ALL|follow"]["n"], 1);
    assert_eq!(g["s2|first"]["full"], 0);
    assert!(compliance(&json!({"dispatches": []})).is_err());
}

#[test]
fn cli_compliance() {
    let td = tempfile::tempdir().unwrap();
    let p = td.path().join("e.json");
    fs::write(&p, json!({"dispatches": [], "preflights": []}).to_string()).unwrap();
    assert_eq!(
        code(&run(&[
            "compliance",
            "--export",
            p.to_str().unwrap(),
            "--json"
        ])),
        0
    );
    assert_eq!(code(&run(&["compliance", "--export", "/none.json"])), 2);
}

// ---------- drift ----------
#[test]
fn drift_register_lifecycle() {
    let td = tempfile::tempdir().unwrap();
    let p = td.path().join("drift.jsonl");
    let mut d = DriftRegister::load(&p).unwrap();
    assert!(!d.check_fix("end-a", "item-x").0);
    d.add("item-x", "end-a", "end-b", "").unwrap();
    assert!(d.check_fix("end-a", "item-x").0);
    assert!(!d.check_fix("end-b", "item-x").0);
    assert_eq!(d.open_items().len(), 1);
    assert!(d.close("item-x", "").is_err());
    assert!(d.close("unknown", "evidence").is_err());
    d.close("item-x", "synced, diff clean").unwrap();
    assert!(d.check_fix("end-a", "item-x").0);
    assert_eq!(d.open_items().len(), 0);
    let d2 = DriftRegister::load(&p).unwrap();
    assert_eq!(d2.open_items().len(), 0);
}

#[test]
fn cli_drift_exit_codes() {
    let td = tempfile::tempdir().unwrap();
    let p = td.path().join("d.jsonl");
    let r = p.to_str().unwrap();
    assert_eq!(
        code(&run(&[
            "drift",
            "--register",
            r,
            "check-fix",
            "--end",
            "a",
            "--item",
            "x"
        ])),
        2
    );
    assert_eq!(
        code(&run(&[
            "drift",
            "--register",
            r,
            "add",
            "--item",
            "x",
            "--fix-end",
            "a",
            "--sync-end",
            "b"
        ])),
        0
    );
    assert_eq!(
        code(&run(&[
            "drift",
            "--register",
            r,
            "check-fix",
            "--end",
            "a",
            "--item",
            "x"
        ])),
        0
    );
    let o = run(&["drift", "--register", r, "list", "--json"]);
    let j: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(j["open"], 1);
    assert_eq!(
        code(&run(&["drift", "--register", r, "close", "--item", "x"])),
        2
    );
    assert_eq!(
        code(&run(&[
            "drift",
            "--register",
            r,
            "close",
            "--item",
            "x",
            "--evidence",
            "ok synced"
        ])),
        0
    );
}
