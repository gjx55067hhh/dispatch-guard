mod common;
use common::*;
use dispatch_guard::brief::brief_content;
use dispatch_guard::config::Config;
use dispatch_guard::gate::{dispatch_gate, GateOptions};
use dispatch_guard::pack::{pack_check, render_pack};
use std::fs;

fn has(v: &[String], needle: &str) -> bool {
    v.iter().any(|f| f.contains(needle))
}

static HOME_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Materialize a task book into a temp HOME (paths in books are `~/...`), with
/// its referenced attachment present. HOME is process-global, so gate tests
/// hold HOME_LOCK while HOME points at the temp dir.
fn materialize(
    text: &str,
) -> (
    tempfile::TempDir,
    std::path::PathBuf,
    std::sync::MutexGuard<'static, ()>,
) {
    let guard = HOME_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let td = tempfile::tempdir().unwrap();
    let home = td.path().to_path_buf();
    std::env::set_var("HOME", &home);
    fs::create_dir_all(home.join("work/parser")).unwrap();
    fs::write(home.join("work/parser/input.csv"), "a,b\n1,2\n").unwrap();
    let book = home.join("parser-brief.md");
    fs::write(&book, text).unwrap();
    (td, book, guard)
}

fn gate(text: &str) -> dispatch_guard::Verdict {
    let (_td, book, _g) = materialize(text);
    dispatch_gate(&book, &GateOptions::default(), &Config::default())
}

#[test]
fn good_book_passes_full_gate() {
    let v = gate(GOOD);
    assert!(v.ok, "{:?}", v.findings);
}

#[test]
fn missing_file_fails() {
    let v = dispatch_gate(
        std::path::Path::new("/nonexistent/x-brief.md"),
        &GateOptions::default(),
        &Config::default(),
    );
    assert!(!v.ok);
    assert!(has(&v.findings, "不存在"));
}

#[test]
fn short_book_and_placeholders_fail() {
    let v = gate("# 任务书\n## 目标\n短");
    assert!(has(&v.findings, "过短"));
    let v = gate(&format!("{GOOD}\n备注：（填写）\n"));
    assert!(has(&v.findings, "（填写）"));
}

#[test]
fn missing_attachment_path_fails() {
    let (_td, book, _g) = materialize(GOOD);
    let t = fs::read_to_string(&book)
        .unwrap()
        .replace("input.csv", "missing.csv");
    fs::write(&book, t).unwrap();
    let v = dispatch_gate(&book, &GateOptions::default(), &Config::default());
    assert!(has(&v.findings, "附件路径不存在"), "{:?}", v.findings);
}

#[test]
fn shell_goal_and_unverifiable_end_fail() {
    let v = gate(&GOOD.replace(
        "修复 ~/work/parser/parse.py 的「空行解析」bug，并补回归测试",
        "处理一下",
    ));
    assert!(has(&v.findings, "目标过短"), "{:?}", v.findings);
    let v = gate(&GOOD.replace(
        "回归测试通过、红例被抓，报告落盘 ~/work/parser/report.md 并回报",
        "把事情做完为止即可结束",
    ));
    assert!(has(&v.findings, "无可核查"), "{:?}", v.findings);
}

#[test]
fn self_declared_unready_fails_but_meta_mention_does_not() {
    let v = gate(&GOOD.replace("并补回归测试", "并补回归测试，细节待补"));
    assert!(has(&v.findings, "自述未就绪"), "{:?}", v.findings);
    let v = gate(&format!(
        "{GOOD}\n## 备注\n历史上曾出现对象缺失的漏洞，本单已规避。\n"
    ));
    assert!(!has(&v.findings, "自述未就绪"), "{:?}", v.findings);
}

#[test]
fn handoff_stage_file_and_interval_clauses_required() {
    let v = gate(&GOOD.replace("交接只交终局：结论/证据指针/缺口；", ""));
    assert!(has(&v.findings, "交接契约"), "{:?}", v.findings);
    let v = gate(&GOOD.replace("工具大输出落文件留指针，回报只留摘要行", ""));
    assert!(has(&v.findings, "大输出"), "{:?}", v.findings);
    let v = gate(&GOOD.replace("阶段文件 ~/work/parser/stage.md，", ""));
    assert!(has(&v.findings, "阶段文件"), "{:?}", v.findings);
    let v = gate(&GOOD.replace("每10分钟写入水位", "写入水位"));
    assert!(has(&v.findings, "10分钟"), "{:?}", v.findings);
}

#[test]
fn deploy_action_requires_authorization_quote_with_time() {
    let v = gate(&format!("{GOOD}\n完成后部署到生产环境。\n"));
    assert!(has(&v.findings, "发号原话"), "{:?}", v.findings);
    let v = gate(&format!(
        "{GOOD}\n完成后部署到生产环境。\n\n## 发号原话\n「可以部署到生产」 2026-12-20 10:00\n"
    ));
    assert!(!has(&v.findings, "发号原话"), "{:?}", v.findings);
}

#[test]
fn gate_includes_preflight_findings() {
    let v = gate(&GOOD.replace("## 边界", "## 范围"));
    assert!(
        v.findings
            .iter()
            .any(|f| f.starts_with("preflight: ") && f.contains("边界")),
        "{:?}",
        v.findings
    );
}

#[test]
fn gate_record_without_summary_fails_gate() {
    let v = gate(&GOOD.replace(
        "OK: 任务书过门记录/四要素/汇报纪律（含水位）/附件/通道纪律齐全",
        "（略）",
    ));
    assert!(has(&v.findings, "摘要"), "{:?}", v.findings);
}

// ---- brief content gate ----

#[test]
fn brief_content_good_passes_and_reds_caught() {
    assert_eq!(brief_content(GOOD), Vec::<String>::new());
    let vague = GOOD
        .replace(
            "修复 ~/work/parser/parse.py 的「空行解析」bug，并补回归测试",
            "尽量优化一下相关功能模块的表现",
        )
        .replace(
            "回归测试通过、红例被抓，报告落盘 ~/work/parser/report.md 并回报",
            "做好就行，差不多就可以",
        );
    assert!(has(&brief_content(&vague), "模糊词"));
    let nopath = GOOD.replace("~/", "");
    assert!(has(&brief_content(&nopath), "证据路径"));
    let nopit = GOOD.replace(
        "- 必错排查：空行与注释行混淆、编码异常、未备份直接改文件，逐项红例验证",
        "- 必错排查：无",
    );
    assert!(has(&brief_content(&nopit), "已知坑"));
    let noplan = GOOD.replace("必错排查", "步骤");
    assert!(has(&brief_content(&noplan), "已知坑"));
}

#[test]
fn brief_content_no_file_output_declared_is_ok() {
    let t = GOOD
        .replace(
            "脚本 ~/work/parser/parse.py 与报告 ~/work/parser/report.md",
            "无文件产出，纯回报结论",
        )
        .replace(
            "回归测试通过、红例被抓，报告落盘 ~/work/parser/report.md 并回报",
            "回归测试通过、红例被抓并回报结论",
        )
        .replace("阶段文件 ~/work/parser/stage.md", "阶段文件 stage");
    let f = brief_content(&t);
    assert!(!has(&f, "证据路径"), "{f:?}");
}

#[test]
fn brief_content_explicit_no_pitfall_with_reason_passes() {
    let t = GOOD.replace(
        "- 必错排查：空行与注释行混淆、编码异常、未备份直接改文件，逐项红例验证",
        "- 已知坑：无已知坑，因为本单只读核对台账行数，不做任何修改",
    );
    assert!(!has(&brief_content(&t), "已知坑"));
}

// ---- pack gate ----

#[test]
fn pack_gate_full_pack_passes_and_bare_fails() {
    let cfg = Config::default();
    let book = format!(
        "# 任务书：小站前端页面\n## 目标\n做前端页面\n{}",
        render_pack("frontend", &["image-gen".into()], "", &cfg)
    );
    assert_eq!(pack_check(&book, &cfg), Vec::<String>::new());
    let bare = format!(
        "# 任务书：小站前端页面\n## 目标\n做前端页面\n{}",
        "x".repeat(300)
    );
    assert!(has(&pack_check(&bare, &cfg), "缺自动装包段"));
}

#[test]
fn pack_gate_plain_book_not_blocked_and_meta_kind_exempt() {
    let cfg = Config::default();
    let plain = "# 任务书：核对台账\n## 目标\n核 dispatch-ledger.jsonl 行数回报\n";
    assert_eq!(pack_check(plain, &cfg), Vec::<String>::new());
    let meta = format!(
        "# 任务书：各域存量审计\n## 目标\n前端与数据获取域对账，抓取配方核查\n{}",
        render_pack("research", &["audit".into()], "", &cfg)
    );
    assert_eq!(pack_check(&meta, &cfg), Vec::<String>::new());
}

#[test]
fn pack_gate_code_kind_cannot_evade_frontend_pack() {
    let cfg = Config::default();
    let evade = format!(
        "# 任务书：做前端页面\n## 目标\n写网页界面\n{}",
        render_pack("code", &[], "", &cfg)
    );
    assert!(has(&pack_check(&evade, &cfg), "frontend"));
}

#[test]
fn pack_gate_pack_section_does_not_self_trigger() {
    let cfg = Config::default();
    let dash = format!(
        "# 任务书：在制量\n## 目标\ndashboard 在飞单清单\n{}",
        render_pack("code", &[], "", &cfg)
    );
    assert_eq!(pack_check(&dash, &cfg), Vec::<String>::new());
}

#[test]
fn pack_gate_missing_skill_named() {
    let cfg = Config::default();
    let book = format!(
        "# 任务书：前端\n## 目标\n做前端页面\n{}",
        render_pack("frontend", &[], "", &cfg).replace("hallmark", "other")
    );
    assert!(has(&pack_check(&book, &cfg), "hallmark"));
}

#[test]
fn cli_gate_and_pack_exit_codes() {
    let (_td, book, _g) = materialize(GOOD);
    let o = run(&["gate", book.to_str().unwrap()]);
    assert_eq!(code(&o), 0, "{}", all(&o));
    let o = run(&["brief-content", book.to_str().unwrap(), "--json"]);
    assert_eq!(code(&o), 0, "{}", all(&o));
    let j: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert!(j["uncheckable"].as_array().unwrap().len() >= 4);
    let o = run(&["pack", "self-test"]);
    assert_eq!(code(&o), 0, "{}", all(&o));
    let o = run(&["brief-content", "self-test"]);
    assert_eq!(code(&o), 0, "{}", all(&o));
}
