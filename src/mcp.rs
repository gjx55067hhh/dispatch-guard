//! Minimal MCP stdio server (JSON-RPC 2.0, newline-delimited) exposing every
//! gate as a tool. Gate FAIL verdicts are valid results (`isError: false`).

use crate::config::Config;
use crate::Verdict;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::PathBuf;

pub struct McpContext {
    pub cfg: Config,
    pub ledger: PathBuf,
    pub state_dir: PathBuf,
}

type ToolFn = fn(&Value, &McpContext) -> Result<Value, String>;

struct Tool {
    name: &'static str,
    desc: &'static str,
    props: Value,
    required: &'static [&'static str],
    f: ToolFn,
}

fn verdict_json(v: &Verdict, exit_fail: i32) -> Value {
    json!({"ok": v.ok, "exit_code": if v.ok { 0 } else { exit_fail }, "findings": v.findings, "notes": v.notes})
}

fn text_arg(a: &Value, key_text: &str, key_path: &str) -> Result<(String, PathBuf), String> {
    if let Some(t) = a.get(key_text).and_then(|v| v.as_str()) {
        return Ok((crate::text::normalize(t), PathBuf::from("<inline>")));
    }
    if let Some(p) = a.get(key_path).and_then(|v| v.as_str()) {
        let pb = crate::text::expand_home(p);
        if !pb.is_file() {
            return Err(format!("文件不存在: {p}"));
        }
        return Ok((crate::text::read_text(&pb)?, pb));
    }
    Err(format!("须提供 {key_text} 或 {key_path}"))
}

fn json_arg(a: &Value, key_obj: &str, key_path: &str) -> Result<Value, String> {
    if let Some(v) = a.get(key_obj) {
        return Ok(v.clone());
    }
    if let Some(p) = a.get(key_path).and_then(|v| v.as_str()) {
        let t = std::fs::read_to_string(crate::text::expand_home(p))
            .map_err(|e| format!("读取失败 {p}: {e}"))?;
        return serde_json::from_str(&t).map_err(|e| format!("JSON 解析失败 {p}: {e}"));
    }
    Err(format!("须提供 {key_obj} 或 {key_path}"))
}

fn ledger_of(a: &Value, ctx: &McpContext) -> Result<crate::ledger::Ledger, String> {
    let p = a
        .get("ledger")
        .and_then(|v| v.as_str())
        .map(PathBuf::from)
        .unwrap_or_else(|| ctx.ledger.clone());
    crate::ledger::Ledger::load(&p)
}

fn tools() -> Vec<Tool> {
    vec![
        Tool { name: "guard_preflight", desc: "Task-book structural preflight (checks 1-12). Args: text|path, channel?, only_check?",
            props: json!({"text": {"type": "string"}, "path": {"type": "string"}, "channel": {"type": "string"}, "only_check": {"type": "integer"}}), required: &[],
            f: |a, c| {
                let (t, _) = text_arg(a, "text", "path")?;
                let ch = a.get("channel").and_then(|v| v.as_str());
                let v = match a.get("only_check").and_then(|v| v.as_u64()) {
                    Some(n) => crate::preflight::preflight_only(&t, n as u32, &c.cfg)?,
                    None => crate::preflight::preflight(&t, ch, &c.cfg),
                };
                Ok(verdict_json(&v, 2))
            } },
        Tool { name: "guard_dispatch_gate", desc: "Dispatch hard gate on a task-book file (existence, attachments, content, packs, preflight). Args: path, channel?",
            props: json!({"path": {"type": "string"}, "channel": {"type": "string"}}), required: &["path"],
            f: |a, c| {
                let p = a.get("path").and_then(|v| v.as_str()).ok_or("须提供 path")?;
                let opts = crate::gate::GateOptions { channel: a.get("channel").and_then(|v| v.as_str()).map(|s| s.to_string()) };
                match crate::gate::dispatch_gate_outcome(&crate::text::expand_home(p), &opts, &c.cfg) {
                    crate::gate::GateOutcome::Verdict(v) => Ok(verdict_json(&v, 2)),
                    crate::gate::GateOutcome::IoError(e) => Err(e),
                }
            } },
        Tool { name: "guard_brief_content", desc: "Mechanical content gate (verifiable goal, evidence path, known pitfalls). Args: text|path",
            props: json!({"text": {"type": "string"}, "path": {"type": "string"}}), required: &[],
            f: |a, _| {
                let (t, _) = text_arg(a, "text", "path")?;
                let mut v = verdict_json(&Verdict::from_findings(crate::brief::brief_content(&t)), 2);
                v["uncheckable"] = json!(crate::brief::UNCHECKABLE);
                Ok(v)
            } },
        Tool { name: "guard_pack", desc: "Auto-pack gate: required domain packs present. Args: text|path",
            props: json!({"text": {"type": "string"}, "path": {"type": "string"}}), required: &[],
            f: |a, c| {
                let (t, _) = text_arg(a, "text", "path")?;
                Ok(verdict_json(&Verdict::from_findings(crate::pack::pack_check(&t, &c.cfg)), 2))
            } },
        Tool { name: "guard_pool_check", desc: "Pool manifest gate. Args: manifest (object) | path",
            props: json!({"manifest": {"type": "object"}, "path": {"type": "string"}}), required: &[],
            f: |a, c| {
                let m = json_arg(a, "manifest", "path")?;
                Ok(verdict_json(&Verdict::from_findings(crate::pool::pool_check(&m, &c.cfg)), 2))
            } },
        Tool { name: "guard_pool_audit", desc: "Audit pool manifests on disk. Args: dirs (array of paths), max_age_h?",
            props: json!({"dirs": {"type": "array", "items": {"type": "string"}}, "max_age_h": {"type": "number"}}), required: &["dirs"],
            f: |a, c| {
                let dirs: Vec<PathBuf> = a.get("dirs").and_then(|d| d.as_array()).ok_or("须提供 dirs 数组")?.iter().filter_map(|d| d.as_str().map(PathBuf::from)).collect();
                let age = a.get("max_age_h").and_then(|v| v.as_f64()).unwrap_or(c.cfg.manifest_max_age_h);
                let r = crate::pool::audit_dirs_cfg(&dirs, age, crate::timeutil::unix_now(), &c.cfg);
                Ok(json!({"ok": r.fails.is_empty(), "exit_code": if r.fails.is_empty() { 0 } else { 2 }, "report": r}))
            } },
        Tool { name: "guard_spawn_precheck", desc: "Pre-spawn check against the dispatch ledger. Args: id, message, ledger?",
            props: json!({"id": {"type": "string"}, "message": {"type": "string"}, "ledger": {"type": "string"}}), required: &["id", "message"],
            f: |a, c| {
                let id = a.get("id").and_then(|v| v.as_str()).ok_or("须提供 id")?;
                let msg = a.get("message").and_then(|v| v.as_str()).unwrap_or("");
                let l = ledger_of(a, c)?;
                Ok(verdict_json(&Verdict::from_findings(crate::spawn::spawn_precheck(id, msg, &l)), 2))
            } },
        Tool { name: "guard_spawn_audit", desc: "Post-hoc bare-spawn audit. Args: export (object) | export_path, ledger?, strict?",
            props: json!({"export": {"type": "object"}, "export_path": {"type": "string"}, "ledger": {"type": "string"}, "strict": {"type": "boolean"}}), required: &[],
            f: |a, c| {
                let ex = json_arg(a, "export", "export_path")?;
                let spawns = ex.get("spawns").and_then(|s| s.as_array()).ok_or("导出文件结构不对: 缺 spawns 数组")?.clone();
                let l = ledger_of(a, c)?;
                let strict = a.get("strict").and_then(|v| v.as_bool()).unwrap_or(false);
                let r = crate::spawn::spawn_audit(&spawns, &l, strict);
                Ok(json!({"ok": r.fails.is_empty(), "exit_code": if r.fails.is_empty() { 0 } else { 2 }, "result": r}))
            } },
        Tool { name: "guard_closure", desc: "Closure ledger check. Args: text|path, now? (HH:MM)",
            props: json!({"text": {"type": "string"}, "path": {"type": "string"}, "now": {"type": "string"}}), required: &[],
            f: |a, _| {
                let (t, _) = text_arg(a, "text", "path")?;
                let now = match a.get("now").and_then(|v| v.as_str()) {
                    Some(s) => crate::timeutil::parse_hm(s).ok_or("--now 须为 HH:MM")?,
                    None => crate::timeutil::now_local().hm(),
                };
                let r = crate::closure::closure_check(&t, now);
                Ok(json!({"ok": r.exit_code() == 0, "exit_code": r.exit_code(), "result": r}))
            } },
        Tool { name: "guard_acceptance", desc: "Acceptance report hard check (five rules). Args: text|path",
            props: json!({"text": {"type": "string"}, "path": {"type": "string"}}), required: &[],
            f: |a, _| {
                let (t, _) = text_arg(a, "text", "path")?;
                let r = crate::acceptance::acceptance(&t);
                let f: Vec<String> = r.failures.iter().map(|(i, m)| format!("FAIL {i}: {m}")).collect();
                Ok(json!({"ok": f.is_empty(), "exit_code": if f.is_empty() { 0 } else { 2 }, "findings": f, "passed": r.oks}))
            } },
        Tool { name: "guard_liveness", desc: "Liveness: paths freshness (paths, max_age?) or report step evidence (report_text, now).",
            props: json!({"paths": {"type": "array", "items": {"type": "string"}}, "max_age": {"type": "number"}, "report_text": {"type": "string"}, "now": {"type": "string"}, "evidence_threshold_minutes": {"type": "number"}}), required: &[],
            f: |a, _| {
                if let Some(t) = a.get("report_text").and_then(|v| v.as_str()) {
                    let now = a.get("now").and_then(|v| v.as_str()).and_then(crate::timeutil::parse_minute).ok_or("report_text 须配 now (YYYY-MM-DD HH:MM)")?;
                    let th = a.get("evidence_threshold_minutes").and_then(|v| v.as_f64()).unwrap_or(15.0);
                    let r = crate::liveness::step_evidence_check(t, now, th);
                    return Ok(json!({"ok": r.ok, "exit_code": if r.ok { 0 } else { 2 }, "result": r}));
                }
                let paths: Vec<PathBuf> = a.get("paths").and_then(|p| p.as_array()).ok_or("须提供 paths 或 report_text")?.iter().filter_map(|p| p.as_str().map(PathBuf::from)).collect();
                let age = a.get("max_age").and_then(|v| v.as_f64()).unwrap_or(120.0);
                let d = crate::liveness::liveness_paths(&paths, age, None);
                Ok(verdict_json(&Verdict::from_findings(d), 2))
            } },
        Tool { name: "guard_compliance", desc: "Compliance audit over an export. Args: export | export_path",
            props: json!({"export": {"type": "object"}, "export_path": {"type": "string"}}), required: &[],
            f: |a, _| {
                let ex = json_arg(a, "export", "export_path")?;
                Ok(json!({"ok": true, "exit_code": 0, "result": crate::compliance::compliance(&ex)?}))
            } },
        Tool { name: "guard_ledger_status", desc: "Summarize the Agent Ratchet dispatch ledger (rows, open/closed, malformed lines, silent open rows). Args: ledger?, now?",
            props: json!({"ledger": {"type": "string"}, "now": {"type": "string"}}), required: &[],
            f: |a, c| {
                let p = a.get("ledger").and_then(|v| v.as_str()).map(PathBuf::from).unwrap_or_else(|| c.ledger.clone());
                let l = crate::ledger::Ledger::load(&p)?;
                let open = l.open_rows().len();
                let closed = l.rows.values().filter(|r| r.get("status").and_then(|s| s.as_str()) == Some("closed")).count();
                Ok(json!({"ok": l.exists && l.malformed.is_empty(), "exists": l.exists, "rows": l.rows.len(), "open": open, "closed": closed,
                    "malformed_lines": l.malformed.iter().map(|(n, e)| format!("line {n}: {e}")).collect::<Vec<_>>()}))
            } },
    ]
}

fn err(id: Value, code: i64, msg: impl Into<String>) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": msg.into()}})
}

/// Handle one JSON-RPC message; `None` for notifications.
pub fn handle(line: &str, ctx: &McpContext) -> Option<Value> {
    let msg: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return Some(err(Value::Null, -32700, "Parse error")),
    };
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let id = id?; // notification
    let params = msg.get("params").cloned().unwrap_or(json!({}));
    let result = match method {
        "initialize" => json!({
            "protocolVersion": params.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or("2024-11-05"),
            "capabilities": {"tools": {"listChanged": false}},
            "serverInfo": {"name": "dispatch-guard", "version": crate::version()}
        }),
        "ping" => json!({}),
        "tools/list" => {
            let list: Vec<Value> = tools()
                .iter()
                .map(|t| {
                    json!({"name": t.name, "description": t.desc,
                "inputSchema": {"type": "object", "properties": t.props, "required": t.required}})
                })
                .collect();
            json!({"tools": list})
        }
        "tools/call" => {
            let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            let Some(t) = tools().into_iter().find(|t| t.name == name) else {
                return Some(err(id, -32602, format!("Unknown tool: {name}")));
            };
            match (t.f)(&args, ctx) {
                Ok(v) => {
                    json!({"content": [{"type": "text", "text": serde_json::to_string_pretty(&v).unwrap()}], "isError": false})
                }
                Err(e) => {
                    json!({"content": [{"type": "text", "text": serde_json::to_string(&json!({"ok": false, "exit_code": 1, "error": e})).unwrap()}], "isError": true})
                }
            }
        }
        _ => return Some(err(id, -32601, format!("Method not found: {method}"))),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

/// Serve MCP over stdio until EOF.
pub fn serve(ctx: &McpContext, input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(resp) = handle(&line, ctx) {
            writeln!(output, "{}", serde_json::to_string(&resp)?)?;
            output.flush()?;
        }
    }
    Ok(())
}
