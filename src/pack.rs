//! Auto-pack gate and renderer (port of pack_gate.py). The pack table is the
//! single source for both rendering (injecting a pack section) and checking.

use crate::config::{Config, PackDef};
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::OnceLock;

fn pd(
    skills: &[&str],
    core: &[&str],
    tools: &str,
    model_selection: &str,
    accept: &str,
    cfg: &Config,
) -> PackDef {
    let sk = |n: &&str| format!("{}/{n}/SKILL.md", cfg.skills_dir.trim_end_matches('/'));
    let cd = |n: &&str| format!("{}/{n}", cfg.core_dir.trim_end_matches('/'));
    PackDef {
        skills: skills.iter().map(sk).collect(),
        core: core.iter().map(cd).collect(),
        tools: tools.into(),
        model_selection: model_selection.into(),
        accept: accept.into(),
    }
}

/// Built-in pack table (generic paths; override via config `[packs]`).
pub fn default_packs(cfg: &Config) -> BTreeMap<String, PackDef> {
    let mut m = BTreeMap::new();
    let mut add = |k: &str, p: PackDef| {
        m.insert(k.to_string(), p);
    };
    add(
        "frontend",
        pd(
            &[
                "impeccable",
                "design-systems-criteria",
                "hallmark",
                "visual-inspection",
            ],
            &["frontend-domain/design-systems-criteria.md"],
            "design detector + spacing check 机械核；页面真加载截图裁图核",
            "设计/文案需外部模型时先加载 model-catalog 选弹（先过期优先）",
            "间距∈刻度集、触控≥44px、spacing check exit 0、页面真加载截图核过、骨架/占位不算成品",
            cfg,
        ),
    );
    add(
        "design",
        pd(
            &[
                "design-taste-frontend",
                "hallmark",
                "design-systems-criteria",
            ],
            &["frontend-domain/design-systems-criteria.md"],
            "hallmark audit/Floor + spacing check",
            "生图/外部模型先加载 model-catalog 选弹（先过期优先）",
            "hallmark Floor 过、间距刻度合规、真渲染截图核",
            cfg,
        ),
    );
    add(
        "media",
        pd(
            &[
                "image-production-director",
                "visual-inspection",
                "model-catalog",
            ],
            &["IMAGE-CORE.md"],
            "额度登记选图像/视频模型（先过期优先，一家不行换下一家）；产出裁图验收",
            "必经 model-catalog 选弹：额度/过期/通道核后选模型，汇报写明哪家哪个模型",
            "成图/成片真打开裁图核、选题成立、非骨架占位、模型与额度记录齐",
            cfg,
        ),
    );
    add(
        "data",
        pd(
            &["data-acquisition"],
            &["data-acquisition-domain/INDEX.md"],
            "通道决策定通道；recipes 配方随书逐字携带；接口→镜像→抓取→浏览器漏斗",
            "需外部 API/模型先加载 model-catalog 选弹（先过期优先）",
            "数据落盘带来源与抓取时间、通道与判读记录、acceptance 相关项过",
            cfg,
        ),
    );
    add(
        "browser",
        pd(
            &["computer-use-director"],
            &["COMPUTER-USE-CORE.md"],
            "已登录浏览器通道；站点配方随书；弹窗按配方处置",
            "需外部模型先加载 model-catalog 选弹（先过期优先）",
            "页面真状态截图/读数证据、登录态未破坏、终局回报",
            cfg,
        ),
    );
    add(
        "code",
        pd(
            &["efficient-dev-flow"],
            &[],
            "先红后绿：定版→红测试→施工→实跑验证；git diff 自查",
            "独立审计/双模型复跑先加载 model-catalog 选弹（先过期优先）",
            "测试红→绿实跑输出、页面/接口真加载（涉前端时）、diff 无越界",
            cfg,
        ),
    );
    add(
        "audit",
        pd(
            &["model-catalog", "security-audit"],
            &[],
            "外部 agent 异厂商审计，不许自审冒充",
            "必经 model-catalog 选弹（先过期优先，一家不行换下一家），汇报写明哪家哪个模型",
            "外部审计结论原文指针、问题清单分级、复跑证据",
            cfg,
        ),
    );
    add(
        "research",
        pd(
            &["model-catalog"],
            &["FRONTIER-SOURCES.md"],
            "一手源优先（arXiv/GitHub/HF/官方），周刊只作发现索引回溯原文",
            "外部模型/双模型复跑先加载 model-catalog 选弹（先过期优先）",
            "结论带一手出处链接、未证标注、与现行做法差异",
            cfg,
        ),
    );
    add(
        "ops",
        pd(
            &["computer-use-director"],
            &["COMPUTER-USE-CORE.md"],
            "只读探查默认无痕；改动备份先行回读验",
            "需外部模型先加载 model-catalog 选弹（先过期优先）",
            "改前改后读数、备份路径、回滚路、实测 exit 0",
            cfg,
        ),
    );
    add(
        "teaching",
        pd(
            &[],
            &[],
            "第一性原理逐层推导，讲清 why 与判对错",
            "需外部模型先加载 model-catalog 选弹（先过期优先）",
            "机制讲清、例子可复现、未证标注",
            cfg,
        ),
    );
    m
}

/// needs feature -> extra pack kind.
pub fn needs_pack(need: &str) -> Option<&'static str> {
    Some(match need {
        "image" | "image-gen" | "media-gen" | "video" => "media",
        "frontend" | "ui" => "frontend",
        "logged-in-browser" => "browser",
        "scrape" | "crawl" => "data",
        "independent" => "audit",
        "external-model" => "research",
        _ => return None,
    })
}

const DOMAIN_KEYWORDS: [(&str, &str); 4] = [
    (r"前端|页面|网页|UI|界面|landing|小站|网站", "frontend"),
    (r"生图|图像生成|图片生成|海报|封面图|视频生成|成片", "media"),
    (r"抓取|爬虫|抓网页|平台数据", "data"),
    (r"已登录浏览器|浏览器操作|登录态操作", "browser"),
];

const META_KINDS: [&str; 3] = ["research", "audit", "teaching"];

pub fn packs_for(kind: &str, needs: &[String], cfg: &Config) -> Vec<String> {
    let packs = cfg.packs();
    let mut kinds = Vec::new();
    if packs.contains_key(kind) {
        kinds.push(kind.to_string());
    }
    for n in needs {
        if let Some(k) = needs_pack(n.trim()) {
            if packs.contains_key(k) && !kinds.iter().any(|x| x == k) {
                kinds.push(k.to_string());
            }
        }
    }
    kinds
}

fn skill_name(path: &str) -> String {
    let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
    if parts.len() >= 2 {
        parts[parts.len() - 2].to_string()
    } else {
        path.to_string()
    }
}

/// Render the `## 自动装包` section.
pub fn render_pack(kind: &str, needs: &[String], pool: &str, cfg: &Config) -> String {
    let packs = cfg.packs();
    let kinds = packs_for(kind, needs, cfg);
    let mut lines = vec![
        "## 自动装包（网关注入，会话只写目标，装包不靠自觉）".to_string(),
        format!(
            "- kind={kind} needs={} 装包域={}",
            if needs.is_empty() {
                "无".to_string()
            } else {
                needs.join(",")
            },
            kinds.join(",")
        ),
    ];
    for k in &kinds {
        let Some(p) = packs.get(k) else { continue };
        lines.push(format!("### 装包:{k}"));
        for s in &p.skills {
            let remote = if pool == "remote" || pool == "worktree" {
                "；remote 工人 skills 目录同名技能"
            } else {
                ""
            };
            lines.push(format!(
                "- 技能真读:{}（{s}{remote}）开工先真读 SKILL.md 全文再动手",
                skill_name(s)
            ));
        }
        for c in &p.core {
            lines.push(format!("- CORE/KB 先读:{c}"));
        }
        lines.push(format!("- 工具/MCP:{}", p.tools));
        lines.push(format!("- 额度登记选弹:{}", p.model_selection));
        lines.push(format!("- 验收判据:{}", p.accept));
    }
    lines.push("- 装包纪律:技能未真读不许开工；验收判据逐项实测，骨架/占位/假数据不算成品；缺工具先报卡点不许裸做。".into());
    lines.join("\n") + "\n"
}

fn re_kind() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    C.get_or_init(|| Regex::new(r"kind=([\w-]+)").unwrap())
}
fn re_needs() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    C.get_or_init(|| Regex::new(r"needs=([\w,-]+)").unwrap())
}
fn re_pack_head() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    C.get_or_init(|| Regex::new(r"(?m)^##\s*自动装包.*$").unwrap())
}
fn re_pack_split() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    C.get_or_init(|| Regex::new(r"(?m)^##\s*自动装包").unwrap())
}

/// Check that a task book carries the packs its domain requires.
pub fn pack_check(text: &str, cfg: &Config) -> Vec<String> {
    let text = crate::text::normalize(text);
    let packs = cfg.packs();
    let mut kinds: Vec<String> = Vec::new();
    let mut declared: Option<String> = None;
    if let Some(m) = re_kind().captures(&text) {
        let k = m[1].to_string();
        if packs.contains_key(&k) {
            declared = Some(k.clone());
            kinds.push(k);
            if let Some(nm) = re_needs().captures(&text) {
                for n in nm[1].split(',') {
                    if let Some(k) = needs_pack(n.trim()) {
                        if !kinds.iter().any(|x| x == k) {
                            kinds.push(k.to_string());
                        }
                    }
                }
            }
        }
    }
    let before_pack = re_pack_split().split(&text).next().unwrap_or(&text);
    let head = crate::text::cslice(before_pack, 3000);
    let meta = declared
        .as_deref()
        .map(|d| META_KINDS.contains(&d))
        .unwrap_or(false);
    if !meta {
        for (pat, k) in DOMAIN_KEYWORDS {
            let re = Regex::new(pat).unwrap();
            if re.is_match(head) && !kinds.iter().any(|x| x == k) {
                kinds.push(k.to_string());
            }
        }
    }
    if kinds.is_empty() {
        return vec![];
    }
    kinds.sort();
    let Some(sec_m) = re_pack_head().find(&text) else {
        return vec![format!(
            "缺自动装包段（命中域 {kinds:?}：须经网关派工自动装包，或手工补齐域技能/CORE/工具/额度登记/验收判据），禁止派工"
        )];
    };
    let sec = &text[sec_m.end()..];
    let mut missing = Vec::new();
    for k in &kinds {
        let Some(p) = packs.get(k) else { continue };
        for s in &p.skills {
            let name = skill_name(s);
            if !sec.contains(&name) {
                missing.push(format!("自动装包缺 {k} 域技能 {name}，禁止派工"));
            }
        }
        if !sec.contains("验收判据") {
            missing.push(format!("自动装包缺 {k} 验收判据，禁止派工"));
            break;
        }
    }
    missing
}

/// Built-in self-test mirroring the reference script's regression cases.
pub fn self_test(cfg: &Config) -> (bool, Vec<String>) {
    let mut fails = Vec::new();
    let full = format!(
        "# 任务书：小站前端页面\n## 目标\n做前端页面生图\n{}",
        render_pack("frontend", &["image-gen".into()], "", cfg)
    );
    if !pack_check(&full, cfg).is_empty() {
        fails.push("全装包书误拦".to_string());
    }
    let bare = format!(
        "# 任务书：小站前端页面\n## 目标\n做前端页面，子agent裸做骨架\n{}",
        "x".repeat(300)
    );
    if pack_check(&bare, cfg).is_empty() {
        fails.push("漏装包标本未被咬".into());
    }
    let plain = format!(
        "# 任务书：核对台账\n## 目标\n核 dispatch-ledger.jsonl 行数回报\n{}",
        "x".repeat(300)
    );
    if !pack_check(&plain, cfg).is_empty() {
        fails.push("无域书误拦".into());
    }
    let meta = format!(
        "# 任务书：各域存量审计\n## 目标\n前端/数据获取域与前沿对账，抓取配方核查\n{}",
        render_pack("research", &["audit".into()], "", cfg)
    );
    if !pack_check(&meta, cfg).is_empty() {
        fails.push("research 元提及误拦".into());
    }
    let evade = format!(
        "# 任务书：做前端页面\n## 目标\n写网页界面\n{}",
        render_pack("code", &[], "", cfg)
    );
    if pack_check(&evade, cfg).is_empty() {
        fails.push("code 借道前端未被咬".into());
    }
    let dash = format!(
        "# 任务书：在制量\n## 目标\ndashboard在飞单清单，回收时长入usage_metrics\n{}",
        render_pack("code", &[], "", cfg)
    );
    if !pack_check(&dash, cfg).is_empty() {
        fails.push("dashboard/code装包自触发误拦".into());
    }
    (fails.is_empty(), fails)
}
