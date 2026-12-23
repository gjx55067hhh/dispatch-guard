mod common;
use common::*;
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::process::Stdio;

fn mcp_session(args: &[&str], calls: &[(&str, Value)]) -> Vec<Value> {
    let mut input =
        String::from("{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"initialize\",\"params\":{}}\n");
    for (i, (name, a)) in calls.iter().enumerate() {
        input.push_str(
            &json!({"jsonrpc":"2.0","id": i + 1, "method":"tools/call","params":{"name": name, "arguments": a}})
                .to_string(),
        );
        input.push('\n');
    }
    input.push_str("\n   \n");
    let mut child = bin()
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let o = child.wait_with_output().unwrap();
    assert_eq!(code(&o), 0, "{}", all(&o));
    stdout(&o)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn payload(msgs: &[Value], id: usize) -> Value {
    let m = msgs.iter().find(|m| m["id"] == id).unwrap();
    serde_json::from_str(m["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
}

#[test]
fn mcp_every_tool_returns_a_verdict() {
    let td = tempfile::tempdir().unwrap();
    let d = td.path();
    let good = fixture("good-brief.md");
    let acc = d.join("acc.md");
    fs::write(&acc, dispatch_guard::demo::GOOD_ACCEPTANCE).unwrap();
    let clo = d.join("closure.md");
    fs::write(&clo, "- [ ] 乙（判时:10:00）\n").unwrap();
    let man = d.join("pool-manifest-x.json");
    fs::write(&man, "{}").unwrap();
    let ledger = d.join("dispatch-ledger.jsonl");
    fs::write(&ledger, "{\"id\":\"dsp-aaaaaaaa\",\"status\":\"open\",\"gate_output\":\"OK\",\"pool\":\"remote\",\"model\":\"m\",\"taskbook\":\"\"}\n").unwrap();
    let export = d.join("spawn-export.json");
    fs::write(
        &export,
        json!({"spawns": [{"session":"s","seq":1,"tool":"subagent.spawn","dispatch_id":null}]})
            .to_string(),
    )
    .unwrap();
    let cexp = d.join("compliance.json");
    fs::write(
        &cexp,
        json!({"dispatches": [], "preflights": []}).to_string(),
    )
    .unwrap();
    let live = d.join("live.log");
    fs::write(&live, "x").unwrap();
    let s = |p: &std::path::Path| p.to_str().unwrap().to_string();

    let calls: Vec<(&str, Value)> = vec![
        (
            "guard_preflight",
            json!({"path": s(&good), "only_check": 1}),
        ),
        ("guard_preflight", json!({"text": GOOD, "only_check": 3})),
        (
            "guard_dispatch_gate",
            json!({"path": s(&good), "channel": "none"}),
        ),
        (
            "guard_dispatch_gate",
            json!({"path": "/nonexistent/zz-brief.md"}),
        ),
        ("guard_dispatch_gate", json!({})),
        ("guard_brief_content", json!({"text": GOOD})),
        ("guard_pack", json!({"text": "# 前端页面"})),
        ("guard_pool_check", json!({"path": s(&man)})),
        ("guard_pool_check", json!({"path": "/nonexistent.json"})),
        ("guard_pool_audit", json!({"dirs": [s(d)], "max_age_h": 48})),
        ("guard_pool_audit", json!({})),
        (
            "guard_spawn_precheck",
            json!({"id": "dsp-aaaaaaaa", "message": "dsp-aaaaaaaa go", "ledger": s(&ledger)}),
        ),
        (
            "guard_spawn_audit",
            json!({"export_path": s(&export), "ledger": s(&ledger), "strict": true}),
        ),
        ("guard_spawn_audit", json!({"export": {"nope": 1}})),
        ("guard_closure", json!({"path": s(&clo), "now": "11:00"})),
        ("guard_closure", json!({"text": "- [x] a", "now": "bad"})),
        ("guard_acceptance", json!({"path": s(&acc)})),
        (
            "guard_liveness",
            json!({"paths": [s(&live)], "max_age": 600}),
        ),
        (
            "guard_liveness",
            json!({"report_text": "23:00 产物 10 字节", "now": "2026-12-07 23:05"}),
        ),
        ("guard_liveness", json!({"report_text": "x"})),
        ("guard_liveness", json!({})),
        ("guard_compliance", json!({"export_path": s(&cexp)})),
        ("guard_ledger_status", json!({"ledger": s(&ledger)})),
        ("guard_preflight", json!({})),
    ];
    let msgs = mcp_session(
        &["mcp", "--ledger", &s(&ledger), "--state-dir", &s(d)],
        &calls,
    );
    assert_eq!(payload(&msgs, 1)["ok"], true);
    assert_eq!(payload(&msgs, 2)["exit_code"], 1);
    assert_eq!(payload(&msgs, 4)["exit_code"], 2);
    assert_eq!(payload(&msgs, 5)["exit_code"], 1);
    assert_eq!(payload(&msgs, 7)["ok"], false);
    assert_eq!(payload(&msgs, 8)["ok"], false);
    assert_eq!(payload(&msgs, 11)["exit_code"], 1);
    assert_eq!(payload(&msgs, 12)["ok"], true);
    assert_eq!(payload(&msgs, 13)["ok"], false);
    assert_eq!(payload(&msgs, 14)["exit_code"], 1);
    assert_eq!(payload(&msgs, 15)["exit_code"], 2);
    assert_eq!(payload(&msgs, 16)["exit_code"], 1);
    assert_eq!(payload(&msgs, 17)["ok"], true);
    assert_eq!(payload(&msgs, 18)["ok"], true);
    assert_eq!(payload(&msgs, 19)["ok"], true);
    assert_eq!(payload(&msgs, 23)["rows"], 1);
    assert_eq!(payload(&msgs, 24)["exit_code"], 1);
    // tool execution errors are reported with isError = true
    let m5 = msgs.iter().find(|m| m["id"] == 5).unwrap();
    assert_eq!(m5["result"]["isError"], true);
}

#[test]
fn cli_text_outputs_and_error_paths() {
    let td = tempfile::tempdir().unwrap();
    let d = td.path();
    let g = fixture("good-brief.md");
    let gs = g.to_str().unwrap();
    for args in [
        vec!["preflight", gs, "--only-check", "1"],
        vec!["brief-content", gs],
        vec![
            "pack", "render", "--kind", "code", "--needs", "frontend", "--pool", "remote",
        ],
        vec!["pack", "self-test"],
    ] {
        let o = run(&args);
        assert_eq!(code(&o), 0, "{args:?}: {}", all(&o));
    }
    let bad = fixture("bad-brief.md");
    let bs = bad.to_str().unwrap();
    let bare = d.join("frontend-brief.md");
    fs::write(&bare, "# 任务书：前端页面\n## 目标\n做前端页面\n").unwrap();
    let bares = bare.to_str().unwrap();
    for args in [
        vec!["brief-content", bs],
        vec!["pack", "check", bares],
        vec!["gate", bs],
        vec!["gate", bs, "--json"],
    ] {
        let o = run(&args);
        assert_eq!(code(&o), 2, "{args:?}: {}", all(&o));
    }
    assert_eq!(code(&run(&["brief-content", "/nonexistent.md"])), 2);
    assert_eq!(code(&run(&["pack", "check", "/nonexistent.md"])), 2);
    assert_eq!(code(&run(&["gate", d.to_str().unwrap()])), 1);
    let bin_file = d.join("bin-brief.md");
    fs::write(&bin_file, [0xff, 0xfe]).unwrap();
    assert_eq!(code(&run(&["preflight", bin_file.to_str().unwrap()])), 1);
    assert_eq!(
        code(&run(&["brief-content", bin_file.to_str().unwrap()])),
        1
    );

    // closure json + default now
    let clo = d.join("c.md");
    fs::write(&clo, "- [ ] a\n").unwrap();
    let o = run(&["closure", clo.to_str().unwrap(), "--json"]);
    assert_eq!(code(&o), 1);
    let j: Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(j["result"]["open"], 1);

    // acceptance json
    let acc = d.join("a.md");
    fs::write(&acc, dispatch_guard::demo::GOOD_ACCEPTANCE).unwrap();
    let o = run(&["acceptance", acc.to_str().unwrap(), "--json"]);
    assert_eq!(code(&o), 0);
    fs::write(&acc, "x").unwrap();
    assert_eq!(
        code(&run(&["acceptance", acc.to_str().unwrap(), "--json"])),
        2
    );

    // liveness json + pid note + bad now
    let live = d.join("l.log");
    fs::write(&live, "x").unwrap();
    assert_eq!(
        code(&run(&[
            "liveness",
            "--json",
            "--pid",
            "999999999",
            live.to_str().unwrap()
        ])),
        0
    );
    let empty = d.join("e.log");
    fs::write(&empty, "").unwrap();
    assert_eq!(code(&run(&["liveness", empty.to_str().unwrap()])), 2);
    let rep = d.join("r.txt");
    fs::write(&rep, "nothing").unwrap();
    assert_eq!(
        code(&run(&[
            "liveness",
            "--report-text-file",
            rep.to_str().unwrap(),
            "--now",
            "yesterday",
            "--json"
        ])),
        1
    );
    assert_eq!(
        code(&run(&[
            "liveness",
            "--report-text-file",
            rep.to_str().unwrap(),
            "--now",
            "2026-12-07 23:05",
            "--json"
        ])),
        2
    );
    assert_eq!(
        code(&run(&[
            "liveness",
            "--report-text-file",
            "/nonexistent",
            "--now",
            "2026-12-07 23:05"
        ])),
        1
    );

    // compliance text
    let ce = d.join("ce.json");
    fs::write(&ce, json!({"window":"w","dispatches":[{"session":"s","seq":2,"tool":"subagent.spawn","brief":"a-brief.md"}],"preflights":[]}).to_string()).unwrap();
    let o = run(&["compliance", "--export", ce.to_str().unwrap()]);
    assert_eq!(code(&o), 0);
    assert!(stdout(&o).contains("ALL"));
    fs::write(&ce, "[]").unwrap();
    assert_eq!(
        code(&run(&["compliance", "--export", ce.to_str().unwrap()])),
        2
    );
    fs::write(&ce, "{bad").unwrap();
    assert_eq!(
        code(&run(&["compliance", "--export", ce.to_str().unwrap()])),
        2
    );

    // drift text list
    let dr = d.join("d.jsonl");
    let drs = dr.to_str().unwrap();
    assert_eq!(
        code(&run(&[
            "drift",
            "--register",
            drs,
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
            drs,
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
    let o = run(&["drift", "--register", drs, "list"]);
    assert!(stdout(&o).contains("open=1"));
    fs::write(&dr, "garbage\n{\"event\":\"weird\"}\n").unwrap();
    let o = run(&["drift", "--register", drs, "list"]);
    assert!(all(&o).contains("损坏"));

    // ledger inspect text + missing
    let lp = d.join("dispatch-ledger.jsonl");
    fs::write(&lp, "{\"id\":\"dsp-1\",\"status\":\"closed\"}\n").unwrap();
    let o = run(&["ledger", "inspect", "--ledger", lp.to_str().unwrap()]);
    assert_eq!(code(&o), 0);
    assert!(stdout(&o).contains("closed=1"));
    let o = run(&[
        "ledger",
        "inspect",
        "--ledger",
        lp.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(code(&o), 0);
    assert_eq!(
        code(&run(&[
            "ledger",
            "inspect",
            "--ledger",
            "/nonexistent.jsonl"
        ])),
        2
    );

    // spawn audit text output, missing ledger tolerated as empty
    let ex = d.join("sx.json");
    fs::write(&ex, json!({"spawns":[{"session":"s","seq":1,"tool":"subagent.send","dispatch_id":null},{"session":null,"seq":2,"tool":"subagent.spawn"}]}).to_string()).unwrap();
    let o = run(&[
        "spawn-audit",
        "--export",
        ex.to_str().unwrap(),
        "--ledger",
        lp.to_str().unwrap(),
    ]);
    assert_eq!(code(&o), 0, "{}", all(&o));
    assert!(stdout(&o).contains("WARN"));
    let o = run(&[
        "spawn-audit",
        "--export",
        ex.to_str().unwrap(),
        "--ledger",
        lp.to_str().unwrap(),
        "--strict",
    ]);
    assert_eq!(code(&o), 2);
    assert_eq!(code(&run(&["spawn-audit", "--self-test"])), 0);

    // spawn precheck missing ledger
    let o = run(&[
        "spawn-precheck",
        "--id",
        "dsp-1",
        "--ledger",
        "/nonexistent.jsonl",
    ]);
    assert_eq!(code(&o), 2);
    assert_eq!(
        code(&run(&[
            "spawn-precheck",
            "--id",
            "dsp-1",
            "--message-file",
            "/nonexistent.txt"
        ])),
        1
    );

    // pool audit text + defaults + corrupt manifest
    let md = d.join("pool-manifests");
    fs::create_dir_all(&md).unwrap();
    fs::write(md.join("a.json"), "{bad").unwrap();
    let o = run(&["pool", "audit", "--dirs", md.to_str().unwrap()]);
    assert_eq!(code(&o), 2);
    assert!(all(&o).contains("解析失败"));
    fs::write(man_path(&md), "{}").unwrap();
    let o = run(&["pool", "audit", "--dirs", md.to_str().unwrap(), "--json"]);
    assert_eq!(code(&o), 2);
    assert_eq!(
        code(&run(&["pool", "check", bin_file.to_str().unwrap()])),
        1
    );
    assert_eq!(
        code(&run(&[
            "pool",
            "init",
            d.join("sub").join("m.json").to_str().unwrap()
        ])),
        1
    );

    // watch loop with max iterations, missing ledger, bad now
    let o = run(&[
        "watch",
        "--ledger",
        lp.to_str().unwrap(),
        "--max-iterations",
        "2",
        "--interval",
        "1",
    ]);
    assert!(stdout(&o).matches("watch ").count() == 2, "{}", all(&o));
    assert_eq!(
        code(&run(&["watch", "--ledger", "/nonexistent.jsonl", "--once"])),
        2
    );
    assert_eq!(
        code(&run(&[
            "watch",
            "--ledger",
            lp.to_str().unwrap(),
            "--once",
            "--now",
            "bad"
        ])),
        1
    );

    // demo default dir + json
    let o = run(&["demo", "--json", "--dir", d.join("demo").to_str().unwrap()]);
    assert_eq!(code(&o), 0, "{}", all(&o));
}

fn man_path(md: &std::path::Path) -> std::path::PathBuf {
    md.join("pool-manifest-b.json")
}

#[test]
fn watch_uses_stage_file_and_flags_missing_signal() {
    let td = tempfile::tempdir().unwrap();
    let d = td.path();
    let lp = d.join("dispatch-ledger.jsonl");
    fs::write(
        &lp,
        concat!(
            "{\"event\":\"open\",\"id\":\"dsp-aaaaaaaa\",\"pool\":\"remote\",\"model\":\"m\"}\n",
            "{\"event\":\"amend\",\"id\":\"dsp-aaaaaaaa\",\"amendment\":{\"taskbook\":\"x-brief.md\"}}\n",
            "{\"event\":\"weird\",\"id\":\"dsp-aaaaaaaa\"}\n",
            "{\"id\":\"dsp-bbbbbbbb\",\"status\":\"open\"}\n"
        ),
    )
    .unwrap();
    let stage = d.join("stage");
    fs::create_dir_all(&stage).unwrap();
    fs::write(stage.join("dsp-aaaaaaaa-stage.md"), "progress").unwrap();
    let l = dispatch_guard::ledger::Ledger::load(&lp).unwrap();
    assert_eq!(
        l.get("dsp-aaaaaaaa").unwrap()["amendments"][0]["taskbook"],
        "x-brief.md"
    );
    assert_eq!(l.malformed.len(), 1);
    let now = dispatch_guard::timeutil::now_local();
    let (c, v) = dispatch_guard::watch::check(&lp, now, 10.0, Some(&stage)).unwrap();
    assert_eq!(c, 2); // malformed line -> exit 2
    let rows = v["open_rows"].as_array().unwrap();
    let a = rows.iter().find(|r| r["id"] == "dsp-aaaaaaaa").unwrap();
    assert_eq!(a["signal_source"], "stage file mtime");
    assert_eq!(a["silent"], false);
    let b = rows.iter().find(|r| r["id"] == "dsp-bbbbbbbb").unwrap();
    assert_eq!(b["silent"], true);
    assert!(dispatch_guard::watch::check(&d.join("none.jsonl"), now, 10.0, None).is_err());
}

#[test]
fn hook_explicit_dispatch_id_and_missing_ledger() {
    let td = tempfile::tempdir().unwrap();
    let d = td.path();
    let lp = d.join("dispatch-ledger.jsonl");
    fs::write(&lp, "{\"id\":\"dsp-aaaaaaaa\",\"status\":\"open\",\"gate_output\":\"OK\",\"pool\":\"remote\",\"model\":\"m\",\"taskbook\":\"\"}\n").unwrap();
    let cfg = dispatch_guard::config::Config::default();
    let (c, v) = dispatch_guard::hook::evaluate(
        r#"{"name":"Task","arguments":{"prompt":"do work","dispatch_id":"dsp-aaaaaaaa"}}"#,
        &lp,
        d,
        &cfg,
    );
    assert_eq!(c, 0, "{v}");
    let (c, v) = dispatch_guard::hook::evaluate(
        r#"{"tool_name":"spawn","tool_input":{}}"#,
        &d.join("none.jsonl"),
        d,
        &cfg,
    );
    assert_eq!(c, 2);
    assert_eq!(v["code"], "BARE_SPAWN_BLOCKED");
    let (c, v) = dispatch_guard::hook::evaluate(
        r#"{"tool_name":"spawn","tool_input":{"prompt":"dsp-aaaaaaaa go"}}"#,
        &d.join("none.jsonl"),
        d,
        &cfg,
    );
    assert_eq!(c, 2);
    assert_eq!(v["code"], "LEDGER_MISSING");
    assert!(dispatch_guard::hook::default_ledger(d).ends_with("dispatch-ledger.jsonl"));
}

#[test]
fn time_parsing_and_formatting() {
    use dispatch_guard::timeutil::*;
    let m = parse_minute("2026-12-23T10:05:30").unwrap();
    assert_eq!(m.format(), "2026-12-23 10:05");
    assert_eq!(m.format_hm(), "10:05");
    assert!(parse_minute("2026-13-23 10:05").is_none());
    assert!(parse_minute("garbage").is_none());
    assert_eq!(parse_hm("23:59"), Some((23, 59)));
    assert!(parse_hm("24:00").is_none());
    assert_eq!(
        civil_from_days(days_from_civil(1999, 12, 31)),
        (1999, 12, 31)
    );
    assert_eq!(civil_from_days(days_from_civil(2000, 2, 29)), (2000, 2, 29));
    assert!(!now_stamp().is_empty());
    assert!(unix_now() > 1_700_000_000.0);
}

#[test]
fn config_loading_paths() {
    use dispatch_guard::config::Config;
    let td = tempfile::tempdir().unwrap();
    let p = td.path().join("c.toml");
    fs::write(&p, "pools = [\"a\", \"b\"]\ncode_pool = \"b\"\n").unwrap();
    let c = Config::load(&p).unwrap();
    assert_eq!(c.code_pool, "b");
    assert!(Config::resolve(Some(&p)).is_ok());
    assert!(Config::resolve(Some(&td.path().join("none.toml"))).is_err());
    assert!(Config::from_toml("code_pool = \"zzz\"").is_err());
    let mut c = Config::default();
    c.packs.insert("custom".into(), Default::default());
    assert!(c.packs().contains_key("custom"));
}

#[test]
fn text_helpers() {
    use dispatch_guard::text::*;
    assert_eq!(clen("汉字ab"), 4);
    assert_eq!(cslice("汉字ab", 1), "汉");
    assert_eq!(cslice("ab", 10), "ab");
    assert_eq!(normalize("a\r\nb\rc"), "a\nb\nc");
    assert_eq!(
        section("## 目标\n x \n## 结束\ny", "目标").as_deref(),
        Some("x")
    );
    assert!(section("none", "目标").is_none());
    assert!(section_start("## 附件\n", "附件").is_some());
}
