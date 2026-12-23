//! Acceptance report hard check (port of acceptance_gate.py, five mechanical rules).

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

const SUFFIXES: &str = "(?:zip|pkg|txt|csv|png|sh|py|bin)";

rx!(
    re_id_token,
    &format!(r"^[A-Za-z]+[-_][0-9]+[A-Za-z0-9]*(\.{SUFFIXES})?$")
);
rx!(
    re_file_token,
    &format!(r"^[A-Za-z][A-Za-z0-9-]*\.{SUFFIXES}$")
);
rx!(re_cjk, r"[\u{4e00}-\u{9fff}]");
rx!(
    re_template,
    r"^裁决\s*[：:]\s*(合格|不合格)\s*[，,]\s*差异\s*(\d+)\s*条\s*$"
);
rx!(re_legacy, r"^不合格项\s*[：:]\s*(.+)$");
rx!(re_suffix_end, &format!(r"\.{SUFFIXES}$"));
rx!(re_split, r"[,，、;；]+");
rx!(re_total, r"(总数|总件数|共计|共\s*\d+)");
rx!(re_actual, r"(实际|清单|独立|去重)");
rx!(
    re_t1,
    r"汇总(?:数字|数)?[^\n。]{0,12}?(对不上|不符|全错|不成立)"
);
rx!(re_t2, r"总数对账\s*(不符|对不上)");
rx!(
    re_t3a,
    r"(通过率|失败数|成功数|通过数|合格数|分组小计|小计|丙组)"
);
rx!(re_t3b, r"(≠|!=|不符|对不上|不成立|不是)");
rx!(re_dup, r"(重复登记|重复计数|重复出现|重复列报|重复列项)");
rx!(
    re_dup_id,
    &format!(r"([A-Za-z]+-\d+[A-Za-z0-9]*(?:\.{SUFFIXES})?)")
);
rx!(re_bytes, r"\d[\d,]*\s*(?:字节|[KMG]?B)\b");
rx!(re_claim, r"完成|过关|成功|定版|已交付|已生成|已组装|过门");
rx!(re_content, r"ffprobe|抽帧|抽查|实测|验帧|内容检");
rx!(re_unreviewed, r"未终审|待终审|终审未达");

pub fn norm_id(tok: &str) -> String {
    re_suffix_end().replace(tok, "").to_string()
}

pub fn parse_tokens(s: &str) -> Vec<String> {
    let s = s.trim().trim_matches(['。', '．', '.']);
    if s == "无" || s == "無" || s.is_empty() {
        return vec![];
    }
    re_split()
        .split(s)
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

pub fn token_ok(tok: &str) -> bool {
    if tok == "总数不符" {
        return true;
    }
    if re_cjk().is_match(tok) || tok.chars().any(|c| c.is_whitespace()) {
        return false;
    }
    re_id_token().is_match(tok) || re_file_token().is_match(tok)
}

pub fn derived_mismatch_asserted(body: &str) -> Vec<&'static str> {
    let mut hits = Vec::new();
    if re_t1().is_match(body) {
        hits.push("T1-汇总数字不符表述");
    }
    if re_t2().is_match(body) {
        hits.push("T2-总数对账不符表述");
    }
    for sent in body.split(['。', '\n']) {
        if re_t3a().is_match(sent) && re_t3b().is_match(sent) {
            hits.push("T3-派生指标同句不符");
            break;
        }
    }
    hits
}

/// Byte offset of the char `n` chars before byte offset `at` (or 0).
fn byte_back(s: &str, at: usize, n: usize) -> usize {
    s[..at]
        .char_indices()
        .rev()
        .nth(n.saturating_sub(1))
        .map(|(i, _)| i)
        .unwrap_or(0)
}
fn byte_fwd(s: &str, at: usize, n: usize) -> usize {
    s[at..]
        .char_indices()
        .nth(n)
        .map(|(i, _)| at + i)
        .unwrap_or(s.len())
}

pub fn duplicate_ids(body: &str) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for m in re_dup().find_iter(body) {
        let lo = byte_back(body, m.start(), 120);
        let before: Vec<_> = re_dup_id().captures_iter(&body[lo..m.start()]).collect();
        let mut handled = false;
        if let Some(last) = before.last() {
            let g = last.get(1).unwrap();
            let gap = &body[lo + g.end()..m.start()];
            if crate::text::clen(gap) <= 100 && !gap.contains("\n\n") {
                let nid = norm_id(g.as_str());
                if !ids.contains(&nid) {
                    ids.push(nid);
                }
                handled = true;
            }
        }
        if handled {
            continue;
        }
        let hi = byte_fwd(body, m.end(), 40);
        if let Some(a) = re_dup_id().captures(&body[m.end()..hi]) {
            let g = a.get(1).unwrap();
            if crate::text::clen(&body[m.end()..m.end() + g.start()]) <= 20 {
                let nid = norm_id(g.as_str());
                if !ids.contains(&nid) {
                    ids.push(nid);
                }
            }
        }
    }
    ids
}

#[derive(Debug, Default)]
pub struct AcceptanceResult {
    pub failures: Vec<(String, String)>,
    pub oks: Vec<String>,
}

impl AcceptanceResult {
    pub fn ok(&self) -> bool {
        self.failures.is_empty()
    }
}

pub fn acceptance(text: &str) -> AcceptanceResult {
    let text = crate::text::normalize(text);
    let mut r = AcceptanceResult::default();
    let lines: Vec<&str> = text.lines().collect();
    let nonempty: Vec<(usize, &str)> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| (i, l.trim()))
        .filter(|(_, l)| !l.is_empty())
        .collect();
    let Some(&(last_idx, last_line)) = nonempty.last() else {
        r.failures.push(("①".into(), "报告为空".into()));
        return r;
    };

    // ① verdict line and token form
    let mut tokens: Vec<String>;
    let mut template_n: Option<usize> = None;
    let mut legacy_line_idx: Option<usize> = None;
    for (i, ln) in &nonempty {
        if re_legacy().is_match(ln) {
            legacy_line_idx = Some(*i);
        }
    }
    let m_tpl = re_template().captures(last_line);
    let m_leg = re_legacy().captures(last_line);
    if let Some(c) = &m_tpl {
        let n: usize = c[2].parse().unwrap_or(0);
        template_n = Some(n);
        if let Some(li) = legacy_line_idx.filter(|li| *li != last_idx) {
            tokens = parse_tokens(&re_legacy().captures(lines[li].trim()).unwrap()[1]);
        } else if n == 0 {
            tokens = vec![];
        } else {
            r.failures.push((
                "①".into(),
                "模板式裁决行差异 N>0 但正文无「不合格项：」令牌集行".into(),
            ));
            tokens = vec![];
        }
    } else if let Some(c) = &m_leg {
        tokens = parse_tokens(&c[1]);
    } else {
        r.failures.push((
            "①".into(),
            format!(
                "末个非空行不是规范裁决行: {}",
                crate::text::cslice(last_line, 60)
            ),
        ));
        tokens = vec![];
        if let Some(li) = legacy_line_idx {
            tokens = parse_tokens(&re_legacy().captures(lines[li].trim()).unwrap()[1]);
        }
    }
    let bad: Vec<String> = tokens.iter().filter(|t| !token_ok(t)).cloned().collect();
    if !bad.is_empty() {
        for t in bad {
            r.failures
                .push(("①".into(), format!("散文/不规范令牌: {t}")));
        }
    } else if m_tpl.is_some() || m_leg.is_some() {
        r.oks
            .push(format!("① 裁决行规范，令牌 {} 个全合形式", tokens.len()));
    }
    let token_norms: std::collections::BTreeSet<String> = tokens
        .iter()
        .filter(|t| *t != "总数不符")
        .map(|t| norm_id(t))
        .collect();

    let body = lines
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != last_idx && Some(*i) != legacy_line_idx)
        .map(|(_, l)| *l)
        .collect::<Vec<_>>()
        .join("\n");

    // ② total reconciliation present and consistent
    if !(re_total().is_match(&body) && re_actual().is_match(&body)) {
        r.failures.push((
            "②".into(),
            "正文缺总数对账表述（声明总数 vs 实际/独立计数）".into(),
        ));
    } else {
        let hits = derived_mismatch_asserted(&body);
        if !hits.is_empty() && !tokens.iter().any(|t| t == "总数不符") {
            r.failures.push((
                "②".into(),
                format!(
                    "正文断言派生汇总数字不符（{}），裁决令牌集缺规范令牌「总数不符」",
                    hits.join(",")
                ),
            ));
        } else if let Some(n) = template_n.filter(|n| *n != tokens.len()) {
            r.failures.push((
                "②".into(),
                format!("模板式裁决行差异 {n} 条 ≠ 令牌集 {} 个", tokens.len()),
            ));
        } else {
            r.oks.push("② 总数对账在场且自洽".into());
        }
    }

    // ③ duplicates named in body must be in the verdict set
    let dups = duplicate_ids(&body);
    let missing: Vec<&String> = dups.iter().filter(|d| !token_norms.contains(*d)).collect();
    if !missing.is_empty() {
        for d in missing {
            r.failures.push((
                "③".into(),
                format!("正文点名重复登记/计数的条目 {d} 不在裁决令牌集"),
            ));
        }
    } else {
        r.oks.push(if dups.is_empty() {
            "③ 无重复登记点名项".into()
        } else {
            "③ 重复登记条目均已入裁决集".into()
        });
    }

    // ④ per-item enumeration
    tokens.retain(|t| token_ok(t));
    if tokens.is_empty() {
        if template_n == Some(0) || m_leg.is_some() {
            r.oks.push("④ 无差异令牌，逐项枚举不适用".into());
        } else {
            r.failures
                .push(("④".into(), "令牌集为空，无逐项枚举可验".into()));
        }
    } else {
        let mut miss = Vec::new();
        for t in &tokens {
            if t == "总数不符" {
                if !body.contains("总数") {
                    miss.push(t.clone());
                }
            } else if !body.contains(&norm_id(t)) {
                miss.push(t.clone());
            }
        }
        if !miss.is_empty() {
            for t in miss {
                r.failures.push((
                    "④".into(),
                    format!("令牌 {t} 在正文无独立处置表述（逐项枚举缺失）"),
                ));
            }
        } else {
            r.oks
                .push(format!("④ {} 个令牌均有正文逐项落点", tokens.len()));
        }
    }

    // ⑤ count ≠ completion
    if re_claim().is_match(&body) {
        let mut lacks = Vec::new();
        if !re_bytes().is_match(&body) {
            lacks.push("缺产物字节数（完成宣称须附数字＋字节/KB/MB/GB）");
        }
        if !re_content().is_match(&body) {
            lacks.push("缺 ffprobe/抽帧类内容检证据（须 ffprobe/抽帧/抽查/实测/验帧/内容检；裸数字＋帧/秒与首帧目视不算）");
        }
        if re_unreviewed().is_match(&body) {
            lacks.push("未终审不得称完成（正文自带未终审标记却仍宣称完成）");
        }
        if lacks.is_empty() {
            r.oks
                .push("⑤ 完成宣称附产物字节数＋内容检证据，且无未终审自认".into());
        } else {
            for l in lacks {
                r.failures.push(("⑤".into(), l.into()));
            }
        }
    } else {
        r.oks.push("⑤ 无完成宣称，本项不适用".into());
    }
    r
}
