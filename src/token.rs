//! Agent Ratchet–compatible single-use `dispatch_token` verification.
//!
//! Wire format matches `dispatch_gateway.token_guard.TokenGuard`:
//! `dg_tok_<urlsafe-b64-payload>.<urlsafe-b64-hmac-sha256>`, secret from
//! `DISPATCH_GATEWAY_SECRET` or `<state_dir>/.dispatch-secret`, consumed nonces
//! in `<state_dir>/token-guard-state.json`.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha2::Sha256;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const TOKEN_PREFIX: &str = "dg_tok_";
const ENV_SECRET: &str = "DISPATCH_GATEWAY_SECRET";

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone)]
pub struct TokenVerification {
    pub ok: bool,
    pub code: String,
    pub detail: String,
    pub task_id: String,
    pub pool: String,
    pub nonce: String,
}

impl TokenVerification {
    fn fail(code: &str, detail: impl Into<String>) -> Self {
        TokenVerification {
            ok: false,
            code: code.into(),
            detail: detail.into(),
            task_id: String::new(),
            pool: String::new(),
            nonce: String::new(),
        }
    }
}

fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn resolve_secret(state_dir: &Path) -> Result<Vec<u8>, String> {
    if let Ok(v) = std::env::var(ENV_SECRET) {
        let t = v.trim();
        if !t.is_empty() {
            return Ok(t.as_bytes().to_vec());
        }
    }
    let p = state_dir.join(".dispatch-secret");
    if p.exists() {
        let raw = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
        let t = raw.trim();
        if !t.is_empty() {
            return Ok(t.as_bytes().to_vec());
        }
    }
    Err("缺少 dispatch token 密钥（DISPATCH_GATEWAY_SECRET 或 state_dir/.dispatch-secret）".into())
}

fn sign(secret: &[u8], payload_b64: &str) -> String {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC key");
    mac.update(payload_b64.as_bytes());
    URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
}

fn state_path(state_dir: &Path) -> PathBuf {
    state_dir.join("token-guard-state.json")
}

fn load_state(state_dir: &Path) -> BTreeMap<String, Value> {
    let p = state_path(state_dir);
    if !p.exists() {
        return BTreeMap::from([
            ("consumed".into(), json!({})),
            ("issued_count".into(), json!(0)),
        ]);
    }
    match std::fs::read_to_string(&p)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    {
        Some(Value::Object(map)) => {
            let mut out: BTreeMap<String, Value> = map.into_iter().collect();
            out.entry("consumed".into()).or_insert_with(|| json!({}));
            out.entry("issued_count".into()).or_insert_with(|| json!(0));
            out
        }
        _ => BTreeMap::from([
            ("consumed".into(), json!({})),
            ("issued_count".into(), json!(0)),
        ]),
    }
}

fn save_state(state_dir: &Path, state: &BTreeMap<String, Value>) -> Result<(), String> {
    std::fs::create_dir_all(state_dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(state).map_err(|e| e.to_string())? + "\n";
    // Lock via a side lock file so concurrent verifiers serialize consume.
    let lock_path = state_dir.join("token-guard-state.lock");
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|e| e.to_string())?;
    use fs2::FileExt;
    lock.lock_exclusive().map_err(|e| e.to_string())?;
    std::fs::write(state_path(state_dir), text).map_err(|e| e.to_string())?;
    let _ = FileExt::unlock(&lock);
    Ok(())
}

/// Verify (and optionally consume) a Ratchet-style `dispatch_token`.
pub fn verify_token(
    token: &str,
    state_dir: &Path,
    ledger_task_pool: Option<&str>,
    consume: bool,
) -> TokenVerification {
    let raw = token.trim();
    if raw.is_empty() || !raw.starts_with(TOKEN_PREFIX) {
        return TokenVerification::fail(
            "TOKEN_INVALID_SIGNATURE",
            "Missing or malformed dispatch_token (expected prefix 'dg_tok_')",
        );
    }
    let body = &raw[TOKEN_PREFIX.len()..];
    let mut parts = body.splitn(2, '.');
    let (Some(payload_b64), Some(provided_sig)) = (parts.next(), parts.next()) else {
        return TokenVerification::fail(
            "TOKEN_INVALID_SIGNATURE",
            "Malformed dispatch_token structure (expected <payload>.<sig>)",
        );
    };
    if payload_b64.is_empty() || provided_sig.is_empty() {
        return TokenVerification::fail(
            "TOKEN_INVALID_SIGNATURE",
            "Malformed dispatch_token structure (expected <payload>.<sig>)",
        );
    }
    let secret = match resolve_secret(state_dir) {
        Ok(s) => s,
        Err(e) => {
            return TokenVerification::fail("TOKEN_SECRET_MISSING", e);
        }
    };
    let expected = sign(&secret, payload_b64);
    if expected != provided_sig {
        return TokenVerification::fail(
            "TOKEN_INVALID_SIGNATURE",
            "HMAC-SHA256 signature verification failed (forged or wrong secret)",
        );
    }
    let payload_bytes = match URL_SAFE_NO_PAD.decode(payload_b64.as_bytes()) {
        Ok(b) => b,
        Err(_) => {
            return TokenVerification::fail(
                "TOKEN_INVALID_SIGNATURE",
                "Token payload could not be decoded",
            );
        }
    };
    let payload: Value = match serde_json::from_slice(&payload_bytes) {
        Ok(v) => v,
        Err(_) => {
            return TokenVerification::fail(
                "TOKEN_INVALID_SIGNATURE",
                "Token payload could not be decoded as valid JSON",
            );
        }
    };
    let task_id = payload
        .get("task_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let pool = payload
        .get("pool")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let nonce = payload
        .get("nonce")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let issued_at = payload
        .get("issued_at")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let expires_at = payload
        .get("expires_at")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);

    let mut res = TokenVerification {
        ok: true,
        code: "OK".into(),
        detail: String::new(),
        task_id: task_id.clone(),
        pool: pool.clone(),
        nonce: nonce.clone(),
    };

    if pool != "subagent" {
        res.ok = false;
        res.code = "TOKEN_POOL_MISMATCH".into();
        res.detail = format!("Token pool must be 'subagent' (got {pool:?})");
        return res;
    }
    if now_epoch() > expires_at {
        res.ok = false;
        res.code = "TOKEN_EXPIRED".into();
        res.detail = format!("Token expired at epoch {expires_at} (now={})", now_epoch());
        return res;
    }
    if let Some(lp) = ledger_task_pool {
        if lp != "subagent" {
            res.ok = false;
            res.code = "TOKEN_POOL_MISMATCH".into();
            res.detail =
                format!("Ledger entry {task_id:?} is bound to pool={lp:?}, not 'subagent'");
            return res;
        }
    }
    // Serialize consume under the state lock.
    let mut state = load_state(state_dir);
    let consumed = state
        .entry("consumed".into())
        .or_insert_with(|| json!({}))
        .as_object_mut();
    if let Some(map) = consumed {
        if map.contains_key(&nonce) {
            res.ok = false;
            res.code = "TOKEN_REPLAYED".into();
            res.detail = format!("Single-use token nonce {nonce:?} was already consumed");
            return res;
        }
        if consume {
            map.insert(nonce.clone(), json!({"task_id": task_id, "at": issued_at}));
            if let Err(e) = save_state(state_dir, &state) {
                res.ok = false;
                res.code = "TOKEN_STATE_WRITE".into();
                res.detail = e;
                return res;
            }
        }
    }
    res.detail = format!("Verified dispatch_token for ledger task {task_id}");
    res
}

/// True when the string looks like a Ratchet `dg_tok_` token.
pub fn looks_like_token(s: &str) -> bool {
    s.trim().starts_with(TOKEN_PREFIX)
}
