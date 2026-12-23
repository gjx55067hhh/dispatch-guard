mod common;
use common::*;
use dispatch_guard::config::Config;
use dispatch_guard::pool::{audit_manifest, manifest_init, pool_check};
use serde_json::json;

fn has(v: &[String], needle: &str) -> bool {
    v.iter().any(|f| f.contains(needle))
}

fn good() -> serde_json::Value {
    let items = json!(["前端施工", "外部审计复跑"]);
    json!({
      "open_items": items,
      "assignments": {
        "前端施工": {"pool": "remote", "model": "model-r", "kind": "code"},
        "外部审计复跑": {"pool": "api", "model": "model-a", "kind": "audit"}
      },
      "blocked": {},
      "pools": {
        "subagent": {"state": "idle", "idle_reason": "审计与施工分别由 api/remote 承担，本体不分身"},
        "remote": {"state": "busy", "task": "施工"},
        "worktree": {"state": "idle", "idle_reason": "等边界：本轮无该池活"},
        "api": {"state": "busy", "task": "审计"},
        "browser": {"state": "idle", "idle_reason": "等边界：本轮无浏览器活"},
        "peer": {"state": "idle", "idle_reason": "等边界：本轮无 peer 活"}
      }
    })
}

#[test]
fn good_manifest_passes() {
    let e = pool_check(&good(), &Config::default());
    assert!(e.is_empty(), "{e:?}");
}

#[test]
fn missing_pool_and_bad_legacy_manifest_fail() {
    let m = json!({"open_items": ["a"], "assignments": {"a": "subagent"}, "pools": {"subagent": {"state": "busy", "task": "a"}}});
    let e = pool_check(&m, &Config::default());
    assert!(has(&e, "未填报水位"), "{e:?}");
    assert!(has(&e, "pool/model"), "{e:?}");
}

#[test]
fn all_subagent_code_with_idle_remote_fails_unless_memory_measured() {
    let mut m = good();
    m["open_items"] = json!(["前端待办重设计施工", "时序错位修复"]);
    m["assignments"] = json!({
        "前端待办重设计施工": {"pool": "subagent", "model": "model-s", "kind": "code"},
        "时序错位修复": {"pool": "subagent", "model": "model-s", "kind": "code"}
    });
    m["pools"]["subagent"] = json!({"state": "busy", "task": "施工"});
    m["pools"]["remote"] = json!({"state": "idle", "idle_reason": "无适配活",
        "idle_detail": {"前端待办重设计施工": "x", "时序错位修复": "y"}});
    m["pools"]["api"] = json!({"state": "idle", "idle_reason": "等边界"});
    assert!(has(&pool_check(&m, &Config::default()), "全派 subagent"));
    m["pools"]["remote"]["idle_reason"] = json!("内存红线: 实测空闲2.1GB<3GB 不派新工人");
    let e = pool_check(&m, &Config::default());
    assert!(!has(&e, "全派 subagent"), "{e:?}");
    m["pools"]["remote"]["idle_reason"] = json!("内存红线: 实测空闲4GB 不派新工人");
    assert!(has(&pool_check(&m, &Config::default()), "全派 subagent"));
    m["pools"]["remote"]["idle_reason"] = json!("内存红线: 实测空闲900MB 不派新工人");
    assert!(!has(&pool_check(&m, &Config::default()), "全派 subagent"));
}

#[test]
fn no_fit_reason_must_explain_each_item() {
    let mut m = good();
    m["pools"]["worktree"] = json!({"state": "idle", "idle_reason": "无适配活"});
    let e = pool_check(&m, &Config::default());
    assert!(has(&e, "未逐开项说明"), "{e:?}");
    m["pools"]["worktree"]["idle_detail"] = json!({"前端施工": "无通道", "外部审计复跑": "无通道"});
    assert!(!has(&pool_check(&m, &Config::default()), "未逐开项说明"));
}

#[test]
fn unassigned_item_missing_model_and_illegal_pool() {
    let mut m = good();
    m["assignments"].as_object_mut().unwrap().remove("前端施工");
    assert!(has(&pool_check(&m, &Config::default()), "未分派"));
    let mut m = good();
    m["blocked"] = json!({"前端施工": "等输入"});
    m["assignments"].as_object_mut().unwrap().remove("前端施工");
    m["assignments"]["外部审计复跑"]["pool"] = json!("api");
    m["pools"]["remote"] = json!({"state": "idle", "idle_reason": "前端施工被堵"});
    let e = pool_check(&m, &Config::default());
    assert!(!has(&e, "未分派"), "{e:?}");
    let mut m = good();
    m["assignments"]["前端施工"]["model"] = json!("");
    assert!(has(&pool_check(&m, &Config::default()), "缺 model"));
    let mut m = good();
    m["assignments"]["前端施工"]["pool"] = json!("nowhere");
    assert!(has(&pool_check(&m, &Config::default()), "池非法"));
}

#[test]
fn busy_without_task_idle_without_reason_illegal_state() {
    let mut m = good();
    m["pools"]["remote"] = json!({"state": "busy"});
    assert!(has(&pool_check(&m, &Config::default()), "busy 无任务"));
    let mut m = good();
    m["pools"]["worktree"] = json!({"state": "idle"});
    assert!(has(&pool_check(&m, &Config::default()), "idle 无理由"));
    let mut m = good();
    m["pools"]["worktree"] = json!({"state": "sleeping"});
    assert!(has(&pool_check(&m, &Config::default()), "state 非法"));
}

#[test]
fn audit_detects_fake_fill_patterns() {
    let cfg = Config::default();
    let now = 1_798_000_000.0; // after any retired-pool cutoff
    let (f, _) = audit_manifest(&good(), now, &cfg);
    assert!(f.is_empty(), "{f:?}");

    let mut m = good();
    m["pools"]["legacy"] = json!({"state": "idle", "idle_reason": "x"});
    assert!(has(&audit_manifest(&m, now, &cfg).0, "划掉池"));

    let mut m = good();
    m["pools"]["remote"] = json!({"state": "idle", "idle_reason": "空闲"});
    assert!(has(&audit_manifest(&m, now, &cfg).0, "自相矛盾"));

    let mut m = good();
    m["pools"]["worktree"] = json!({"state": "busy", "task": "幽灵任务"});
    assert!(has(&audit_manifest(&m, now, &cfg).0, "虚报 busy"));

    let mut m = good();
    m["assignments"]["前端施工"]["model"] = json!("TODO");
    assert!(has(&audit_manifest(&m, now, &cfg).0, "占位"));

    let mut m = good();
    m["open_items"] = json!(["前端施工", "前端施工", "外部审计复跑"]);
    assert!(has(&audit_manifest(&m, now, &cfg).0, "重复"));

    let mut m = good();
    m["pools"]["subagent"]["idle_reason"] = json!("无活");
    m["pools"]["worktree"]["idle_reason"] = json!("无活");
    m["pools"]["browser"]["idle_reason"] = json!("无活");
    let (_, w) = audit_manifest(&m, now, &cfg);
    assert!(has(&w, "模板"), "{w:?}");
}

#[test]
fn init_skeleton_fails_until_filled() {
    let m = manifest_init(&["a".into(), "b".into()], &Config::default());
    assert!(!pool_check(&m, &Config::default()).is_empty());
    assert_eq!(m["open_items"].as_array().unwrap().len(), 2);
}

#[test]
fn cli_pool_commands() {
    let td = tempfile::tempdir().unwrap();
    let p = td.path().join("pool-manifest-1.json");
    let o = run(&["pool", "init", p.to_str().unwrap(), "--items", "a,b"]);
    assert_eq!(code(&o), 0, "{}", all(&o));
    let o = run(&["pool", "check", p.to_str().unwrap()]);
    assert_eq!(code(&o), 2, "{}", all(&o));
    fs_write_good(&p);
    let o = run(&["pool", "check", p.to_str().unwrap()]);
    assert_eq!(code(&o), 0, "{}", all(&o));
    let o = run(&[
        "pool",
        "audit",
        "--dirs",
        td.path().to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(code(&o), 0, "{}", all(&o));
    let empty = tempfile::tempdir().unwrap();
    let o = run(&["pool", "audit", "--dirs", empty.path().to_str().unwrap()]);
    assert_eq!(code(&o), 2, "{}", all(&o));
    assert!(all(&o).contains("缺填"));
    let o = run(&["pool", "self-test"]);
    assert_eq!(code(&o), 0, "{}", all(&o));
    let o = run(&["pool", "check", "/nonexistent.json"]);
    assert_eq!(code(&o), 1);
}

fn fs_write_good(p: &std::path::Path) {
    std::fs::write(p, serde_json::to_string_pretty(&good()).unwrap()).unwrap();
}

#[test]
fn cli_pool_audit_stale_manifest_fails() {
    let td = tempfile::tempdir().unwrap();
    let p = td.path().join("pool-manifest-old.json");
    fs_write_good(&p);
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(100 * 3600);
    std::fs::File::options()
        .write(true)
        .open(&p)
        .unwrap()
        .set_modified(old)
        .unwrap();
    let o = run(&["pool", "audit", "--dirs", td.path().to_str().unwrap()]);
    assert_eq!(code(&o), 2, "{}", all(&o));
    assert!(all(&o).contains("未更新"));
}

#[test]
fn custom_pool_config_is_honoured() {
    let cfg = Config::from_toml("pools = [\"alpha\", \"beta\"]\ncode_pool = \"beta\"\n").unwrap();
    let m = json!({"open_items": [], "assignments": {}, "pools": {
        "alpha": {"state": "idle", "idle_reason": ""}, "beta": {"state": "idle", "idle_reason": ""}}});
    assert!(pool_check(&m, &cfg).is_empty());
    assert!(Config::from_toml("pools = []").is_err());
}
