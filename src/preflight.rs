//! Task-book structural preflight (port of dispatch_preflight.py, checks 1-12).

use crate::config::Config;
use crate::text::{clen, cslice};
use crate::Verdict;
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

fn segments(text: &str) -> Vec<&str> {
    text.split(['。', '；', ';', '\n']).collect()
}

// ---------------- check 1: gate record ----------------
rx!(re_summary, r"OK[：:]|FAIL[：:]");
rx!(
    re_future,
    r"将回读|将读|会运行|拟运行|待运行|待读|将写|待补|将补|计划运行"
);

pub fn check_gate_record(text: &str, cfg: &Config) -> Vec<String> {
    let mut missing = Vec::new();
    let head = cslice(text, 2000);
    let Some(start) = head.find("过门记录") else {
        missing.push("过门记录首段（须在正文前 2000 字内）".into());
        return missing;
    };
    let nxt = text[start + "过门记录".len()..]
        .find("\n## ")
        .map(|i| start + "过门记录".len() + i)
        .unwrap_or(text.len());
    let sec = &text[start..nxt];
    if !re_summary().is_match(sec) {
        missing.push("过门记录缺 preflight 实际输出摘要（须摘录 OK 行或 FAIL 缺项清单原文，「preflight已运行」六字不算摘要）".into());
    }
    let skill_ok = cfg
        .skill_names
        .iter()
        .any(|s| !s.is_empty() && sec.contains(s.as_str()));
    if !(skill_ok && sec.contains('§') && sec.contains("CORE")) {
        missing.push("过门记录未点名已读技能名与节号（须写明技能名＋§号＋CORE 字样）".into());
    }
    if !sec.contains('已') || re_future().is_match(sec) {
        missing.push(
            "过门记录非过去时表述（须以已完成时写成：已读/已回读/已运行，不许将来时门动作）".into(),
        );
    }
    missing
}

// ---------------- checks 2,3,8,4 ----------------
fn element_present(text: &str, kw: &str) -> bool {
    let re = Regex::new(&format!(r"(#{{1,4}}\s*[^\n]*{kw}|(\*\*|【){kw})")).unwrap();
    re.is_match(text)
}

rx!(
    re_staged,
    r"水位|一步一报|一关一报|进度节点|分阶段回报|阶段回报|节点回报|每\s*\d+\s*(?:分钟|小时)[^。\n]{0,12}回报"
);

fn check_structure(text: &str) -> Vec<String> {
    let mut missing = Vec::new();
    for kw in ["目标", "结束", "产出", "边界"] {
        if !element_present(text, kw) {
            missing.push(format!("四要素缺「{kw}」节"));
        }
    }
    // Prefer the "## 汇报纪律" heading: the gate-record summary line itself
    // contains "汇报纪律（含水位）", which would otherwise satisfy the water-level check.
    let Some(idx) = text.find("## 汇报纪律").or_else(|| text.find("汇报纪律")) else {
        missing.push("汇报纪律节".into());
        return missing_with_attach(text, missing);
    };
    let sec = cslice(&text[idx..], 1500);
    let mut has_staged = re_staged().is_match(sec);
    if !has_staged {
        let n_report = sec.matches("回报").count();
        if n_report >= 2 && (sec.contains("节点") || sec.contains("阶段")) {
            has_staged = true;
        }
    }
    if !has_staged {
        missing.push("汇报纪律水位实质（汇报纪律节须含分阶段水位：水位节点逐个写明，或一步一报/一关一报，或每 N 分钟回报；只有终局一句回报不算）".into());
    }
    missing_with_attach(text, missing)
}

fn missing_with_attach(text: &str, mut missing: Vec<String>) -> Vec<String> {
    if !text.contains("附件") {
        missing.push("附件清单".into());
    }
    missing
}

// ---------------- check 6: channel items ----------------
rx!(
    re_ch_a,
    r"指定浏览器|指定的浏览器|只用指定|使用指定浏览器|在指定浏览器|只在指定环境|指定环境(?:中|内)?操作|指定浏览器／指定环境|指定浏览器/指定环境"
);
rx!(
    re_ch_b,
    r"登录态保护|保护登录态|保护登录会话|保护.*登录会话"
);
rx!(
    re_ch_c_fixed,
    r"试一次即停|试一次不过即停|验证试一次|遇验证.*试一次"
);
rx!(
    re_ch_c_p1,
    r"(?:验证码|登录墙|风控|验证)[^。\n]{0,20}(?:试一次|一次)[^。\n]{0,12}(?:即停|停手回报|即停回报)"
);
rx!(
    re_ch_c_p2,
    r"(?:试一次|一次)[^。\n]{0,12}(?:即停|停手回报|即停回报)[^。\n]{0,20}(?:验证码|登录墙|风控|验证)"
);
rx!(
    re_ch_d_fixed,
    r"找不到[^。\n]{0,12}先[^。\n]{0,8}核查|找不到先核查"
);
rx!(re_ch_d_verify, r"核查|核对|七步");
rx!(re_ch_d_concl, r"下结论|判不存在|断定不存在|不许判");

pub fn check_channel_items(text: &str) -> Vec<String> {
    let mut missing = Vec::new();
    if !re_ch_a().is_match(text) {
        missing.push(
            "通道纪律逐条缺「指定浏览器/环境」组（须逐条写明只用指定浏览器/指定环境）".into(),
        );
    }
    if !re_ch_b().is_match(text) {
        missing.push("通道纪律逐条缺「登录态保护」组（须逐条写明登录态保护）".into());
    }
    let ok_c = re_ch_c_fixed().is_match(text)
        || re_ch_c_p1().is_match(text)
        || re_ch_c_p2().is_match(text);
    if !ok_c {
        missing.push("通道纪律逐条缺「遇验证试一次即停回报」组（须逐条写明遇验证码/登录墙/风控试一次即停回报）".into());
    }
    let mut ok_d = re_ch_d_fixed().is_match(text);
    if !ok_d {
        ok_d = segments(text).into_iter().any(|seg| {
            seg.contains("找不到")
                && re_ch_d_verify().is_match(seg)
                && re_ch_d_concl().is_match(seg)
        });
    }
    if !ok_d {
        missing.push(
            "通道纪律逐条缺「找不到先核查再下结论」组（须逐条写明找不到目标先核查再下结论）".into(),
        );
    }
    missing
}

// ---------------- check 7: login-state concreteness ----------------
rx!(re_cookie, r"[Cc]ookie");
rx!(re_logout, r"退出登录|退出.*登录|登出");
rx!(
    re_clear,
    r"清除[^。\n]{0,8}(cookie|Cookie|会话)|删除[^。\n]{0,8}cookie"
);
rx!(re_switch, r"切换账号|切换.*账号");
rx!(re_cred, r"(代填|索取|记录|输入)[^。\n]{0,10}(密码|验证码)");
rx!(re_recover, r"账号恢复流程|恢复流程|找回账号");
rx!(re_prohibit, r"不许|禁止|不得");

pub fn check_login_concrete(text: &str) -> Vec<String> {
    let mut missing = Vec::new();
    let objs = [
        text.contains("登录会话"),
        text.contains("登录态"),
        re_cookie().is_match(text),
        text.contains("会话凭据"),
    ];
    if objs.iter().filter(|b| **b).count() < 2 {
        missing.push("登录态保护具体性缺「保护对象具体」项（须点名至少两类对象，如登录会话/浏览器登录态/cookie/会话凭据）".into());
    }
    let acts = [
        re_logout().is_match(text),
        re_clear().is_match(text),
        re_switch().is_match(text),
        re_cred().is_match(text),
        re_recover().is_match(text),
    ];
    if acts.iter().filter(|b| **b).count() < 3 || !re_prohibit().is_match(text) {
        missing.push("登录态保护具体性缺「禁止动作具体」项（须逐条写明至少三类禁止动作，如不许退出登录/不许清除cookie或会话/不许切换账号/不许代填索取记录密码验证码/不许走账号恢复流程）".into());
    }
    missing
}

// ---------------- check 9: chunk return + account pinning ----------------
rx!(re_chunk, r"逐块|分段|chunk|CHUNK");
rx!(re_code, r"`[^`]*`");
rx!(re_meta, r"check\s*9|check9|机关\s*1|回放|否决词表");
rx!(re_confirm, r"确认才续|确认后才续");
rx!(re_failstop, r"失败不续|不自动续|失败即停");
rx!(re_fetch, r"取图|取文件|登录态操作");
rx!(re_channel_noun, r"浏览器|通道|实例");

/// Generation verb: 生成|产出|完成|running|pass, or 续 not followed by 记/写/接/篇.
fn has_gen_verb(line: &str) -> bool {
    if ["生成", "产出", "完成", "running", "pass"]
        .iter()
        .any(|w| line.contains(w))
    {
        return true;
    }
    let chars: Vec<char> = line.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if *c == '续' {
            let next = chars.get(i + 1).copied();
            if !matches!(next, Some('记') | Some('写') | Some('接') | Some('篇')) {
                return true;
            }
        }
    }
    false
}

pub fn check_chunk_return(text: &str) -> Vec<String> {
    let mut missing = Vec::new();
    let triggered = text.lines().any(|ln| {
        let l = re_code().replace_all(ln, "").to_string();
        re_chunk().is_match(&l) && has_gen_verb(&l) && !re_meta().is_match(&l)
    });
    if triggered {
        if !(text.contains("接触表") && text.contains("字节")) {
            missing.push("逐块回传缺「每块产物回传方式」（须写明接触表＋文件字节）".into());
        }
        if !re_confirm().is_match(text) {
            missing.push("逐块回传缺「指挥确认才续」（须写明指挥确认后才续下一块）".into());
        }
        if !re_failstop().is_match(text) {
            missing.push("逐块回传缺「失败即停」（须写明失败不续/不自动续/失败即停）".into());
        }
    }
    if re_fetch().is_match(text) && !(text.contains("账号") && re_channel_noun().is_match(text)) {
        missing.push("账号/通道未钉死（取图/取文件/登录态操作须点名账号＋浏览器/通道/实例，只写「去拿」不算）".into());
    }
    missing
}

// ---------------- check 10 ----------------
rx!(
    re_stop,
    r"停工|停止生成|停生成|已停|工人更替|换工人|关闭.{0,10}任务|关闭.*窗口"
);

pub fn check_stop_process_audit(text: &str) -> Vec<String> {
    if re_stop().is_match(text) && !text.contains("实例内进程核查") {
        return vec!["停工/换工人缺「实例内进程核查」项（须写明实例内后台进程状态核查：进程是否已停/仍在跑、队列是否为空、PID 与日志尾行；只写「已关闭浏览器窗口/已停工人」不得记作已安全停工）".into()];
    }
    vec![]
}

// ---------------- check 11 ----------------
const DENY_PLEDGE: [&str; 8] = [
    "誓死完成",
    "保证完成",
    "百分百不出差错",
    "百分之百不出差错",
    "绝对不出错",
    "绝对没问题",
    "零失误",
    "万无一失",
];
rx!(re_quote, r#"「[^」]*」|"[^"]*"|'[^']*'"#);
rx!(re_bare_deny, r"百分百|百分之百");
rx!(re_claim, r"完成|过关|成功|定版|交付|通关|不出差错|不出错");

pub fn check_absolute_promise(text: &str) -> Vec<String> {
    let stripped = re_quote().replace_all(text, "").to_string();
    for seg in segments(&stripped) {
        for ph in DENY_PLEDGE {
            if seg.contains(ph) {
                return vec![format!("绝对承诺词否决（完成宣称附近出现「{ph}」类绝对承诺词，须改写为可核查的完成标准）")];
            }
        }
        let chars: Vec<char> = seg.chars().collect();
        for m in re_bare_deny().find_iter(seg) {
            let s = clen(&seg[..m.start()]);
            let e = clen(&seg[..m.end()]);
            let lo = s.saturating_sub(4);
            let hi = (e + 4).min(chars.len());
            let window: String = chars[lo..hi].iter().collect();
            if re_claim().is_match(&window) {
                return vec!["绝对承诺词否决（完成宣称附近出现「百分百」类绝对承诺词，须改写为可核查的完成标准）".into()];
            }
        }
    }
    vec![]
}

// ---------------- check 12 ----------------
rx!(re_recipe_body, r"重载|连点|点击|坐标|按配方处置");
rx!(re_classify, r"分类|先按配方");

pub fn is_channelish(text: &str, channel: Option<&str>, cfg: &Config) -> bool {
    let flag = matches!(channel, Some(c) if c != "none");
    flag || cfg
        .channel_words
        .iter()
        .any(|w| !w.is_empty() && text.contains(w.as_str()))
}

pub fn check_site_recipe(text: &str, cfg: &Config) -> Vec<String> {
    if !cfg
        .channel_words
        .iter()
        .any(|w| !w.is_empty() && text.contains(w.as_str()))
    {
        return vec![];
    }
    let Some(start) = text.find("站点配方") else {
        return vec!["站点配方未明示（浏览器/跨机任务书须设「站点配方」节：有在册站点配方逐条附原文，无配方须明写「无在册站点配方」＋停表分类；缺此节判 FAIL）".into()];
    };
    let nxt = text[start + "过门记录".len()..]
        .find("\n## ")
        .map(|i| start + "过门记录".len() + i)
        .unwrap_or(text.len());
    let sec = &text[start..nxt];
    let mut missing = Vec::new();
    if !sec.contains("无在册站点配方") && !re_recipe_body().is_match(sec) {
        missing.push("站点配方节无配方原文（有在册站点配方须逐条附原文，无配方须明写「无在册站点配方」；只有节名不算）".into());
    }
    if !(text.contains("可关弹窗") && text.contains("登录墙") && re_classify().is_match(text))
    {
        missing.push("停表规则未分类（须写清可关弹窗与硬登录墙的分类：可关弹窗先按配方处置，关不掉才按登录墙停手回报；只写「登录墙试一次即停」会把可关弹窗误判成硬墙）".into());
    }
    missing
}

/// Full preflight.
pub fn preflight(text: &str, channel: Option<&str>, cfg: &Config) -> Verdict {
    let text = crate::text::normalize(text);
    let text = text.as_str();
    let mut missing = Vec::new();
    missing.extend(check_gate_record(text, cfg));
    missing.extend(check_structure(text));
    if is_channelish(text, channel, cfg) {
        if !text.contains("通道纪律") {
            missing.push("通道纪律（双层门·通道层）".into());
        }
        if !text.contains("Computer Use") && !text.contains("COMPUTER-USE") {
            missing.push("Computer Use 域要点附书字样（双层门·通道层）".into());
        }
        missing.extend(check_channel_items(text));
        missing.extend(check_login_concrete(text));
        missing.extend(check_site_recipe(text, cfg));
    }
    missing.extend(check_chunk_return(text));
    missing.extend(check_stop_process_audit(text));
    missing.extend(check_absolute_promise(text));
    Verdict::from_findings(missing)
}

/// Replay a single numbered check (1, 9, 10, 11, 12).
pub fn preflight_only(text: &str, n: u32, cfg: &Config) -> Result<Verdict, String> {
    let text = crate::text::normalize(text);
    let f = match n {
        1 => check_gate_record(&text, cfg),
        9 => check_chunk_return(&text),
        10 => check_stop_process_audit(&text),
        11 => check_absolute_promise(&text),
        12 => check_site_recipe(&text, cfg),
        _ => return Err("--only-check 只支持 1/9/10/11/12".into()),
    };
    Ok(Verdict::from_findings(f))
}
