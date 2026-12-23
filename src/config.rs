//! Runtime configuration (TOML). Defaults are generic and aligned with the
//! Agent Ratchet pool names; operators override pools, skill names and packs.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PackDef {
    pub skills: Vec<String>,
    pub core: Vec<String>,
    pub tools: String,
    pub model_selection: String,
    pub accept: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Pools that must report water level in a manifest.
    pub pools: Vec<String>,
    /// Pool that should receive code work when idle (memory exemption applies).
    pub code_pool: String,
    /// Pools whose busy state is not backed by manifest assignments.
    pub busy_exempt: Vec<String>,
    /// Skill names accepted in the gate record.
    pub skill_names: Vec<String>,
    /// Words that mark a task book as channel (browser / cross-machine) work.
    pub channel_words: Vec<String>,
    /// Pool names retired by a pool-set decision (flagged by the manifest audit).
    pub retired_pools: Vec<String>,
    /// Base directory for skill files referenced by packs.
    pub skills_dir: String,
    /// Base directory for core/knowledge files referenced by packs.
    pub core_dir: String,
    /// kind -> pack definition. Empty = built-in defaults.
    pub packs: BTreeMap<String, PackDef>,
    /// Manifest audit staleness limit in hours.
    pub manifest_max_age_h: f64,
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

impl Default for Config {
    fn default() -> Self {
        Config {
            pools: s(&["subagent", "remote", "worktree", "api", "browser", "peer"]),
            code_pool: "remote".into(),
            busy_exempt: s(&["browser", "api"]),
            skill_names: s(&[
                "worker-dispatch",
                "content-production-director",
                "computer-use-director",
                "image-production-director",
                "self-harness",
                "efficient-dev-flow",
            ]),
            channel_words: s(&["浏览器", "跨机", "remote-host"]),
            retired_pools: s(&["legacy-a", "legacy-b"]),
            skills_dir: "skills".into(),
            core_dir: "core".into(),
            packs: BTreeMap::new(),
            manifest_max_age_h: 48.0,
        }
    }
}

impl Config {
    pub fn from_toml(text: &str) -> Result<Config, String> {
        let cfg: Config = toml::from_str(text).map_err(|e| format!("配置解析失败: {e}"))?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn load(path: &Path) -> Result<Config, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("配置读取失败 {}: {e}", path.display()))?;
        Config::from_toml(&text)
    }

    /// Resolve config: explicit path > env > defaults.
    pub fn resolve(explicit: Option<&Path>) -> Result<Config, String> {
        if let Some(p) = explicit {
            return Config::load(p);
        }
        if let Some(p) = std::env::var_os("DISPATCH_GUARD_CONFIG") {
            return Config::load(Path::new(&p));
        }
        Ok(Config::default())
    }

    fn validate(&self) -> Result<(), String> {
        if self.pools.is_empty() {
            return Err("配置无效: pools 不能为空".into());
        }
        if !self.pools.contains(&self.code_pool) {
            return Err(format!(
                "配置无效: code_pool {:?} 不在 pools 中",
                self.code_pool
            ));
        }
        Ok(())
    }

    pub fn packs(&self) -> BTreeMap<String, PackDef> {
        if self.packs.is_empty() {
            crate::pack::default_packs(self)
        } else {
            self.packs.clone()
        }
    }
}
