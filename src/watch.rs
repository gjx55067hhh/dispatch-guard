//! Liveness / water-level watcher for open ledger rows (daemon loop or --once).

use crate::ledger::Ledger;
use crate::timeutil::{parse_minute, Minute};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn stage_mtime(p: &Path) -> Option<Minute> {
    let m = std::fs::metadata(p).ok()?.modified().ok()?;
    let secs = m.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
    // convert to local naive time using the same offset as now_local
    let local_now = crate::timeutil::now_local().mins;
    let utc_now = crate::timeutil::unix_now() as i64 / 60;
    Some(Minute {
        mins: secs / 60 + (local_now - utc_now),
    })
}

/// Check open rows for silence beyond their report interval.
pub fn check(
    ledger_path: &Path,
    now: Minute,
    default_silence: f64,
    stage_dir: Option<&Path>,
) -> Result<(i32, Value), String> {
    let l = Ledger::load(ledger_path)?;
    if !l.exists {
        return Err(format!("台账不存在: {}", ledger_path.display()));
    }
    let mut silent = Vec::new();
    let mut rows = Vec::new();
    let open = l.open_rows();
    for r in &open {
        let id = r
            .get("id")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let limit = r
            .get("report_interval_min")
            .and_then(|x| x.as_f64())
            .filter(|x| *x > 0.0)
            .unwrap_or(default_silence);
        let mut last: Option<Minute> = r
            .get("last_report_at")
            .and_then(|x| x.as_str())
            .and_then(parse_minute);
        let mut source = "ledger.last_report_at";
        if let Some(dir) = stage_dir {
            let p: PathBuf = dir.join(format!("{id}-stage.md"));
            if let Some(m) = stage_mtime(&p) {
                if last.map(|l| m > l).unwrap_or(true) {
                    last = Some(m);
                    source = "stage file mtime";
                }
            }
        }
        let gap = last.map(|l| (now.mins - l.mins) as f64);
        let is_silent = gap.map(|g| g > limit).unwrap_or(true);
        let entry = json!({"id": id, "pool": r.get("pool"), "a2a_state": r.get("a2a").and_then(|a| a.get("state")),
            "last_signal": last.map(|l| l.format()), "gap_minutes": gap, "limit_minutes": limit, "signal_source": source, "silent": is_silent});
        if is_silent {
            silent.push(entry.clone());
        }
        rows.push(entry);
    }
    let code = if silent.is_empty() && l.malformed.is_empty() {
        0
    } else {
        2
    };
    Ok((
        code,
        json!({"at": now.format(), "rows": l.rows.len(), "open": open.len(), "silent": silent, "open_rows": rows,
        "malformed_lines": l.malformed.iter().map(|(n, e)| format!("line {n}: {e}")).collect::<Vec<_>>()}),
    ))
}
