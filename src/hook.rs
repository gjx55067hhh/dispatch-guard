//! PreToolUse-style hook entry: stdin JSON `{tool_name, tool_input}`.
//!
//! Spawn-like tool calls must carry a valid dispatch authorization:
//! - an open, gated dispatch id (`dsp-[0-9a-f]{8}`) on the first line of the
//!   prompt (or `dispatch_id` field), passing spawn precheck; **or**
//! - a single-use Agent Ratchet `dispatch_token` (`dg_tok_…`) verified against
//!   the shared state-dir secret and ledger, then spawn-prechecked for the
//!   bound task id.
//!
//! Otherwise the call is blocked (exit 2) and recorded in `guard-blocks.jsonl`.
//! Non-object JSON, missing tool name, and malformed JSON all fail closed.

use crate::config::Config;
use crate::jsonl::append_jsonl;
use crate::ledger::Ledger;
use regex::Regex;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Case-insensitive spawn-tool detector that also matches camelCase / PascalCase
/// / kebab-case / snake_case forms (e.g. `SpawnSubagent`, `spawn-subagent`).
pub fn is_spawn_tool(name: &str) -> bool {
    static C: OnceLock<Regex> = OnceLock::new();
    let re = C.get_or_init(|| {
        Regex::new(
            r"(?i)(?:^|[._:/-])(?:spawn|subagent|sessions_spawn|agent_spawn|create_subagent|task_spawn|agent|task)(?:$|[._:/-])",
        )
        .unwrap()
    });
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return false;
    }
    if re.is_match(trimmed) {
        return true;
    }
    // SpawnSubagent / createSubagent → spawn_subagent / create_subagent
    let mut snake = String::with_capacity(trimmed.len() * 2);
    for (i, ch) in trimmed.chars().enumerate() {
        if i > 0 && ch.is_uppercase() {
            let prev = trimmed.chars().nth(i - 1).unwrap_or(' ');
            if prev.is_lowercase()
                || prev.is_ascii_digit()
                || (prev.is_uppercase()
                    && trimmed
                        .chars()
                        .nth(i + 1)
                        .map(|n| n.is_lowercase())
                        .unwrap_or(false))
            {
                snake.push('_');
            }
        }
        snake.push(ch);
    }
    let snake = snake.replace('-', "_");
    re.is_match(&snake)
}

fn message_of(input: &Value) -> String {
    for k in [
        "prompt",
        "message",
        "task",
        "description",
        "instructions",
        "input",
    ] {
        if let Some(s) = input.get(k).and_then(|v| v.as_str()) {
            return s.to_string();
        }
    }
    String::new()
}

fn record_block(state_dir: &Path, entry: &Value) {
    let _ = std::fs::create_dir_all(state_dir);
    let _ = append_jsonl(&state_dir.join("guard-blocks.jsonl"), entry);
}

fn tool_name_of(payload: &Value) -> Option<String> {
    payload
        .get("tool_name")
        .or_else(|| payload.get("name"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Evaluate one hook payload. Returns (exit code, decision JSON).
pub fn evaluate(raw: &str, ledger_path: &Path, state_dir: &Path, _cfg: &Config) -> (i32, Value) {
    let payload: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(e) => {
            let d = json!({"allowed": false, "code": "HOOK_INPUT_INVALID", "message": format!("hook 输入不是合法 JSON，按拒绝处理: {e}")});
            record_block(
                state_dir,
                &json!({"at": crate::timeutil::now_stamp(), "code": "HOOK_INPUT_INVALID"}),
            );
            return (2, d);
        }
    };
    let Some(obj) = payload.as_object() else {
        let d = json!({"allowed": false, "code": "HOOK_INPUT_INVALID", "message": "hook 输入须为 JSON 对象，按拒绝处理"});
        record_block(
            state_dir,
            &json!({"at": crate::timeutil::now_stamp(), "code": "HOOK_INPUT_INVALID", "reason": "not_object"}),
        );
        return (2, d);
    };
    let Some(tool) = tool_name_of(&payload) else {
        let d = json!({"allowed": false, "code": "HOOK_INPUT_INVALID", "message": "hook 输入缺少 tool_name/name，按拒绝处理"});
        record_block(
            state_dir,
            &json!({"at": crate::timeutil::now_stamp(), "code": "HOOK_INPUT_INVALID", "reason": "missing_tool_name"}),
        );
        return (2, d);
    };
    let _ = obj; // silence; payload used above
    let input = payload
        .get("tool_input")
        .or_else(|| payload.get("arguments"))
        .cloned()
        .unwrap_or(json!({}));
    if !is_spawn_tool(&tool) {
        return (
            0,
            json!({"allowed": true, "tool_name": tool, "reason": "not a spawn tool"}),
        );
    }
    let message = message_of(&input);
    let explicit = input
        .get("dispatch_id")
        .or_else(|| payload.get("dispatch_id"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let token = input
        .get("dispatch_token")
        .or_else(|| payload.get("dispatch_token"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty());

    let first = message.trim().lines().next().unwrap_or("").to_string();
    let did_from_msg = explicit
        .clone()
        .or_else(|| crate::spawn::find_dispatch_id(&first));

    let block = |code: &str, findings: Vec<String>, did: Option<String>| {
        let d = json!({"allowed": false, "code": code, "tool_name": tool, "dispatch_id": did,
            "findings": findings,
            "message": "Blocked: spawn requires an open, gated dispatch id on the first line of the prompt (or dispatch_id field), or a valid Agent Ratchet dispatch_token. Open it via Agent Ratchet first."});
        record_block(
            state_dir,
            &json!({"at": crate::timeutil::now_stamp(), "code": code, "tool_name": tool, "dispatch_id": did, "findings": findings}),
        );
        (2, d)
    };

    // Path A: Ratchet dispatch_token
    if let Some(tok) = token {
        let ledger = match Ledger::load(ledger_path) {
            Ok(l) => l,
            Err(e) => return block("LEDGER_UNREADABLE", vec![e], None),
        };
        if !ledger.exists {
            return block(
                "LEDGER_MISSING",
                vec![format!("台账不存在: {}", ledger_path.display())],
                None,
            );
        }
        // Peek payload for pool check after signature verify — verify_token needs
        // ledger pool for the task. We verify signature first without pool, then
        // re-check with ledger pool.
        let peek = crate::token::verify_token(&tok, state_dir, None, false);
        if !peek.ok && peek.code != "TOKEN_POOL_MISMATCH" {
            // Still fail closed on bad signature / expired / replay (replay checked on consume)
            // For forge, fail now. For missing secret, fail now.
            if peek.code != "OK" {
                // Run consume=false already; if signature bad etc., block.
                // Exception: TOKEN_REPLAYED only happens when consume path sees nonce —
                // with consume=false we won't mark replay. Check manually below on consume.
            }
        }
        if !peek.ok
            && matches!(
                peek.code.as_str(),
                "TOKEN_INVALID_SIGNATURE"
                    | "TOKEN_SECRET_MISSING"
                    | "TOKEN_EXPIRED"
                    | "TOKEN_POOL_MISMATCH"
            )
        {
            return block(&peek.code, vec![peek.detail], None);
        }
        let task_id = peek.task_id.clone();
        if task_id.is_empty() {
            return block(
                "TOKEN_INVALID_SIGNATURE",
                vec!["dispatch_token 未绑定 task_id".into()],
                None,
            );
        }
        let row = ledger.rows.get(&task_id);
        let ledger_pool = row.and_then(|r| r.get("pool").and_then(|v| v.as_str()));
        if row.is_none() {
            return block(
                "TOKEN_LEDGER_MISMATCH",
                vec![format!("Ledger task_id {task_id:?} does not exist")],
                Some(task_id),
            );
        }
        let verified = crate::token::verify_token(&tok, state_dir, ledger_pool, true);
        if !verified.ok {
            return block(&verified.code, vec![verified.detail], Some(task_id));
        }
        let msg = if !first.contains(&task_id) {
            format!(
                "{task_id}
{message}"
            )
        } else {
            message.clone()
        };
        let errs = crate::spawn::spawn_precheck(&task_id, &msg, &ledger);
        if !errs.is_empty() {
            return block("SPAWN_PRECHECK_FAILED", errs, Some(task_id));
        }
        return (
            0,
            json!({"allowed": true, "tool_name": tool, "dispatch_id": task_id, "reason": "dispatch_token verified and spawn precheck passed"}),
        );
    }

    // Path B: dsp-xxxxxxxx id
    let Some(did) = did_from_msg else {
        return block(
            "BARE_SPAWN_BLOCKED",
            vec!["spawn 未携带 dispatch_id（首行无 dsp-xxxxxxxx）且无有效 dispatch_token".into()],
            None,
        );
    };
    let ledger = match Ledger::load(ledger_path) {
        Ok(l) => l,
        Err(e) => return block("LEDGER_UNREADABLE", vec![e], Some(did)),
    };
    if !ledger.exists {
        return block(
            "LEDGER_MISSING",
            vec![format!("台账不存在: {}", ledger_path.display())],
            Some(did),
        );
    }
    let msg = if explicit.is_some() && !first.contains(&did) {
        format!(
            "{did}
{message}"
        )
    } else {
        message
    };
    let errs = crate::spawn::spawn_precheck(&did, &msg, &ledger);
    if !errs.is_empty() {
        return block("SPAWN_PRECHECK_FAILED", errs, Some(did));
    }
    (
        0,
        json!({"allowed": true, "tool_name": tool, "dispatch_id": did, "reason": "spawn precheck passed"}),
    )
}

pub fn default_ledger(state_dir: &Path) -> PathBuf {
    state_dir.join("dispatch-ledger.jsonl")
}

#[cfg(test)]
mod tests {
    use super::is_spawn_tool;

    #[test]
    fn camel_and_kebab() {
        assert!(is_spawn_tool("SpawnSubagent"));
        assert!(is_spawn_tool("spawn-subagent"));
        assert!(is_spawn_tool("spawn_subagent"));
        assert!(!is_spawn_tool("read_file"));
    }
}
