//! Zero-secret local demo: writes synthetic fixtures into a directory and runs
//! every gate on a green and a red case, checking the verdict is the expected one.

use crate::config::Config;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const GOOD_BRIEF: &str = "# 任务书：解析器修复\n\n## 过门记录\n已读 worker-dispatch §三 CORE 全文；已运行 preflight，输出摘要：\nOK: 任务书过门记录/四要素/汇报纪律（含水位）/附件/通道纪律齐全\n\n## 目标\n修复 ~/work/parser/parse.py 的「空行解析」bug，并补回归测试\n\n## 结束\n回归测试通过、红例被抓，报告落盘 ~/work/parser/report.md 并回报\n\n## 产出\n脚本 ~/work/parser/parse.py 与报告 ~/work/parser/report.md\n\n## 边界\n只改 parse.py 与其测试，不动其他模块\n\n## 汇报纪律\n阶段文件 ~/work/parser/stage.md，每10分钟写入水位；交接只交终局：结论/证据指针/缺口；工具大输出落文件留指针，回报只留摘要行\n\n## 附件\n- ~/work/parser/input.csv\n\n## 推演单\n- 必错排查：空行与注释行混淆、编码异常、未备份直接改文件，逐项红例验证\n";

pub const BAD_BRIEF: &str =
    "# 任务书：处理\n\n## 目标\n尽量优化一下（填写）\n\n## 汇报纪律\n做完回报我\n";

pub const GOOD_ACCEPTANCE: &str = "总数对账：声明总数 3 件，实际清单独立去重 2 件。\nEXP-07 缺失，清单中无此文件。\nBK-02.zip 重复登记，按一件计。\n产物 3602747B，ffprobe 实测通过，组装完成。\n不合格项：EXP-07, BK-02.zip\n裁决：不合格，差异 2 条\n";

pub const BAD_ACCEPTANCE: &str = "计划已定版落盘。\n总数 3，实际清单 2。\n不合格项：总数\n";

#[derive(Default)]
pub struct DemoReport {
    pub cases: Vec<Value>,
}

impl DemoReport {
    fn case(&mut self, name: &str, expect_pass: bool, actual_pass: bool, detail: Vec<String>) {
        self.cases.push(json!({"case": name, "expected": if expect_pass { "PASS" } else { "FAIL" },
            "actual": if actual_pass { "PASS" } else { "FAIL" }, "as_expected": expect_pass == actual_pass,
            "findings": detail.iter().take(3).collect::<Vec<_>>()}));
    }
    pub fn all_as_expected(&self) -> bool {
        self.cases.iter().all(|c| c["as_expected"] == true)
    }
}

fn manifest(cfg: &Config, good: bool) -> Value {
    let mut pools = serde_json::Map::new();
    for p in &cfg.pools {
        if p == &cfg.code_pool {
            pools.insert(p.clone(), json!({"state": "busy", "task": "前端施工"}));
        } else if p == "api" {
            pools.insert(p.clone(), json!({"state": "busy", "task": "外部审计复跑"}));
        } else {
            pools.insert(p.clone(), json!({"state": "idle", "idle_reason": if good { "等边界：本轮无该池活" } else { "无适配活" }}));
        }
    }
    let audit_pool = if cfg.pools.iter().any(|p| p == "api") {
        "api"
    } else {
        "subagent"
    };
    json!({"open_items": ["前端施工", "外部审计复跑"],
        "assignments": {
            "前端施工": {"pool": if good { cfg.code_pool.clone() } else { "subagent".to_string() }, "model": "model-r", "kind": "code"},
            "外部审计复跑": {"pool": audit_pool, "model": "model-a", "kind": "audit"}},
        "blocked": {}, "pools": pools})
}

/// Resolve ~ to the demo directory for the duration of a demo run, restoring the
/// previous HOME afterwards. The demo only runs as a one-shot CLI command.
struct DemoHome(Option<std::ffi::OsString>);

impl DemoHome {
    fn set(dir: &Path) -> Self {
        let prev = std::env::var_os("HOME");
        std::env::set_var("HOME", dir);
        DemoHome(prev)
    }
}

impl Drop for DemoHome {
    fn drop(&mut self) {
        match &self.0 {
            Some(h) => std::env::set_var("HOME", h),
            None => std::env::remove_var("HOME"),
        }
    }
}

pub fn run(dir: &Path, cfg: &Config) -> Result<(bool, Value), String> {
    std::fs::create_dir_all(dir.join("work/parser")).map_err(|e| e.to_string())?;
    // A relative --dir is resolved first so paths used internally are stable.
    let abs = std::fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let abs_dir: &Path = &abs;
    // Portable display: fixtures keep the ~/... evidence paths from GOOD_BRIEF and
    // ~ is resolved against the demo directory (see DemoHome), so generated files
    // never embed the machine's absolute path. The report always names the demo
    // directory "<demo-dir>", independent of where the demo ran.
    // Stable, location-independent label so fresh runs can be compared anywhere.
    let shown_dir = "<demo-dir>";
    let _home = DemoHome::set(abs_dir);
    let dir: &Path = abs_dir;
    std::fs::write(dir.join("work/parser/input.csv"), "a,b\n1,2\n").map_err(|e| e.to_string())?;
    // A demo run describes one fresh run: drop block records left by an earlier
    // run into the same directory so guard-blocks.jsonl does not accumulate.
    let _ = std::fs::remove_file(dir.join("guard-blocks.jsonl"));
    let good = dir.join("good-brief.md");
    let bad = dir.join("bad-brief.md");
    std::fs::write(&good, GOOD_BRIEF).map_err(|e| e.to_string())?;
    std::fs::write(&bad, BAD_BRIEF).map_err(|e| e.to_string())?;
    let mut rep = DemoReport::default();

    let v = crate::preflight::preflight(GOOD_BRIEF, None, cfg);
    rep.case("preflight green task book", true, v.ok, v.findings);
    let v = crate::preflight::preflight(BAD_BRIEF, None, cfg);
    rep.case("preflight shell task book", false, v.ok, v.findings);

    let opts = crate::gate::GateOptions::default();
    let v = crate::gate::dispatch_gate(&good, &opts, cfg);
    rep.case("dispatch gate green task book", true, v.ok, v.findings);
    let v = crate::gate::dispatch_gate(&bad, &opts, cfg);
    rep.case(
        "dispatch gate shell task book with placeholder",
        false,
        v.ok,
        v.findings,
    );

    let f = crate::brief::brief_content(GOOD_BRIEF);
    rep.case("brief content gate green", true, f.is_empty(), f);
    let f = crate::brief::brief_content(&GOOD_BRIEF.replace(
        "- 必错排查：空行与注释行混淆、编码异常、未备份直接改文件，逐项红例验证",
        "- 必错排查：无",
    ));
    rep.case("brief content gate missing pitfall", false, f.is_empty(), f);

    let packed = format!(
        "# 任务书：小站前端页面\n## 目标\n做前端页面\n{}",
        crate::pack::render_pack("frontend", &[], "", cfg)
    );
    let f = crate::pack::pack_check(&packed, cfg);
    rep.case(
        "pack gate fully packed frontend book",
        true,
        f.is_empty(),
        f,
    );
    let f = crate::pack::pack_check("# 任务书：小站前端页面\n## 目标\n做前端页面\n", cfg);
    rep.case("pack gate bare frontend book", false, f.is_empty(), f);

    let f = crate::pool::pool_check(&manifest(cfg, true), cfg);
    rep.case("pool manifest split across pools", true, f.is_empty(), f);
    let f = crate::pool::pool_check(&manifest(cfg, false), cfg);
    rep.case(
        "pool manifest code all on subagent, code pool idle",
        false,
        f.is_empty(),
        f,
    );
    std::fs::write(
        dir.join("pool-manifest-demo.json"),
        serde_json::to_string_pretty(&manifest(cfg, true)).unwrap(),
    )
    .map_err(|e| e.to_string())?;

    // ledger + spawn
    let ledger = dir.join("dispatch-ledger.jsonl");
    let rows = [
        json!({"id": "dsp-aaaaaaaa", "title": "demo open", "status": "open", "gate_output": "OK", "pool": "remote", "model": "model-r", "kind": "code",
               "taskbook": "~/good-brief.md", "report_interval_min": 10, "last_report_at": "2026-12-23 10:00:00", "a2a": {"state": "TASK_STATE_WORKING"}}),
        json!({"id": "dsp-bbbbbbbb", "title": "demo closed", "status": "closed", "gate_output": "OK", "pool": "api", "model": "model-a", "taskbook": ""}),
    ];
    std::fs::write(
        &ledger,
        rows.iter()
            .map(|r| serde_json::to_string(r).unwrap() + "\n")
            .collect::<String>(),
    )
    .map_err(|e| e.to_string())?;
    let l = crate::ledger::Ledger::load(&ledger)?;
    let f = crate::spawn::spawn_precheck(
        "dsp-aaaaaaaa",
        "dispatch_id: dsp-aaaaaaaa\n执行 good-brief.md",
        &l,
    );
    rep.case("spawn precheck open gated dispatch", true, f.is_empty(), f);
    let f = crate::spawn::spawn_precheck("dsp-bbbbbbbb", "dispatch_id: dsp-bbbbbbbb\nreuse", &l);
    rep.case(
        "spawn precheck closed dispatch reused",
        false,
        f.is_empty(),
        f,
    );
    let spawns = vec![
        json!({"session": "s1", "seq": 1, "at": "t", "tool": "subagent.spawn", "dispatch_id": "dsp-aaaaaaaa", "brief": "good-brief.md"}),
        json!({"session": "s1", "seq": 2, "at": "t", "tool": "subagent.spawn", "dispatch_id": null, "brief": null}),
    ];
    std::fs::write(
        dir.join("spawn-export.json"),
        json!({"window": "demo", "spawns": spawns}).to_string(),
    )
    .map_err(|e| e.to_string())?;
    let r = crate::spawn::spawn_audit(&spawns, &l, false);
    rep.case(
        "spawn audit with one bare spawn",
        false,
        r.fails.is_empty(),
        r.fails,
    );

    let (code, _) = {
        let (c, v) = crate::hook::evaluate(
            r#"{"tool_name":"subagent.spawn","tool_input":{"prompt":"bare spawn without id"}}"#,
            &ledger,
            dir,
            cfg,
        );
        (c, v)
    };
    rep.case("hook blocks bare spawn", false, code == 0, vec![]);
    let (code, _) = crate::hook::evaluate(
        r#"{"tool_name":"subagent.spawn","tool_input":{"prompt":"dsp-aaaaaaaa\n执行 good-brief.md"}}"#,
        &ledger,
        dir,
        cfg,
    );
    rep.case("hook allows gated spawn", true, code == 0, vec![]);

    let r = crate::acceptance::acceptance(GOOD_ACCEPTANCE);
    rep.case(
        "acceptance well-formed report",
        true,
        r.ok(),
        r.failures.iter().map(|(i, m)| format!("{i} {m}")).collect(),
    );
    let r = crate::acceptance::acceptance(BAD_ACCEPTANCE);
    rep.case(
        "acceptance completion claim without evidence",
        false,
        r.ok(),
        r.failures.iter().map(|(i, m)| format!("{i} {m}")).collect(),
    );

    let c = crate::closure::closure_check("- [x] 甲\n- [ ] 乙（判时:10:00）\n", (11, 0));
    rep.case(
        "closure ledger overdue item",
        false,
        c.exit_code() == 0,
        c.overdue_items.clone(),
    );
    let c = crate::closure::closure_check("- [x] 甲\n- [x] 乙\n", (11, 0));
    rep.case(
        "closure ledger all closed",
        true,
        c.exit_code() == 0,
        vec![],
    );

    let live = dir.join("fresh-output.log");
    std::fs::write(&live, "progress").map_err(|e| e.to_string())?;
    let f = crate::liveness::liveness_paths(std::slice::from_ref(&live), 120.0, None);
    rep.case("liveness fresh output", true, f.is_empty(), f);
    let f = crate::liveness::liveness_paths(&[PathBuf::from("~/never-written.log")], 120.0, None);
    rep.case("liveness missing output", false, f.is_empty(), f);

    let now = crate::timeutil::parse_minute("2026-12-23 10:30:00").unwrap();
    let (code, w) = crate::watch::check(&ledger, now, 10.0, None)?;
    rep.case(
        "watch silent open dispatch (30 min)",
        false,
        code == 0,
        vec![w["silent"].to_string()],
    );
    let now = crate::timeutil::parse_minute("2026-12-23 10:05:00").unwrap();
    let (code, _) = crate::watch::check(&ledger, now, 10.0, None)?;
    rep.case("watch fresh open dispatch (5 min)", true, code == 0, vec![]);

    let export = json!({"window": "demo", "dispatches": [
        {"session": "s1", "seq": 5, "tool": "subagent.spawn", "brief": "a-brief.md"},
        {"session": "s1", "seq": 9, "tool": "subagent.send", "brief": null}],
        "preflights": [{"session": "s1", "seq": 4, "brief": "a-brief.md"}]});
    std::fs::write(dir.join("compliance-export.json"), export.to_string())
        .map_err(|e| e.to_string())?;
    let c = crate::compliance::compliance(&export)?;
    rep.case(
        "compliance audit export parsed",
        true,
        c["groups"]["ALL|all"]["n"] == 2,
        vec![],
    );

    let drift_path = dir.join("drift.jsonl");
    let _ = std::fs::remove_file(&drift_path);
    let mut d = crate::drift::DriftRegister::load(&drift_path)?;
    rep.case(
        "drift fix not registered",
        false,
        d.check_fix("end-a", "rule-x").0,
        vec![],
    );
    d.add("rule-x", "end-a", "end-b", "demo")?;
    rep.case(
        "drift fix registered",
        true,
        d.check_fix("end-a", "rule-x").0,
        vec![],
    );

    let ok = rep.all_as_expected();
    let out = json!({"demo": "dispatch-guard", "version": crate::version(), "dir": shown_dir,
        "cases": rep.cases, "total": rep.cases.len(),
        "as_expected": rep.cases.iter().filter(|c| c["as_expected"] == true).count(), "ok": ok,
        "note": "All fixtures are synthetic and generated locally; no network, no secrets."});
    std::fs::write(
        dir.join("demo-report.json"),
        serde_json::to_string_pretty(&out).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    Ok((ok, out))
}
