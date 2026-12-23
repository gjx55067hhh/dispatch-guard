//! Pool manifest gate (proactive_pool_check.py + pool_manifest_gate.py) and
//! on-disk manifest audit (pool_manifest_audit.py).

use crate::config::Config;
use regex::Regex;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const CODE_KINDS: [&str; 5] = ["code", "代码", "代码施工", "施工", "开发"];
const CODE_WORDS: [&str; 9] = [
    "代码", "施工", "前端", "后端", "修复", "开发", "重构", "bug", "Bug",
];
const PLACEHOLDER: [&str; 7] = [
    "todo",
    "xxx",
    "待填",
    "待定",
    "模型名",
    "tbd",
    "placeholder",
];

fn s(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(x)) => x.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// True when the manifest uses Agent Ratchet's total/open/closed shape.
pub fn is_ratchet_manifest(m: &Value) -> bool {
    let Some(pools) = m.get("pools").and_then(|p| p.as_object()) else {
        return false;
    };
    if m.get("schema_version").is_some() || m.get("generated_at").is_some() {
        return pools
            .values()
            .any(|v| v.get("total").is_some() && v.get("open").is_some());
    }
    pools
        .values()
        .any(|v| v.get("total").is_some() && v.get("open").is_some() && v.get("state").is_none())
}

fn derive_state(entry: &Value) -> (String, String, String) {
    // Handover-format entry. Agent Ratchet manifests (total/open/closed) are
    // routed to audit_ratchet_manifest before this is reached.
    (
        s(entry.get("state")),
        s(entry.get("task")),
        s(entry.get("idle_reason")),
    )
}

fn audit_ratchet_manifest(m: &Value, cfg: &Config) -> (Vec<String>, Vec<String>) {
    let mut fails = Vec::new();
    let warns = Vec::new();
    let empty = serde_json::Map::new();
    let pools = m.get("pools").and_then(|p| p.as_object()).unwrap_or(&empty);
    for p in &cfg.pools {
        let Some(entry) = pools.get(p) else {
            fails.push(format!("pool {p} 未填报水位"));
            continue;
        };
        let open = entry.get("open").and_then(|v| v.as_u64());
        let total = entry.get("total").and_then(|v| v.as_u64());
        let closed = entry.get("closed").and_then(|v| v.as_u64());
        if open.is_none() || total.is_none() {
            fails.push(format!("pool {p} 缺 total/open（Ratchet 清单字段）"));
            continue;
        }
        let open = open.unwrap();
        let total = total.unwrap();
        let items_len = entry
            .get("open_items")
            .and_then(|a| a.as_array())
            .map(|a| a.len() as u64)
            .unwrap_or(0);
        if open != items_len {
            fails.push(format!(
                "pool {p} open ({open}) != len(open_items) ({items_len})"
            ));
        }
        if let Some(c) = closed {
            if open + c > total {
                fails.push(format!(
                    "pool {p} open+closed ({open}+{c}) > total ({total})"
                ));
            }
        }
    }
    let stale: Vec<&String> = pools.keys().filter(|p| !cfg.pools.contains(p)).collect();
    if !stale.is_empty() {
        fails.push(format!(
            "含非当前池集/划掉池 {stale:?}（退役池 {:?} 不归调度）",
            cfg.retired_pools
        ));
    }
    (fails, warns)
}

fn is_code(item: &str, entry: Option<&Value>) -> bool {
    if let Some(Value::Object(e)) = entry {
        if CODE_KINDS.contains(&s(e.get("kind")).trim()) {
            return true;
        }
    }
    CODE_WORDS.iter().any(|w| item.contains(w)) || item.contains("BUG")
}

fn mem_free_gb(reason: &str) -> Option<f64> {
    if !reason.contains("实测") {
        return None;
    }
    static C: OnceLock<Regex> = OnceLock::new();
    let re = C.get_or_init(|| Regex::new(r"(?i)(\d+(?:\.\d+)?)\s*(GB|G|MB|M)\b").unwrap());
    let c = re.captures(reason)?;
    let v: f64 = c[1].parse().ok()?;
    Some(if c[2].to_uppercase().starts_with('M') {
        v / 1024.0
    } else {
        v
    })
}

/// Manifest gate. Returns findings; empty = pass.
pub fn pool_check(m: &Value, cfg: &Config) -> Vec<String> {
    if is_ratchet_manifest(m) {
        return audit_ratchet_manifest(m, cfg).0;
    }
    let mut errs = Vec::new();
    let Some(obj) = m.as_object() else {
        return vec!["manifest 不是 JSON 对象".into()];
    };
    let empty = serde_json::Map::new();
    let pools = match obj.get("pools") {
        Some(Value::Object(p)) => p,
        None | Some(Value::Null) => &empty,
        Some(_) => {
            errs.push("pools 字段不是对象".into());
            &empty
        }
    };
    let items: Vec<String> = match obj.get("open_items") {
        Some(Value::Array(a)) => a.iter().map(|x| s(Some(x))).collect(),
        None | Some(Value::Null) => vec![],
        Some(_) => {
            errs.push("open_items 字段不是数组".into());
            vec![]
        }
    };
    let asg = match obj.get("assignments") {
        Some(Value::Object(a)) => a,
        None | Some(Value::Null) => &empty,
        Some(_) => {
            errs.push("assignments 字段不是对象".into());
            &empty
        }
    };
    let blocked = obj
        .get("blocked")
        .and_then(|b| b.as_object())
        .unwrap_or(&empty);

    for p in &cfg.pools {
        let v = pools
            .get(p)
            .filter(|v| !v.is_null() && v.as_object().map(|o| !o.is_empty()).unwrap_or(false));
        let Some(v) = v else {
            if pools.get(p).map(|v| v.is_object()).unwrap_or(false) {
                errs.push(format!("pool {p} state 非法"));
            } else {
                errs.push(format!("pool {p} 未填报水位"));
            }
            continue;
        };
        let (state, task, idle_reason) = derive_state(v);
        if state == "busy" && task.is_empty() {
            errs.push(format!("pool {p} busy 无任务"));
        }
        if state == "idle" && !items.is_empty() && idle_reason.is_empty() && !is_ratchet_manifest(m)
        {
            errs.push(format!("pool {p} 有开项却 idle 无理由"));
        }
        if state != "busy" && state != "idle" {
            errs.push(format!("pool {p} state 非法"));
        }
        let reason = idle_reason;
        if state == "idle" && !items.is_empty() && reason.contains("无适配活") {
            let detail = v.get("idle_detail").and_then(|d| d.as_object());
            let missing: Vec<String> = items
                .iter()
                .filter(|it| {
                    let d = detail
                        .and_then(|d| d.get(*it))
                        .map(|x| s(Some(x)))
                        .unwrap_or_default();
                    d.trim().is_empty() && !reason.contains(it.as_str())
                })
                .cloned()
                .collect();
            if !missing.is_empty() {
                errs.push(format!(
                    "pool {p} idle_reason「无适配活」未逐开项说明，缺: {missing:?}（idle_detail 逐项写为何不适配，或理由文本逐项点名）"
                ));
            }
        }
    }
    let mut code_items: Vec<(String, String)> = Vec::new();
    for it in &items {
        let assigned = asg.get(it);
        if assigned.is_none() && !blocked.contains_key(it) {
            errs.push(format!("开项未分派未标堵: {it}"));
            continue;
        }
        if let Some(e) = assigned {
            let Some(eo) = e.as_object() else {
                errs.push(format!(
                    "开项分派缺 pool/model 字段: {it}->{}（须 {{\"pool\":池,\"model\":模型,\"kind\":活类}}）",
                    serde_json::to_string(e).unwrap_or_default()
                ));
                continue;
            };
            let pool = s(eo.get("pool"));
            if !cfg.pools.contains(&pool) {
                errs.push(format!("开项分派池非法: {it}->{pool}"));
            }
            if s(eo.get("model")).trim().is_empty() {
                errs.push(format!(
                    "开项分派缺 model 字段: {it}（派了哪个模型必须入账）"
                ));
            }
            if is_code(it, Some(e)) {
                code_items.push((it.clone(), pool));
            }
        }
    }
    let cp = pools.get(&cfg.code_pool);
    let cp_state = cp.map(|v| derive_state(v).0).unwrap_or_default();
    if !code_items.is_empty()
        && code_items.iter().all(|(_, p)| p == "subagent")
        && cp_state == "idle"
    {
        let free = mem_free_gb(&cp.map(|v| s(v.get("idle_reason"))).unwrap_or_default());
        if free.map(|f| f >= 3.0).unwrap_or(true) {
            let names: Vec<&String> = code_items.iter().map(|(i, _)| i).collect();
            errs.push(format!(
                "代码施工类开项全派 subagent 且 {} idle: {names:?}（{} 闲置须 idle_reason 含内存实测数且空闲<3GB，如「实测空闲2.1GB」；否则至少一路代码活派 {}）",
                cfg.code_pool, cfg.code_pool, cfg.code_pool
            ));
        }
    }
    errs
}

/// Skeleton manifest for `pool init`.
pub fn manifest_init(items: &[String], cfg: &Config) -> Value {
    let mut asg = serde_json::Map::new();
    for i in items {
        asg.insert(i.clone(), json!({"pool": "", "model": "", "kind": ""}));
    }
    let mut pools = serde_json::Map::new();
    for p in &cfg.pools {
        pools.insert(
            p.clone(),
            json!({"state": "idle", "idle_reason": "", "idle_detail": {}}),
        );
    }
    json!({"open_items": items, "assignments": asg, "blocked": {}, "pools": pools})
}

/// False-fill audit of one manifest. `mtime` is unix seconds.
pub fn audit_manifest(m: &Value, _mtime: f64, cfg: &Config) -> (Vec<String>, Vec<String>) {
    if is_ratchet_manifest(m) {
        return audit_ratchet_manifest(m, cfg);
    }
    let mut fails: Vec<String> = pool_check(m, cfg)
        .into_iter()
        .map(|e| format!("pool_check: {e}"))
        .collect();
    let mut warns = Vec::new();
    let empty = serde_json::Map::new();
    let pools = m.get("pools").and_then(|p| p.as_object()).unwrap_or(&empty);
    let asg = m
        .get("assignments")
        .and_then(|p| p.as_object())
        .unwrap_or(&empty);
    let items: Vec<String> = m
        .get("open_items")
        .and_then(|a| a.as_array())
        .map(|a| a.iter().map(|x| s(Some(x))).collect())
        .unwrap_or_default();
    let stale: Vec<&String> = pools.keys().filter(|p| !cfg.pools.contains(p)).collect();
    if !stale.is_empty() {
        fails.push(format!(
            "含非当前池集/划掉池 {stale:?}（退役池 {:?} 不归调度）",
            cfg.retired_pools
        ));
    }
    let mut assigned: Vec<String> = Vec::new();
    for (it, e) in asg {
        let Some(eo) = e.as_object() else { continue };
        let pool = s(eo.get("pool"));
        if !cfg.pools.contains(&pool) {
            fails.push(format!("开项派给非当前池: {it}->{pool}"));
        }
        if pools
            .get(&pool)
            .map(|v| derive_state(v).0 == "idle")
            .unwrap_or(false)
        {
            fails.push(format!("自相矛盾: {it} 派给 {pool} 但该池报 idle"));
        }
        let model = s(eo.get("model")).trim().to_lowercase();
        if PLACEHOLDER.iter().any(|p| model.contains(p)) {
            fails.push(format!(
                "model 占位虚填: {it} model={:?}",
                s(eo.get("model"))
            ));
        }
        assigned.push(pool);
    }
    for (p, v) in pools {
        if derive_state(v).0 == "busy" && !assigned.contains(p) && !cfg.busy_exempt.contains(p) {
            fails.push(format!(
                "虚报 busy: 池 {p} 报 busy「{}」但 assignments 无一项派给它",
                s(v.get("task"))
            ));
        }
    }
    let mut uniq = items.clone();
    uniq.sort();
    uniq.dedup();
    if uniq.len() != items.len() {
        fails.push("open_items 有重复项".into());
    }
    if items.is_empty() && pools.values().any(|v| derive_state(v).0 == "busy") {
        fails.push("open_items 空但有池 busy，矛盾".into());
    }
    let reasons: Vec<String> = pools
        .values()
        .filter(|v| derive_state(v).0 == "idle")
        .map(|v| s(v.get("idle_reason")))
        .collect();
    let mut seen = Vec::new();
    for r in &reasons {
        if r.is_empty() || seen.contains(r) {
            continue;
        }
        seen.push(r.clone());
        let n = reasons.iter().filter(|x| *x == r).count();
        if n >= 3 && crate::text::clen(r) < 20 {
            warns.push(format!(
                "{n} 池 idle_reason 逐字相同且过短「{r}」，疑模板打发"
            ));
        }
    }
    (fails, warns)
}

fn mtime_secs(p: &Path) -> f64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// Find manifests: `*pool-manifest*.json` in each dir, plus any `*.json` inside
/// a directory named `pool-manifests`. Sorted by mtime ascending.
pub fn find_manifests(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(d) else {
            continue;
        };
        let is_store = d
            .file_name()
            .map(|n| n == "pool-manifests")
            .unwrap_or(false);
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_file() {
                continue;
            }
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if !name.ends_with(".json") {
                continue;
            }
            if name.contains("pool-manifest") || is_store {
                out.push(p);
            }
        }
    }
    out.sort_by(|a, b| {
        mtime_secs(a)
            .partial_cmp(&mtime_secs(b))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(b))
    });
    out.dedup();
    out
}

#[derive(Debug, Default, serde::Serialize)]
pub struct AuditReport {
    pub manifests_found: usize,
    pub latest: Option<String>,
    pub latest_age_h: Option<f64>,
    pub fails: Vec<String>,
    pub warns: Vec<String>,
}

/// Audit manifests on disk: missing/stale latest file plus false-fill checks.
pub fn audit_dirs(dirs: &[PathBuf], max_age_h: f64, now: f64) -> AuditReport {
    let files = find_manifests(dirs);
    let mut rep = AuditReport {
        manifests_found: files.len(),
        ..Default::default()
    };
    let Some(latest) = files.last() else {
        rep.fails.push(format!(
            "缺填: 扫描目录 {:?} 内无任何 pool manifest",
            dirs.iter()
                .map(|d| d.display().to_string())
                .collect::<Vec<_>>()
        ));
        return rep;
    };
    let mt = mtime_secs(latest);
    let age_h = (now - mt) / 3600.0;
    rep.latest = Some(latest.display().to_string());
    rep.latest_age_h = Some((age_h * 10.0).round() / 10.0);
    if age_h > max_age_h {
        rep.fails.push(format!(
            "缺填: 最新 manifest {} 已 {age_h:.1}h 未更新（上限 {max_age_h}h，编排轮/派工回合应填池 manifest）",
            latest.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
        ));
    }
    let parsed = std::fs::read_to_string(latest)
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()));
    match parsed {
        Err(e) => rep
            .fails
            .push(format!("最新 manifest 解析失败 {}: {e}", latest.display())),
        Ok(m) => {
            let (f, w) = audit_manifest(&m, mt, &Config::default());
            rep.fails.extend(f);
            rep.warns.extend(w);
        }
    }
    rep
}

/// Same as [`audit_dirs`] with an explicit config.
pub fn audit_dirs_cfg(dirs: &[PathBuf], max_age_h: f64, now: f64, cfg: &Config) -> AuditReport {
    let mut rep = audit_dirs(dirs, max_age_h, now);
    if let Some(latest) = rep.latest.clone() {
        if let Ok(m) = std::fs::read_to_string(&latest)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()))
        {
            rep.fails.retain(|f| {
                !f.starts_with("pool_check: ")
                    && !f.starts_with("含非当前池集")
                    && !f.starts_with("开项派给非当前池")
                    && !f.starts_with("自相矛盾")
                    && !f.starts_with("model 占位")
                    && !f.starts_with("虚报 busy")
                    && !f.starts_with("open_items")
            });
            rep.warns.clear();
            let mt = mtime_secs(Path::new(&latest));
            let (f, w) = audit_manifest(&m, mt, cfg);
            rep.fails.extend(f);
            rep.warns.extend(w);
        }
    }
    rep
}

fn pools_fixture(cfg: &Config, busy: &[&str], idle_reason: &str) -> serde_json::Map<String, Value> {
    let mut m = serde_json::Map::new();
    for p in &cfg.pools {
        if busy.contains(&p.as_str()) {
            m.insert(p.clone(), json!({"state": "busy", "task": "施工"}));
        } else {
            m.insert(
                p.clone(),
                json!({"state": "idle", "idle_reason": idle_reason}),
            );
        }
    }
    m
}

/// Built-in self-test for gate + audit.
pub fn self_test(cfg: &Config) -> (bool, Vec<String>) {
    let mut log = Vec::new();
    let mut ok = true;
    let mut case = |name: &str, pass: bool| {
        log.push(format!("{} {name}", if pass { "PASS" } else { "FAIL" }));
        ok &= pass;
    };
    let bad = json!({"open_items": ["x"], "assignments": {}, "pools": {}});
    case("坏例缺池FAIL", !pool_check(&bad, cfg).is_empty());
    let items = json!(["前端施工", "外部审计复跑"]);
    let mut pools = pools_fixture(cfg, &[&cfg.code_pool, "api"], "等边界：本轮无该池活");
    if !cfg.pools.iter().any(|p| p == "api") {
        pools = pools_fixture(cfg, &[&cfg.code_pool], "等边界：本轮无该池活");
    }
    let audit_pool = if cfg.pools.iter().any(|p| p == "api") {
        "api"
    } else {
        cfg.code_pool.as_str()
    };
    let good = json!({"open_items": items,
        "assignments": {"前端施工": {"pool": cfg.code_pool, "model": "model-r", "kind": "code"},
                        "外部审计复跑": {"pool": audit_pool, "model": "model-a", "kind": "audit"}},
        "blocked": {}, "pools": pools});
    case("绿例齐全PASS", pool_check(&good, cfg).is_empty());
    let legacy = json!({"open_items": ["a"], "assignments": {"a": "subagent"}, "pools": {"subagent": {"state": "busy", "task": "a"}}});
    case("旧式字符串分派FAIL", !pool_check(&legacy, cfg).is_empty());
    let (f, _) = audit_manifest(&good, 0.0, cfg);
    case("审计绿例放行", f.is_empty());
    let mut m = good.clone();
    m["assignments"]["前端施工"]["model"] = json!("tbd");
    case(
        "审计占位model被抓",
        audit_manifest(&m, 0.0, cfg)
            .0
            .iter()
            .any(|x| x.contains("占位")),
    );
    (ok, log)
}
