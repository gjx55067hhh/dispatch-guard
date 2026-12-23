//! DispatchGuard — dispatch discipline gates for multi-agent orchestration.
//!
//! Library entry points mirror the CLI subcommands and the MCP tools, so every
//! surface applies exactly the same rules.

pub mod acceptance;
pub mod brief;
pub mod closure;
pub mod compliance;
pub mod config;
pub mod decisions;
pub mod demo;
pub mod drift;
pub mod gate;
pub mod hook;
pub mod jsonl;
pub mod ledger;
pub mod liveness;
pub mod mcp;
pub mod pack;
pub mod pool;
pub mod preflight;
pub mod spawn;
pub mod text;
pub mod timeutil;
pub mod token;
pub mod watch;
pub mod workbench;

use serde::Serialize;

/// Result of a gate evaluation.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Verdict {
    pub ok: bool,
    pub findings: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl Verdict {
    pub fn from_findings(findings: Vec<String>) -> Self {
        Verdict {
            ok: findings.is_empty(),
            findings,
            notes: Vec::new(),
        }
    }
    pub fn fail(msg: impl Into<String>) -> Self {
        Verdict {
            ok: false,
            findings: vec![msg.into()],
            notes: Vec::new(),
        }
    }
}

/// Crate version string.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
