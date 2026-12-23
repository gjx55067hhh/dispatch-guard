//! Dispatch hard gate (port of dispatch_gate.py): dispatch-action preconditions
//! on top of preflight, the content checks, the content gate and the pack gate.

use crate::config::Config;
use crate::text::{clen, expand_home, section};
use crate::Verdict;
use regex::Regex;
use std::path::Path;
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
    re_path,
    r#"(?:~|<HOME>|/home/[^/\s]+|/Users/[^/\s]+|/root|/workspace|/tmp)/?[^\s，。；、）)】」\\"']+"#
);
rx!(
    re_object,
    r"(?:~|/)[\w./-]+|\w+\.(?:py|md|json|txt|html|sh|ya?ml|toml)|「[^」]{2,}」|《[^》]{2,}》|`[^`]{2,}`|\d{1,3}(?:\.\d{1,3}){3}|端口\s*\d+|https?://"
);
rx!(
    re_verifiable,
    r"通过|齐全|落盘|回报|输出|验证|自检|实测|存在|一致|exit|OK|FAIL|字节|条数|清单|对账|截图|日志"
);
rx!(
    re_unready,
    r"对象缺失|细节待补|待补齐|未填|机械过门≠可派|结构OK不等于可派|待确认后|对象未定|目标未定|判据待|附件待补"
);
rx!(re_noattach, r"无附件|无须附件|不需要附件");
rx!(re_summary, r"(OK|FAIL)[：:]");
rx!(re_final_only, r"只交终局|终局只回|只回终局");
rx!(
    re_big_output,
    r"大输出[^\n]{0,30}(?:落文件|留指针)|落文件[^\n]{0,20}指针"
);
rx!(
    re_stage_file,
    r"阶段文件[^\n]{0,40}(?:(?:~|/)[\w./-]+|桌面[\\ ]?[\w.-]*-stage\.md)"
);
rx!(
    re_ten_min,
    r"(?:每|≤|<=|不超过|至多)\s*10\s*分钟[^\n]{0,30}(?:回报|写入|续报|刷新)|10\s*分钟内[^\n]{0,20}(?:回报|写入|续报)"
);
rx!(
    re_deploy,
    r"Flow\s*部署|部署到|部署至|执行部署|触发部署|合\s*main|合并[^\n]{0,10}main|部署生产|上生产|发布到生产|生产部署"
);
rx!(re_quote, r#"[「"“][^」"”]{2,}[」"”]"#);
rx!(re_date, r"\d{4}-\d{2}-\d{2}|\d{1,2}:\d{2}");

/// Self-declared unreadiness, with the reference look-around exclusions:
/// `对象缺失` is ignored when directly preceded by 但/（ or followed by ）判 / )判.
fn unready_hits(body: &str) -> Vec<String> {
    let chars: Vec<char> = body.chars().collect();
    let mut hits = Vec::new();
    for m in re_unready().find_iter(body) {
        if m.as_str() == "对象缺失" {
            let s = clen(&body[..m.start()]);
            let e = clen(&body[..m.end()]);
            if s > 0 && (chars[s - 1] == '但' || chars[s - 1] == '（') {
                continue;
            }
            if e + 1 < chars.len() && (chars[e] == '）' || chars[e] == ')') && chars[e + 1] == '判'
            {
                continue;
            }
        }
        hits.push(m.as_str().to_string());
    }
    hits.sort();
    hits.dedup();
    hits
}

/// Content checks: shell detection for goal/end/output/boundary/attachments,
/// self-declared unreadiness, plan section, handoff/stage/interval clauses,
/// deploy authorization.
pub fn content_checks(text: &str) -> Vec<String> {
    let mut missing = Vec::new();
    let goal = section(text, "目标");
    if let Some(g) = &goal {
        let n = clen(g);
        if n < 15 {
            missing.push(format!("目标过短（{n} 字），无具体对象，疑为空壳"));
        } else if !re_object().is_match(g) && n < 40 {
            missing
                .push("目标无具体对象标记（路径/文件名/引号名/IP/端口等）且过短，疑为空壳".into());
        }
    }
    let end = section(text, "结束");
    if let Some(e) = &end {
        let n = clen(e);
        if n < 10 {
            missing.push(format!("结束判据过短（{n} 字），不可核查"));
        } else if !re_verifiable().is_match(e) {
            missing.push("结束判据无可核查标记（通过/齐全/落盘/回报/实测等），不可验收".into());
        }
    }
    let out = section(text, "产出");
    let body = [goal.as_deref(), end.as_deref(), out.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n");
    let hits = unready_hits(&body);
    if !hits.is_empty() {
        missing.push(format!(
            "任务书自述未就绪（{}），补齐对象/细节后重跑再派",
            hits.join("/")
        ));
    }
    if let Some(o) = &out {
        if clen(o) < 5 {
            missing.push(format!("产出过短（{} 字），未写明交付物", clen(o)));
        }
    }
    if let Some(b) = section(text, "边界").as_deref() {
        if clen(b) < 8 {
            missing.push(format!("边界过短（{} 字），未写明禁区", clen(b)));
        }
    }
    if let Some(a) = section(text, "附件") {
        if !re_path().is_match(&a) && !re_noattach().is_match(&a) {
            missing.push("附件节无真实路径且未声明无附件，工人无料上工".into());
        }
    }
    if !text.contains("推演单") {
        missing.push("缺推演单（前沿配方来源/每步确定输出/必错项排查），禁止派工".into());
    }
    if !re_final_only().is_match(text) {
        missing.push("缺交接契约（只交终局：结论/证据指针/缺口，过程落文件），禁止派工".into());
    }
    if !re_big_output().is_match(text) {
        missing.push("缺工具大输出规范（大输出落文件留指针、回报只留摘要行），禁止派工".into());
    }
    if !re_stage_file().is_match(text) {
        missing.push("缺阶段文件路径（汇报纪律须写明阶段文件落点路径），禁止派工".into());
    }
    if !re_ten_min().is_match(text) {
        missing.push("缺10分钟回报硬条款（每10分钟写入阶段文件/回报水位），禁止派工".into());
    }
    if re_deploy().is_match(text) {
        let auth = section(text, "发号原话").unwrap_or_default();
        if !(re_quote().is_match(&auth) && re_date().is_match(&auth)) {
            missing.push(
                "含部署/合并/生产动作但缺「发号原话」节（用户原话引文+时间），禁止派工".into(),
            );
        }
    }
    missing
}

#[derive(Debug, Clone, Default)]
pub struct GateOptions {
    pub channel: Option<String>,
}

/// Outcome that distinguishes IO errors (exit 1) from gate failures (exit 2).
#[derive(Debug)]
pub enum GateOutcome {
    Verdict(Verdict),
    IoError(String),
}

pub fn dispatch_gate_outcome(path: &Path, opts: &GateOptions, cfg: &Config) -> GateOutcome {
    if path.exists() && !path.is_file() {
        return GateOutcome::IoError(format!("任务书路径不是文件: {}", path.display()));
    }
    if !path.is_file() {
        return GateOutcome::Verdict(Verdict::fail(format!(
            "任务书文件不存在: {}，禁止派工",
            path.display()
        )));
    }
    let text = match crate::text::read_text(path) {
        Ok(t) => t,
        Err(e) => return GateOutcome::IoError(e),
    };
    GateOutcome::Verdict(gate_text(&text, path, opts, cfg))
}

/// Convenience wrapper: IO errors become findings.
pub fn dispatch_gate(path: &Path, opts: &GateOptions, cfg: &Config) -> Verdict {
    match dispatch_gate_outcome(path, opts, cfg) {
        GateOutcome::Verdict(v) => v,
        GateOutcome::IoError(e) => Verdict::fail(e),
    }
}

/// Gate evaluation on already-read text; `path` is used for messages only.
pub fn gate_text(text: &str, path: &Path, opts: &GateOptions, cfg: &Config) -> Verdict {
    let text = crate::text::normalize(text);
    let text = text.as_str();
    let mut missing = Vec::new();
    let stripped = text.trim();
    if clen(stripped) < 200 {
        missing.push(format!("任务书过短（{} 字），疑为空骨架", clen(stripped)));
    }
    if text.contains("（填写）") {
        missing.push(format!(
            "正文含 {} 处未填占位「（填写）」，补齐后再派",
            text.matches("（填写）").count()
        ));
    }
    let head = crate::text::cslice(text, 2000);
    if let Some(i) = head.find("过门记录") {
        let sec = &text[i..];
        let skip = sec.chars().next().map(|c| c.len_utf8()).unwrap_or(0);
        let end = sec[skip..]
            .find("\n## ")
            .map(|k| k + skip)
            .unwrap_or(sec.len());
        if !re_summary().is_match(&sec[..end]) {
            missing.push("过门记录无 preflight 实际输出摘要（OK:/FAIL: 行）".into());
        }
    }
    // Use the "## 附件" section when present; the gate-record summary mentions 附件 earlier.
    let attach_start = crate::text::section_start(text, "附件").or_else(|| text.find("附件"));
    if let Some(i) = attach_start {
        let sec = &text[i..];
        let skip = sec.chars().next().map(|c| c.len_utf8()).unwrap_or(0);
        let end = sec[skip..]
            .find("\n## ")
            .map(|k| k + skip)
            .unwrap_or(sec.len());
        for m in re_path().find_iter(&sec[..end]) {
            let raw = m.as_str();
            let cand = expand_home(raw.trim_end_matches(['.', ',', ';', ':']));
            if !cand.exists() {
                missing.push(format!("附件路径不存在: {raw}"));
            }
        }
    }
    missing.extend(content_checks(text));
    missing.extend(crate::brief::brief_content(text));
    missing.extend(crate::pack::pack_check(text, cfg));
    let pf = crate::preflight::preflight(text, opts.channel.as_deref(), cfg);
    if !pf.ok {
        let before = missing.len();
        for f in pf.findings {
            missing.push(format!("preflight: {f}"));
        }
        if missing.len() == before {
            missing.push("preflight 未通过（无缺项明细）".into());
        }
    }
    let mut v = Verdict::from_findings(missing);
    if v.ok {
        v.notes.push(format!(
            "任务书存在、附件齐、preflight OK: {}",
            path.display()
        ));
    }
    v.notes.push(
        "站点配方库逐字携带检查未包含：交接包未附 recipe_gate 单源（见 FINAL_RELEASE_SPEC 边界）"
            .into(),
    );
    v
}
