//! Closure ledger check (port of closure_ledger_check.py).

use regex::Regex;
use serde::Serialize;
use std::sync::OnceLock;

#[derive(Debug, Default, Serialize)]
pub struct ClosureResult {
    pub open: usize,
    pub done: usize,
    pub overdue: usize,
    pub open_items: Vec<String>,
    pub overdue_items: Vec<String>,
}

impl ClosureResult {
    /// 0 all closed · 1 open items · 2 overdue items.
    pub fn exit_code(&self) -> i32 {
        if self.open == 0 {
            0
        } else if self.overdue > 0 {
            2
        } else {
            1
        }
    }
}

pub fn closure_check(text: &str, now: (u32, u32)) -> ClosureResult {
    static ITEM: OnceLock<Regex> = OnceLock::new();
    static DUE: OnceLock<Regex> = OnceLock::new();
    let item = ITEM.get_or_init(|| Regex::new(r"^\s*-\s*\[( |x|X)\]\s*(.+)").unwrap());
    let due = DUE.get_or_init(|| Regex::new(r"判时[:：]\s*(\d{1,2}):(\d{2})").unwrap());
    let mut r = ClosureResult::default();
    for ln in text.lines() {
        let Some(c) = item.captures(ln) else { continue };
        let t = c[2].trim().to_string();
        if c[1].eq_ignore_ascii_case("x") {
            r.done += 1;
            continue;
        }
        if let Some(d) = due.captures(&t) {
            let h: u32 = d[1].parse().unwrap_or(99);
            let m: u32 = d[2].parse().unwrap_or(99);
            if h < 24 && m < 60 && now > (h, m) {
                r.overdue_items.push(t.clone());
            }
        }
        r.open_items.push(t);
    }
    r.open = r.open_items.len();
    r.overdue = r.overdue_items.len();
    r
}
