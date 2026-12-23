mod common;
use common::*;
use std::fs;
use std::io::Write;
use std::process::Stdio;

fn with_stdin(args: &[&str], input: &str) -> std::process::Output {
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
    child.wait_with_output().unwrap()
}

fn ledger(td: &std::path::Path) -> std::path::PathBuf {
    let lp = td.join("dispatch-ledger.jsonl");
    fs::write(
        &lp,
        concat!(
            "{\"id\": \"dsp-aaaaaaaa\", \"status\": \"open\", \"gate_output\": \"OK\", \"pool\": \"remote\", \"model\": \"m\", \"taskbook\": \"\", \"title\": \"t\", \"report_interval_min\": 10, \"last_report_at\": \"2026-12-23 10:00:00\", \"a2a\": {\"state\": \"TASK_STATE_WORKING\"}}\n",
            "{\"id\": \"dsp-bbbbbbbb\", \"status\": \"closed\", \"gate_output\": \"OK\", \"pool\": \"api\", \"model\": \"m\", \"taskbook\": \"\"}\n"
        ),
    )
    .unwrap();
    lp
}

#[test]
fn hook_allows_non_spawn_and_valid_spawn_blocks_bad_spawn() {
    let td = tempfile::tempdir().unwrap();
    let lp = ledger(td.path());
    let l = lp.to_str().unwrap();
    let sd = td.path().to_str().unwrap();
    let o = with_stdin(
        &["hook", "--ledger", l, "--state-dir", sd],
        r#"{"tool_name": "read_file", "tool_input": {"path": "x"}}"#,
    );
    assert_eq!(code(&o), 0, "{}", all(&o));

    let o = with_stdin(
        &["hook", "--ledger", l, "--state-dir", sd],
        r#"{"tool_name": "subagent.spawn", "tool_input": {"prompt": "dsp-aaaaaaaa\n执行任务"}}"#,
    );
    assert_eq!(code(&o), 0, "{}", all(&o));

    let o = with_stdin(
        &["hook", "--ledger", l, "--state-dir", sd],
        r#"{"tool_name": "sessions_spawn", "tool_input": {"prompt": "裸派，没有编号"}}"#,
    );
    assert_eq!(code(&o), 2, "{}", all(&o));
    let blocks = fs::read_to_string(td.path().join("guard-blocks.jsonl")).unwrap();
    assert_eq!(blocks.lines().count(), 1);

    let o = with_stdin(
        &["hook", "--ledger", l, "--state-dir", sd],
        r#"{"tool_name": "Agent", "tool_input": {"prompt": "dsp-bbbbbbbb reuse closed"}}"#,
    );
    assert_eq!(code(&o), 2, "{}", all(&o));

    // malformed hook input fails closed
    let o = with_stdin(&["hook", "--ledger", l, "--state-dir", sd], "not json");
    assert_eq!(code(&o), 2, "{}", all(&o));
}

#[test]
fn mcp_stdio_initialize_list_and_call() {
    let td = tempfile::tempdir().unwrap();
    let lp = ledger(td.path());
    let good = fixture("good-brief.md");
    let reqs = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#.to_string(),
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.to_string(),
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#.to_string(),
        format!(r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"guard_preflight","arguments":{{"path":{}}}}}}}"#, serde_json::to_string(&good).unwrap()),
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"guard_preflight","arguments":{"text":"空壳"}}}"#.to_string(),
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"guard_spawn_precheck","arguments":{"id":"dsp-aaaaaaaa","message":"dsp-aaaaaaaa go"}}}"#.to_string(),
        r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"nope","arguments":{}}}"#.to_string(),
        r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#.to_string(),
        r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"guard_ledger_status","arguments":{}}}"#.to_string(),
        "{bad json".to_string(),
        r#"{"jsonrpc":"2.0","id":9,"method":"unknown/method"}"#.to_string(),
    ]
    .join("\n")
        + "\n";
    let o = with_stdin(
        &[
            "mcp",
            "--ledger",
            lp.to_str().unwrap(),
            "--state-dir",
            td.path().to_str().unwrap(),
        ],
        &reqs,
    );
    assert_eq!(code(&o), 0, "{}", all(&o));
    let msgs: Vec<serde_json::Value> = stdout(&o)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    // notification produced no response
    assert_eq!(msgs.len(), 10, "{}", stdout(&o));
    let by_id = |id: i64| msgs.iter().find(|m| m["id"] == id).unwrap().clone();
    assert_eq!(by_id(1)["result"]["serverInfo"]["name"], "dispatch-guard");
    let tools = by_id(2)["result"]["tools"].as_array().unwrap().clone();
    assert!(tools.len() >= 12);
    assert!(tools.iter().all(|t| t["inputSchema"]["type"] == "object"));
    let r3: serde_json::Value =
        serde_json::from_str(by_id(3)["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(r3["ok"], true, "{r3}");
    let r4: serde_json::Value =
        serde_json::from_str(by_id(4)["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(r4["ok"], false);
    assert_eq!(by_id(4)["result"]["isError"], false);
    let r5: serde_json::Value =
        serde_json::from_str(by_id(5)["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(r5["ok"], true, "{r5}");
    assert_eq!(by_id(6)["error"]["code"], -32602);
    assert!(by_id(7)["result"].is_object());
    let r8: serde_json::Value =
        serde_json::from_str(by_id(8)["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(r8["rows"], 2);
    assert!(msgs.iter().any(|m| m["error"]["code"] == -32700));
    assert_eq!(by_id(9)["error"]["code"], -32601);
}

#[test]
fn watch_once_flags_silent_open_rows() {
    let td = tempfile::tempdir().unwrap();
    let lp = ledger(td.path());
    let o = run(&[
        "watch",
        "--ledger",
        lp.to_str().unwrap(),
        "--once",
        "--json",
        "--now",
        "2026-12-23 10:05:00",
    ]);
    assert_eq!(code(&o), 0, "{}", all(&o));
    let j: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(j["open"], 1);
    assert_eq!(j["silent"].as_array().unwrap().len(), 0);
    let o = run(&[
        "watch",
        "--ledger",
        lp.to_str().unwrap(),
        "--once",
        "--json",
        "--now",
        "2026-12-23 10:30:00",
    ]);
    assert_eq!(code(&o), 2, "{}", all(&o));
    let j: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(j["silent"].as_array().unwrap().len(), 1);
}

#[test]
fn demo_runs_all_gates_and_reports_expected_verdicts() {
    let td = tempfile::tempdir().unwrap();
    let o = run(&["demo", "--dir", td.path().to_str().unwrap()]);
    assert_eq!(code(&o), 0, "{}", all(&o));
    assert!(stdout(&o).contains("DEMO OK"), "{}", stdout(&o));
    assert!(td.path().join("demo-report.json").exists());
}

#[test]
fn cli_help_and_unknown_command() {
    let o = run(&["--help"]);
    assert_eq!(code(&o), 0);
    assert!(stdout(&o).contains("dispatch-guard"));
    let o = run(&["frobnicate"]);
    assert_eq!(code(&o), 1);
    let o = run(&["--version"]);
    assert_eq!(code(&o), 0);
}

#[test]
fn demo_with_relative_dir_still_passes_all_cases() {
    let td = tempfile::tempdir().unwrap();
    let o = common::bin()
        .current_dir(td.path())
        .args(["demo", "--dir", "evidence/demo-relative"])
        .output()
        .unwrap();
    assert_eq!(
        common::code(&o),
        0,
        "relative --dir must not turn evidence paths relative: {}",
        common::all(&o)
    );
    assert!(common::stdout(&o).contains("DEMO OK 26/26"));
}
