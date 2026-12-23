//! Mechanical task-book content gate (port of brief_content_gate.py).

use crate::text::{clen, section};
use regex::Regex;
use std::sync::OnceLock;

macro_rules! rx {
    ($name:ident, $pat:expr) => {
        fn $name() -> &'static Regex {
            static C: OnceLock<Regex> = OnceLock::new();
            C.get_or_init(|| Regex::new($pat).unwrap())
        }
    };
}

rx!(
    re_object,
    r"(?:~|/)[\w./-]+|\w+\.(?:py|md|json|txt|html|sh|ya?ml|toml|jsonl)|「[^」]{2,}」|《[^》]{2,}》|`[^`]{2,}`|\d{1,3}(?:\.\d{1,3}){3}|端口\s*\d+|https?://|[A-Za-z][\w-]{2,}|\d+\s*(?:B|KB|MB|条|个|项|%)"
);
rx!(
    re_verifiable,
    r"通过|齐全|落盘|回报|输出|验证|自检|实测|存在|一致|exit|OK|FAIL|字节|条数|清单|对账|截图|日志|红例|被抓|报警|零错误|全绿"
);
rx!(re_measure, r"\d|exit|OK|FAIL|通过|零|全|每|≥|≤|%");
rx!(
    re_vague,
    r"尽量|适当|酌情|优化一下|做好|完善好|处理好|搞定|弄好|提升一下|改进一下"
);
rx!(
    re_path,
    r#"(?:~|<HOME>|/home/[^/\s]+|/Users/[^/\s]+|/root|/workspace|/tmp)/?[^\s，。；、）)】」\"']+|桌面[\\ ]?[\w.-]*-stage\.md"#
);
rx!(re_nofile, r"无文件产出|无落盘产出|纯回报|只回报");
rx!(
    re_pit,
    r"(?:必错项排查|必错排查|已知坑|踩坑|必错)[：:]*\s*([^\n]*)"
);

/// Semantic aspects that cannot be checked mechanically; always reported, never judged.
pub const UNCHECKABLE: [&str; 4] = [
    "目标是否真对题（语义）",
    "结束判据是否充分（语义）",
    "已知坑是否与本任务相关（语义）",
    "证据路径能否真证明完成（语义）",
];

/// Returns findings; empty means the mechanical content checks pass.
pub fn brief_content(text: &str) -> Vec<String> {
    let text = crate::text::normalize(text);
    let mut missing = Vec::new();
    let goal = section(&text, "目标").unwrap_or_default();
    let end = section(&text, "结束").unwrap_or_default();
    let out = section(&text, "产出").unwrap_or_default();
    let report = section(&text, "汇报纪律").unwrap_or_default();
    if !goal.is_empty() && !end.is_empty() {
        let ge = format!("{goal}{end}");
        if !re_object().is_match(&ge) {
            missing.push(
                "内容门:目标+结束无具体对象标记（路径/文件名/引号名/IP/端口），不可验收".into(),
            );
        }
        if !re_verifiable().is_match(&end) {
            missing.push("内容门:结束无可核查判据（通过/落盘/实测/exit/对账等），不可验收".into());
        }
        let mut vague: Vec<String> = re_vague()
            .find_iter(&ge)
            .map(|m| m.as_str().to_string())
            .collect();
        vague.sort();
        vague.dedup();
        if !vague.is_empty() && !re_measure().is_match(&end) {
            missing.push(format!(
                "内容门:目标/结束含无度量模糊词（{}）且结束无数字/阈值判据对冲",
                vague.join("/")
            ));
        }
    }
    let zone = [out.as_str(), end.as_str(), report.as_str()].join("\n");
    if !re_path().is_match(&zone) && !re_nofile().is_match(&zone) {
        missing.push("内容门:产出/结束/汇报无证据路径（~/或<HOME>/落点），裸文件名不算证据落点；无文件产出须明写".into());
    }
    let plan = section(&text, "推演单").unwrap_or_default();
    match re_pit().captures(&plan) {
        None => missing.push("内容门:推演单无必错/已知坑条目（已知坑引用缺失），禁止派工".into()),
        Some(c) => {
            let body = c[1].trim_matches(|ch| " 。；;、，,".contains(ch));
            if clen(body) < 12 {
                missing.push(format!(
                    "内容门:已知坑条目过短（{}字:「{body}」），无具体坑/无坑理由，疑为空壳",
                    clen(body)
                ));
            }
        }
    }
    missing
}

pub const GOOD_SAMPLE: &str = "# 任务书：示例\n## 目标\n修 ~/work/x.py 的解析 bug，报告落 metrics/r.md\n## 结束\n自测通过、红例被抓、exit 0，报告落盘回报\n## 产出\n脚本 ~/work/x.py + 报告 ~/work/r.md\n## 边界\n只改 x.py\n## 汇报纪律\n阶段文件 ~/work/stage.md 每10分钟写入，只交终局，大输出落文件留指针\n## 推演单\n- 必错排查：假门标注、误报、未备份改生产，逐项红例验证\n";

/// Built-in self-test: green sample passes, three red samples are caught.
pub fn self_test() -> (bool, Vec<String>) {
    let mut log = Vec::new();
    let mut ok = brief_content(GOOD_SAMPLE).is_empty();
    log.push(format!("green: {}", if ok { "PASS" } else { "FAIL" }));
    let vague = GOOD_SAMPLE
        .replace(
            "修 ~/work/x.py 的解析 bug，报告落 metrics/r.md",
            "尽量优化一下相关功能",
        )
        .replace("自测通过、红例被抓、exit 0，报告落盘回报", "做好就行");
    let nopath = GOOD_SAMPLE.replace("~/work/", "");
    let nopit = GOOD_SAMPLE.replace(
        "- 必错排查：假门标注、误报、未备份改生产，逐项红例验证",
        "- 必错排查：无",
    );
    for (name, bad) in [("vague", vague), ("nopath", nopath), ("nopit", nopit)] {
        let caught = !brief_content(&bad).is_empty();
        ok &= caught;
        log.push(format!(
            "red {name}: {}",
            if caught { "caught" } else { "MISSED" }
        ));
    }
    (ok, log)
}
