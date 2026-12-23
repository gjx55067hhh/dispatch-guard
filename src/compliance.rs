//! Dispatch compliance audit (port of compliance_audit.py): cite rate and
//! full-gate rate per session, split into first dispatch and follow-up.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

const FOLLOW: [&str; 1] = ["subagent.send"];

fn rate(n: u64, d: u64) -> Value {
    if d == 0 {
        Value::Null
    } else {
        json!(((n as f64 / d as f64) * 10000.0).round() / 10000.0)
    }
}

fn sval(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => "None".into(),
        Some(o) => o.to_string(),
    }
}

#[derive(Default, Clone)]
struct G {
    n: u64,
    cites: u64,
    full: u64,
}

pub fn compliance(data: &Value) -> Result<Value, String> {
    let dispatches = data
        .get("dispatches")
        .and_then(|d| d.as_array())
        .ok_or("导出文件结构不对: 缺 dispatches 数组")?;
    let preflights = data
        .get("preflights")
        .and_then(|d| d.as_array())
        .ok_or("导出文件结构不对: 缺 preflights 数组")?;
    let mut pf: BTreeMap<(String, String), Vec<i64>> = BTreeMap::new();
    for r in preflights {
        if let Some(b) = r
            .get("brief")
            .and_then(|b| b.as_str())
            .filter(|b| !b.is_empty())
        {
            if let Some(seq) = r.get("seq").and_then(|s| s.as_i64()) {
                pf.entry((sval(r.get("session")), b.to_string()))
                    .or_default()
                    .push(seq);
            }
        }
    }
    let mut groups: BTreeMap<(String, String), G> = BTreeMap::new();
    for (i, d) in dispatches.iter().enumerate() {
        let tool = d
            .get("tool")
            .and_then(|t| t.as_str())
            .ok_or(format!("dispatches[{i}] 缺 tool"))?;
        let seq = d
            .get("seq")
            .and_then(|s| s.as_i64())
            .ok_or(format!("dispatches[{i}] 缺整数 seq"))?;
        let session = sval(d.get("session"));
        let brief = d
            .get("brief")
            .and_then(|b| b.as_str())
            .filter(|b| !b.is_empty())
            .map(|b| b.to_string());
        let full = brief
            .as_ref()
            .map(|b| {
                pf.get(&(session.clone(), b.clone()))
                    .map(|v| v.iter().any(|s| *s < seq))
                    .unwrap_or(false)
            })
            .unwrap_or(false);
        let kind = if FOLLOW.contains(&tool) {
            "follow"
        } else {
            "first"
        };
        for key in [
            (session.clone(), "all"),
            (session.clone(), kind),
            ("ALL".into(), "all"),
            ("ALL".into(), kind),
        ] {
            let g = groups
                .entry((key.0.to_string(), key.1.to_string()))
                .or_default();
            g.n += 1;
            if brief.is_some() {
                g.cites += 1;
            }
            if full {
                g.full += 1;
            }
        }
    }
    let mut out = Map::new();
    for ((sess, kind), g) in groups {
        out.insert(
            format!("{sess}|{kind}"),
            json!({"n": g.n, "cites": g.cites, "full": g.full, "cite_rate": rate(g.cites, g.n), "full_gate_rate": rate(g.full, g.n)}),
        );
    }
    Ok(
        json!({"window": data.get("window").cloned().unwrap_or(Value::Null), "groups": out,
        "note": "续派仅 subagent.send；browser 续令混在 browse 内未拆。全门判据为同会话同文件 preflight 实跑且 seq 更小。"}),
    )
}
