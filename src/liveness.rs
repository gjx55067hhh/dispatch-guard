//! Liveness checks (port of liveness_check.py): output freshness and the
//! report-text "last step evidence time" mode.

use crate::timeutil::Minute;
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn newest(path: &Path) -> (f64, u64) {
    let mt = |p: &Path| {
        std::fs::metadata(p)
            .ok()
            .map(|m| {
                let t = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0);
                (t, m.len())
            })
            .unwrap_or((0.0, 0))
    };
    if path.is_file() {
        return mt(path);
    }
    let mut best = (0.0, 0);
    let mut stack = vec![path.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p: PathBuf = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.is_file() {
                let cur = mt(&p);
                if cur.0 > best.0 || (cur.0 == best.0 && cur.1 > best.1) {
                    best = cur;
                }
            }
        }
    }
    best
}

/// Returns findings; empty = alive. Process liveness is informational only.
pub fn liveness_paths(paths: &[PathBuf], max_age: f64, _pid: Option<u32>) -> Vec<String> {
    let now = crate::timeutil::unix_now();
    let mut dead = Vec::new();
    for p in paths {
        let disp = p.display();
        if !p.exists() {
            dead.push(format!("{disp}: 不存在"));
            continue;
        }
        let (m, size) = newest(p);
        let age = now - m;
        if size == 0 {
            dead.push(format!("{disp}: 0 字节（无产出）"));
        } else if age > max_age {
            dead.push(format!(
                "{disp}: 最新产出已 {age:.0}s 未更新（阈值 {max_age:.0}s）"
            ));
        }
    }
    dead
}

pub fn pid_alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

/// Last step-evidence time in a report text, plus hit details.
pub fn last_step_evidence(report: &str, now: Minute) -> (Option<Minute>, Vec<String>) {
    static T: OnceLock<Regex> = OnceLock::new();
    static N: OnceLock<Regex> = OnceLock::new();
    static NEG: OnceLock<Regex> = OnceLock::new();
    let time_re = T.get_or_init(|| Regex::new(r"(\d{1,2}):(\d{2})").unwrap());
    let noun = N.get_or_init(|| Regex::new(r"字节|帧|日志|接触表|产物|证据|STATE|MB|KB").unwrap());
    let neg = NEG.get_or_init(|| Regex::new(r"无|未|没有|不").unwrap());
    let mut hits: Vec<(Minute, String)> = Vec::new();
    for clause in report.split(['。', '；', ';', '\n']) {
        let idx: Vec<(usize, char)> = clause.char_indices().collect();
        let cpos = |b: usize| idx.iter().position(|(i, _)| *i == b).unwrap_or(idx.len());
        for m in time_re.captures_iter(clause) {
            let whole = m.get(0).unwrap();
            let hh: u32 = m[1].parse().unwrap_or(99);
            let mm: u32 = m[2].parse().unwrap_or(99);
            if hh > 23 || mm > 59 {
                continue;
            }
            let cand = now.with_hm(hh, mm);
            if cand > now {
                continue;
            }
            let tpos = cpos(whole.start()) as i64;
            let mut found = false;
            for nm in noun.find_iter(clause) {
                let npos = cpos(nm.start()) as i64;
                if (npos - tpos).abs() <= 25 {
                    let before: String = clause[..nm.start()].chars().rev().take(6).collect();
                    if !neg.is_match(&before) {
                        found = true;
                        break;
                    }
                }
            }
            if found {
                hits.push((cand, clause.trim().chars().take(40).collect()));
            }
        }
    }
    if hits.is_empty() {
        return (None, vec![]);
    }
    hits.sort_by_key(|h| h.0);
    let last = hits.last().unwrap().0;
    (
        Some(last),
        hits.iter()
            .map(|h| format!("{}（{}）", h.0.format_hm(), h.1))
            .collect(),
    )
}

#[derive(Debug, serde::Serialize)]
pub struct StepEvidenceResult {
    pub ok: bool,
    pub last_evidence: Option<String>,
    pub gap_minutes: Option<f64>,
    pub threshold_minutes: f64,
    pub message: String,
    pub hits: Vec<String>,
}

pub fn step_evidence_check(report: &str, now: Minute, threshold: f64) -> StepEvidenceResult {
    let (last, hits) = last_step_evidence(report, now);
    match last {
        None => StepEvidenceResult {
            ok: false,
            last_evidence: None,
            gap_minutes: None,
            threshold_minutes: threshold,
            message: "DEAD/STALE: 判卡点：回报文本无步骤证据时间（无带时间戳的字节/帧数/日志/接触表/产物/证据；「X 分钟前有活动」「在代码工作区」不算步骤证据）".into(),
            hits,
        },
        Some(l) => {
            let gap = (now.mins - l.mins) as f64;
            let ok = gap <= threshold;
            let message = if ok {
                format!("OK: 末次步骤证据时间 {}，距今 {gap:.0} 分钟，未超 {threshold:.0} 分钟阈值", l.format_hm())
            } else {
                format!("DEAD/STALE: 判卡点：末次步骤证据时间 {}，距今 {gap:.0} 分钟，超 {threshold:.0} 分钟阈值", l.format_hm())
            };
            StepEvidenceResult { ok, last_evidence: Some(l.format_hm()), gap_minutes: Some(gap), threshold_minutes: threshold, message, hits }
        }
    }
}
