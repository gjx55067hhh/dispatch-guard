//! Two-end drift register (port of drift_register_gate.py), append-only JSONL.
//! Hardening over the source: `close` refuses unknown or already-closed items,
//! and appends take an exclusive file lock (via jsonl::append_jsonl).

use crate::jsonl::append_jsonl;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct DriftItem {
    pub item: String,
    pub fix_end: String,
    pub sync_end: String,
    pub note: String,
    pub status: String,
    pub evidence: String,
}

pub struct DriftRegister {
    pub path: PathBuf,
    pub items: BTreeMap<String, DriftItem>,
    pub malformed: Vec<(usize, String)>,
}

fn s(v: Option<&Value>) -> String {
    v.and_then(|x| x.as_str()).unwrap_or("").to_string()
}

impl DriftRegister {
    pub fn load(path: &Path) -> Result<DriftRegister, String> {
        let mut items = BTreeMap::new();
        let mut malformed = Vec::new();
        if path.exists() {
            let text = std::fs::read_to_string(path).map_err(|e| format!("登记册读取失败: {e}"))?;
            for (i, line) in text.lines().enumerate() {
                if line.trim().is_empty() {
                    continue;
                }
                let e: Value = match serde_json::from_str(line) {
                    Ok(v) => v,
                    Err(err) => {
                        malformed.push((i + 1, err.to_string()));
                        continue;
                    }
                };
                let item = s(e.get("item"));
                match e.get("event").and_then(|x| x.as_str()) {
                    Some("add") => {
                        items.insert(
                            item.clone(),
                            DriftItem {
                                item,
                                fix_end: s(e.get("fix_end")),
                                sync_end: s(e.get("sync_end")),
                                note: s(e.get("note")),
                                status: "open".into(),
                                evidence: String::new(),
                            },
                        );
                    }
                    Some("close") => {
                        if let Some(it) = items.get_mut(&item) {
                            it.status = "closed".into();
                            it.evidence = s(e.get("evidence"));
                        }
                    }
                    _ => malformed.push((i + 1, "未知事件".into())),
                }
            }
        }
        Ok(DriftRegister {
            path: path.to_path_buf(),
            items,
            malformed,
        })
    }

    fn append(&self, e: &Value) -> Result<(), String> {
        append_jsonl(&self.path, e)
    }

    pub fn add(
        &mut self,
        item: &str,
        fix_end: &str,
        sync_end: &str,
        note: &str,
    ) -> Result<bool, String> {
        if item.trim().is_empty() {
            return Err("add 须 --item".into());
        }
        if let Some(it) = self.items.get(item) {
            if it.status == "open" {
                return Ok(false);
            }
        }
        self.append(&json!({"event": "add", "item": item, "fix_end": fix_end, "sync_end": sync_end, "note": note, "ts": crate::timeutil::now_stamp()}))?;
        self.items.insert(
            item.into(),
            DriftItem {
                item: item.into(),
                fix_end: fix_end.into(),
                sync_end: sync_end.into(),
                note: note.into(),
                status: "open".into(),
                evidence: String::new(),
            },
        );
        Ok(true)
    }

    /// (pass, message)
    pub fn check_fix(&self, end: &str, item: &str) -> (bool, String) {
        match self.items.get(item) {
            Some(it) if it.status == "open" && it.fix_end == end => {
                (true, format!("PASS {item} 已登记待同步至 {}", it.sync_end))
            }
            Some(it) if it.status == "closed" => (true, format!("PASS {item} 已销项")),
            _ => (
                false,
                format!("FAIL 修{end}端「{item}」未登记另一端同步，先 add 登记再施工"),
            ),
        }
    }

    pub fn close(&mut self, item: &str, evidence: &str) -> Result<(), String> {
        if evidence.trim().is_empty() {
            return Err("FAIL close 须 --evidence 同步证据".into());
        }
        match self.items.get(item) {
            None => return Err(format!("FAIL 未登记的漂移不能销项: {item}")),
            Some(it) if it.status == "closed" => return Err(format!("FAIL 已销项: {item}")),
            _ => {}
        }
        self.append(&json!({"event": "close", "item": item, "evidence": evidence, "ts": crate::timeutil::now_stamp()}))?;
        let it = self.items.get_mut(item).unwrap();
        it.status = "closed".into();
        it.evidence = evidence.into();
        Ok(())
    }

    pub fn open_items(&self) -> Vec<&DriftItem> {
        self.items.values().filter(|i| i.status == "open").collect()
    }
}
