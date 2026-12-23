//! Pre-spawn check (spawn_precheck.py) and post-hoc bare-spawn audit (spawn_audit.py).

use crate::ledger::Ledger;
use regex::Regex;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;

pub const FIRST_TOOLS: [&str; 2] = ["subagent.spawn", "chat.send_message"];

fn s(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(x)) => x.clone(),
        Some(Value::Null) | None => String::new(),
        Some(o) => o.to_string(),
    }
}

fn basename(p: &str) -> String {
    Path::new(p)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// Task book names of a ledger row: its own plus amendment books.
pub fn books_of(row: &Value) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    names.insert(basename(&s(row.get("taskbook"))));
    if let Some(ams) = row.get("amendments").and_then(|a| a.as_array()) {
        for am in ams {
            names.insert(basename(&s(am.get("taskbook"))));
        }
    }
    names.remove("");
    names
}

fn brief_re() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    C.get_or_init(|| {
        Regex::new(r"([A-Za-z0-9_.-]*(?:-brief|taskbook)[A-Za-z0-9_.-]*\.md)").unwrap()
    })
}

fn id_re() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    C.get_or_init(|| Regex::new(r"dsp-[0-9a-f]{8}").unwrap())
}

/// First dispatch id mentioned in a text, if any.
pub fn find_dispatch_id(text: &str) -> Option<String> {
    id_re().find(text).map(|m| m.as_str().to_string())
}

pub fn spawn_precheck(did: &str, message: &str, ledger: &Ledger) -> Vec<String> {
    let mut errs = Vec::new();
    let Some(row) = ledger.get(did) else {
        return vec![format!(
            "dispatch_id 不在台账: {did}（未开单=裸派，先在 Agent Ratchet 台账 open）"
        )];
    };
    let status = s(row.get("status"));
    if status != "open" {
        errs.push(format!(
            "台账单 status={status} 非 open（关单复用/未开单）: {did}"
        ));
    }
    let gate = s(row.get("gate_output"));
    if !gate.starts_with("OK") {
        errs.push(format!(
            "台账单 gate_output 非 OK: {}",
            crate::text::cslice(&gate, 80)
        ));
    }
    let pool = s(row.get("pool"));
    let needs = row
        .get("needs")
        .map(|n| match n {
            Value::Array(a) => a.iter().map(|x| s(Some(x))).collect::<Vec<_>>().join(","),
            o => s(Some(o)),
        })
        .unwrap_or_default();
    if pool == "subagent" && (s(row.get("kind")) == "audit" || needs.contains("independent")) {
        errs.push("独立审计活派本体子agent（路由门硬检，须异厂商池承担）".into());
    }
    let model = s(row.get("model"));
    if pool.is_empty() || model.trim().is_empty() {
        errs.push(format!("台账单 pool/model 未填: pool={pool} model={model}"));
    }
    let first = message.trim().lines().next().unwrap_or("").to_string();
    if !first.contains(did) {
        errs.push(format!(
            "spawn message 首行未带 dispatch_id（首行={:?}）",
            crate::text::cslice(&first, 80)
        ));
    }
    let books = books_of(row);
    let cited: BTreeSet<String> = brief_re()
        .captures_iter(message)
        .map(|c| c[1].to_string())
        .collect();
    if !cited.is_empty() && cited.is_disjoint(&books) {
        errs.push(format!(
            "message 引书 {cited:?} 与台账单任务书 {books:?} 不符"
        ));
    }
    let tb = s(row.get("taskbook"));
    if !tb.is_empty() && !crate::text::expand_home(&tb).exists() {
        errs.push(format!("台账单任务书文件不存在: {tb}"));
    }
    if !ledger.malformed.is_empty() {
        errs.push(format!(
            "台账含 {} 行损坏记录，先修复台账再派",
            ledger.malformed.len()
        ));
    }
    errs
}

#[derive(Debug, Default, serde::Serialize)]
pub struct AuditResult {
    pub fails: Vec<String>,
    pub warns: Vec<String>,
    pub unreferenced: Vec<String>,
}

pub fn spawn_audit(spawns: &[Value], ledger: &Ledger, strict: bool) -> AuditResult {
    let mut r = AuditResult::default();
    let mut referenced = BTreeSet::new();
    for sp in spawns {
        let tool = s(sp.get("tool"));
        let did = sp
            .get("dispatch_id")
            .and_then(|d| d.as_str())
            .filter(|d| !d.is_empty())
            .map(|d| d.to_string());
        let brief = sp
            .get("brief")
            .and_then(|d| d.as_str())
            .filter(|d| !d.is_empty())
            .map(|d| d.to_string());
        let session = sp.get("session").filter(|v| !v.is_null());
        let tag = format!(
            "{} {tool} session={} seq={}",
            s(sp.get("at")),
            session.map(|v| s(Some(v))).unwrap_or_else(|| "None".into()),
            s(sp.get("seq"))
        );
        if let Some(d) = &did {
            referenced.insert(d.clone());
        }
        if session.is_none() {
            r.warns.push(format!(
                "无session归因 {tag} id={}",
                did.clone().unwrap_or_else(|| "None".into())
            ));
            continue;
        }
        if !FIRST_TOOLS.contains(&tool.as_str()) {
            if did.is_none() {
                let label = if tool == "subagent.send" {
                    "裸续派"
                } else {
                    "browser无id"
                };
                r.warns.push(format!("{label} {tag}"));
            }
            continue;
        }
        match &did {
            None => r.fails.push(format!(
                "裸派无dispatch_id {tag} brief={}",
                brief.clone().unwrap_or_else(|| "None".into())
            )),
            Some(d) if ledger.get(d).is_none() => r.fails.push(format!(
                "裸派id不在台账 {tag} id={d} brief={}",
                brief.clone().unwrap_or_else(|| "None".into())
            )),
            Some(d) => {
                let row = ledger.get(d).unwrap();
                if let Some(b) = &brief {
                    let books = books_of(row);
                    if !books.contains(b) {
                        r.fails.push(format!(
                            "引书与台账单不符 {tag} id={d} brief={b} 台账书={books:?}"
                        ));
                    }
                }
            }
        }
    }
    if strict {
        r.fails
            .extend(r.warns.drain(..).map(|w| format!("[strict]{w}")));
    }
    for (i, row) in &ledger.rows {
        if !referenced.contains(i) {
            r.unreferenced.push(format!(
                "{i}「{}」[{}] opened={}",
                s(row.get("title")),
                s(row.get("status")),
                s(row.get("opened_at"))
            ));
        }
    }
    r
}

/// Built-in self-test of the spawn audit.
pub fn self_test() -> (bool, Vec<String>) {
    use serde_json::json;
    let mut l = Ledger::default();
    l.rows.insert(
        "dsp-aaaaaaaa".into(),
        json!({"id": "dsp-aaaaaaaa", "title": "好单", "taskbook": "/x/good-brief-1.md", "status": "closed",
               "amendments": [{"taskbook": "/x/good-brief-2.md"}]}),
    );
    let green = json!({"session": "s1", "seq": 1, "at": "t", "tool": "subagent.spawn", "dispatch_id": "dsp-aaaaaaaa", "brief": "good-brief-2.md"});
    let mut log = Vec::new();
    let mut ok = true;
    let mut case = |name: &str, sp: Value, strict: bool, want_fail: bool| {
        let r = spawn_audit(std::slice::from_ref(&sp), &l, strict);
        let pass = r.fails.is_empty() != want_fail;
        ok &= pass;
        log.push(format!("{} {name}", if pass { "PASS" } else { "FAIL" }));
    };
    case("绿例合规放行", green.clone(), false, false);
    let mut x = green.clone();
    x["dispatch_id"] = json!(null);
    case("红例无id被抓", x, false, true);
    let mut x = green.clone();
    x["dispatch_id"] = json!("dsp-bbbbbbbb");
    case("红例未知id被抓", x, false, true);
    let mut x = green.clone();
    x["brief"] = json!("other-brief.md");
    case("红例引书不符被抓", x, false, true);
    let mut x = green.clone();
    x["tool"] = json!("browser.browse");
    x["dispatch_id"] = json!(null);
    case("browser无id只WARN", x.clone(), false, false);
    case("strict下browser无id判FAIL", x, true, true);
    let mut x = green;
    x["session"] = json!(null);
    x["dispatch_id"] = json!(null);
    case("无session只WARN", x, false, false);
    (ok, log)
}
