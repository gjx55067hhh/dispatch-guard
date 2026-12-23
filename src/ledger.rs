//! Reader for the Agent Ratchet dispatch ledger (JSONL).
//!
//! Two layouts are accepted and folded into one row per dispatch id:
//! * snapshot rows — one JSON object per id (later lines update earlier ones);
//! * event rows — `{"event": "open"|"bind"|"report"|"amend"|"close", "id": ...}`.
//!
//! The ledger is only read, never rewritten.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Default, Clone)]
pub struct Ledger {
    pub rows: BTreeMap<String, Value>,
    /// (line number, error) for lines that could not be parsed or lacked an id.
    pub malformed: Vec<(usize, String)>,
    pub exists: bool,
}

fn merge(dst: &mut Value, src: &Map<String, Value>) {
    if !dst.is_object() {
        *dst = Value::Object(Map::new());
    }
    let d = dst.as_object_mut().unwrap();
    for (k, v) in src {
        if v.is_null() && d.contains_key(k) && k != "closed_at" && k != "worker_id" {
            continue;
        }
        d.insert(k.clone(), v.clone());
    }
}

fn set_state(row: &mut Value, state: &str) {
    let obj = row.as_object_mut().unwrap();
    let a2a = obj.entry("a2a").or_insert_with(|| json!({}));
    if !a2a.is_object() {
        *a2a = json!({});
    }
    a2a["state"] = json!(state);
}

impl Ledger {
    pub fn load(path: &Path) -> Result<Ledger, String> {
        if !path.exists() {
            return Ok(Ledger {
                exists: false,
                ..Default::default()
            });
        }
        let bytes =
            std::fs::read(path).map_err(|e| format!("台账读取失败 {}: {e}", path.display()))?;
        let text = String::from_utf8_lossy(&bytes);
        Ok(Ledger::parse(&text))
    }

    pub fn parse(text: &str) -> Ledger {
        let mut l = Ledger {
            exists: true,
            ..Default::default()
        };
        for (i, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let v: Value = match serde_json::from_str(line) {
                Ok(v) => v,
                Err(e) => {
                    l.malformed.push((i + 1, format!("JSON 解析失败: {e}")));
                    continue;
                }
            };
            let Some(obj) = v.as_object() else {
                l.malformed.push((i + 1, "行不是 JSON 对象".into()));
                continue;
            };
            let Some(id) = obj
                .get("id")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string())
            else {
                l.malformed.push((i + 1, "缺少字符串字段 id".into()));
                continue;
            };
            let event = obj
                .get("event")
                .and_then(|e| e.as_str())
                .map(|s| s.to_string());
            let row = l.rows.entry(id.clone()).or_insert_with(|| json!({}));
            match event.as_deref() {
                None => merge(row, obj),
                Some(ev) => {
                    let mut fields = obj.clone();
                    fields.remove("event");
                    match ev {
                        "open" => {
                            merge(row, &fields);
                            if row.get("status").is_none() {
                                row["status"] = json!("open");
                            }
                            if row.get("a2a").and_then(|a| a.get("state")).is_none() {
                                set_state(row, "TASK_STATE_SUBMITTED");
                            }
                        }
                        "bind" => {
                            merge(row, &fields);
                            set_state(row, "TASK_STATE_WORKING");
                        }
                        "report" => {
                            let note = fields.get("note").cloned();
                            let at = fields.get("at").cloned();
                            let mut f = fields.clone();
                            f.remove("note");
                            merge(row, &f);
                            if let Some(n) = note {
                                let reps = row
                                    .as_object_mut()
                                    .unwrap()
                                    .entry("reports")
                                    .or_insert_with(|| json!([]));
                                if !reps.is_array() {
                                    *reps = json!([]);
                                }
                                reps.as_array_mut()
                                    .unwrap()
                                    .push(json!({"at": at, "note": n}));
                            }
                        }
                        "amend" => {
                            let mut f = fields.clone();
                            f.remove("amendment");
                            merge(row, &f);
                            if let Some(a) = fields.get("amendment").cloned() {
                                let am = row
                                    .as_object_mut()
                                    .unwrap()
                                    .entry("amendments")
                                    .or_insert_with(|| json!([]));
                                if !am.is_array() {
                                    *am = json!([]);
                                }
                                am.as_array_mut().unwrap().push(a);
                            }
                        }
                        "close" => {
                            merge(row, &fields);
                            row["status"] = json!("closed");
                            set_state(row, "TASK_STATE_COMPLETED");
                        }
                        other => {
                            merge(row, &fields);
                            l.malformed
                                .push((i + 1, format!("未知事件类型 {other:?}（已按字段合并）")));
                        }
                    }
                }
            }
            if row.get("id").is_none() {
                row["id"] = json!(id);
            }
        }
        l
    }

    pub fn get(&self, id: &str) -> Option<&Value> {
        self.rows.get(id)
    }

    pub fn open_rows(&self) -> Vec<&Value> {
        self.rows
            .values()
            .filter(|r| r.get("status").and_then(|s| s.as_str()) == Some("open"))
            .collect()
    }
}
