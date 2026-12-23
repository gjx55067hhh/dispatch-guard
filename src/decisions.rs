//! Append-only gate-decision ledger (`gate-decisions.jsonl`).
//!
//! Records each gate evaluation (pass or block) so the workbench and operators
//! can review what was decided, not only hook-blocked spawns.

use crate::jsonl::append_jsonl;
use serde_json::{json, Value};
use std::path::Path;

pub fn decisions_path(state_dir: &Path) -> std::path::PathBuf {
    state_dir.join("gate-decisions.jsonl")
}

/// Append one decision record. Never fails the gate itself on I/O error; returns
/// the error for callers that want to surface it.
pub fn record(
    state_dir: &Path,
    gate: &str,
    ok: bool,
    findings: &[String],
    extra: Value,
) -> Result<(), String> {
    let mut entry = json!({
        "at": crate::timeutil::now_stamp(),
        "gate": gate,
        "ok": ok,
        "findings": findings,
    });
    if let Some(obj) = entry.as_object_mut() {
        if let Some(extra_obj) = extra.as_object() {
            for (k, v) in extra_obj {
                obj.insert(k.clone(), v.clone());
            }
        }
    }
    append_jsonl(&decisions_path(state_dir), &entry)
}

/// Load recent decisions (newest last). Skips malformed lines.
pub fn load_recent(state_dir: &Path, limit: usize) -> Vec<Value> {
    let p = decisions_path(state_dir);
    let Ok(text) = std::fs::read_to_string(p) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            out.push(v);
        }
    }
    if out.len() > limit {
        out.split_off(out.len() - limit)
    } else {
        out
    }
}
