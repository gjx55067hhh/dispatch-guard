mod common;
use common::*;
use dispatch_guard::config::Config;
use dispatch_guard::preflight::{preflight, preflight_only};

fn fails(text: &str) -> Vec<String> {
    preflight(text, None, &Config::default()).findings
}
fn has(v: &[String], needle: &str) -> bool {
    v.iter().any(|f| f.contains(needle))
}

#[test]
fn good_book_passes_preflight() {
    let v = preflight(GOOD, None, &Config::default());
    assert!(v.ok, "{:?}", v.findings);
}

#[test]
fn missing_gate_record_fails() {
    let t = GOOD.replace("## 过门记录", "## 记录");
    assert!(has(&fails(&t), "过门记录"));
}

#[test]
fn gate_record_after_2000_chars_fails() {
    let t = format!("{}\n{}", "填充".repeat(1100), GOOD);
    assert!(has(&fails(&t), "过门记录"));
}

#[test]
fn v2_gate_record_without_summary_fails() {
    let t = GOOD.replace(
        "已运行 preflight，输出摘要：\nOK: 任务书过门记录/四要素/汇报纪律（含水位）/附件/通道纪律齐全",
        "preflight已运行",
    );
    assert!(has(&fails(&t), "摘要"));
}

#[test]
fn gate_record_without_skill_section_core_fails() {
    let t = GOOD.replace("已读 worker-dispatch §三 CORE 全文", "已读相关技能");
    assert!(has(&fails(&t), "技能名"));
}

#[test]
fn future_tense_gate_record_fails() {
    let t = GOOD.replace("已运行 preflight", "会运行 preflight");
    assert!(has(&fails(&t), "过去时"));
}

#[test]
fn four_elements_bold_form_accepted_and_missing_named() {
    let t = GOOD.replace("## 边界\n", "**【边界】**\n");
    assert!(preflight(&t, None, &Config::default()).ok);
    let t = GOOD.replace("## 产出", "## 交付物");
    assert!(has(&fails(&t), "产出"));
}

#[test]
fn report_discipline_without_water_level_fails() {
    // Source quirk: the fallback ("回报" >= 2 and 节点/阶段) is satisfied by the words
    // "阶段文件"/"节点" themselves, so a real no-water-level book avoids them too.
    let t = GOOD
        .replace("每10分钟写入水位", "做完回报我")
        .replace("阶段文件", "进度档案")
        .replace("每阶段", "每次");
    let f = fails(&t);
    assert!(has(&f, "水位"), "{f:?}");
}

#[test]
fn report_discipline_two_reports_with_stage_counts_as_water_level() {
    let t = GOOD.replace(
        "阶段文件 ~/work/parser/stage.md，每10分钟写入水位；",
        "阶段文件 ~/work/parser/stage.md，每阶段回报一次，节点完成即回报；",
    );
    assert!(!has(&fails(&t), "水位"));
}

#[test]
fn missing_attachment_word_fails() {
    let t = GOOD.replace("附件", "材料");
    assert!(has(&fails(&t), "附件"));
}

const CHANNEL_EXTRA: &str = "\n## 通道纪律\n只用指定浏览器操作；登录态保护：不破坏登录会话与 cookie；遇验证码试一次即停回报；找不到目标先核查再下结论。\n不许退出登录、不许清除 cookie、不许切换账号。\nComputer Use 要点已附。\n\n## 站点配方\n无在册站点配方。停表分类：可关弹窗先按配方处置，关不掉才按登录墙停手回报。\n";

#[test]
fn channel_book_requires_channel_sections() {
    let t = format!("{GOOD}\n需要浏览器操作。\n");
    let f = fails(&t);
    assert!(has(&f, "通道纪律"), "{f:?}");
    assert!(has(&f, "Computer Use"), "{f:?}");
    assert!(has(&f, "站点配方"), "{f:?}");
}

#[test]
fn channel_book_complete_passes() {
    let t = format!("{GOOD}\n需要浏览器操作。\n{CHANNEL_EXTRA}");
    let v = preflight(&t, None, &Config::default());
    assert!(v.ok, "{:?}", v.findings);
}

#[test]
fn channel_flag_triggers_channel_layer_even_without_keywords() {
    let v = preflight(GOOD, Some("browser"), &Config::default());
    assert!(!v.ok);
    assert!(has(&v.findings, "通道纪律"));
    let v = preflight(GOOD, Some("none"), &Config::default());
    assert!(v.ok, "{:?}", v.findings);
}

#[test]
fn channel_items_named_individually() {
    let t = format!(
        "{GOOD}\n浏览器\n{}",
        CHANNEL_EXTRA.replace("找不到目标先核查再下结论", "找不到就报告")
    );
    assert!(has(&fails(&t), "找不到先核查"));
    let t = format!(
        "{GOOD}\n浏览器\n{}",
        CHANNEL_EXTRA.replace("只用指定浏览器操作", "在指定页面操作")
    );
    assert!(has(&fails(&t), "指定浏览器"));
}

#[test]
fn login_protection_needs_two_objects_and_three_actions() {
    let t = format!(
        "{GOOD}\n浏览器\n{}",
        &CHANNEL_EXTRA
            .replace("与 cookie", "与状态")
            .replace("不许清除 cookie", "不许清除记录")
            .replace("不破坏登录会话与", "不破坏状态与")
    );
    assert!(has(&fails(&t), "保护对象"));
    let t = format!(
        "{GOOD}\n浏览器\n{}",
        CHANNEL_EXTRA.replace("、不许切换账号", "")
    );
    assert!(has(&fails(&t), "禁止动作"));
}

#[test]
fn site_recipe_without_popup_classification_fails() {
    let t = format!(
        "{GOOD}\n浏览器\n{}",
        CHANNEL_EXTRA.replace(
            "停表分类：可关弹窗先按配方处置，关不掉才按登录墙停手回报。",
            "登录墙试一次即停。"
        )
    );
    assert!(has(&fails(&t), "停表规则未分类"));
}

#[test]
fn chunk_generation_requires_three_return_rules() {
    let t = format!("{GOOD}\n逐块生成视频片段。\n");
    let f = fails(&t);
    assert!(has(&f, "每块产物回传方式"));
    assert!(has(&f, "指挥确认才续"));
    assert!(has(&f, "失败即停"));
    let ok = format!("{t}每块产物回传接触表＋文件字节；指挥确认才续下一块；失败即停。\n");
    assert!(!has(&fails(&ok), "逐块回传"));
}

#[test]
fn chunk_meta_mention_and_code_do_not_trigger() {
    let t = format!("{GOOD}\n回放 check 9：逐块生成是否触发。\n");
    assert!(!has(&fails(&t), "逐块回传"));
    let t = format!("{GOOD}\n执行 \u{60}chunk 生成\u{60} 命令。\n");
    assert!(!has(&fails(&t), "逐块回传"));
    let t = format!("{GOOD}\nmemory 续记 chunk06 片段。\n");
    assert!(!has(&fails(&t), "逐块回传"));
}

#[test]
fn fetch_requires_pinned_account_and_channel() {
    let t = format!("{GOOD}\n去拿骨骼图，取图即可。\n");
    assert!(has(&fails(&t), "账号/通道未钉死"));
}

#[test]
fn stop_or_replace_requires_in_instance_process_check() {
    let t = format!("{GOOD}\n若超限停生成并换工人。\n");
    assert!(has(&fails(&t), "实例内进程核查"));
    let t = format!("{t}附实例内进程核查：PID 与日志尾行。\n");
    assert!(!has(&fails(&t), "实例内进程核查"));
}

#[test]
fn absolute_promise_vetoed_but_quoted_mention_allowed() {
    let t = format!("{GOOD}\n本单誓死完成。\n");
    assert!(has(&fails(&t), "绝对承诺"));
    let t = format!("{GOOD}\n结果百分百成功。\n");
    assert!(has(&fails(&t), "绝对承诺"));
    let t = format!("{GOOD}\n规则讨论「誓死完成」一词是否属于绝对承诺。\n");
    assert!(!has(&fails(&t), "绝对承诺"));
}

#[test]
fn only_check_replay_runs_single_check() {
    let t = format!("{GOOD}\n本单誓死完成。\n").replace("## 附件", "## 材料");
    let v = preflight_only(&t, 11, &Config::default()).unwrap();
    assert!(!v.ok);
    assert!(v.findings.iter().all(|f| f.contains("绝对承诺")));
    let v = preflight_only(GOOD, 1, &Config::default()).unwrap();
    assert!(v.ok);
    assert!(preflight_only(GOOD, 3, &Config::default()).is_err());
}

#[test]
fn cli_preflight_exit_codes_and_json() {
    let o = run(&["preflight", fixture("good-brief.md").to_str().unwrap()]);
    assert_eq!(code(&o), 0, "{}", all(&o));
    let o = run(&[
        "preflight",
        fixture("bad-brief.md").to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(code(&o), 2, "{}", all(&o));
    let j: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(j["ok"], false);
    assert!(j["findings"].as_array().unwrap().len() >= 2);
    let o = run(&["preflight", "/nonexistent/brief.md"]);
    assert_eq!(code(&o), 1);
    let o = run(&[
        "preflight",
        fixture("good-brief.md").to_str().unwrap(),
        "--only-check",
        "7",
    ]);
    assert_eq!(code(&o), 1);
}
