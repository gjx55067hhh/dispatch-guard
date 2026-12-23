//! Text helpers that reproduce Python semantics used by the reference scripts:
//! lengths are counted in Unicode scalar values (Python `len` on `str`), and
//! slices such as `text[:2000]` are character slices.

use regex::Regex;
use std::sync::OnceLock;

/// Number of characters (Python `len`).
pub fn clen(s: &str) -> usize {
    s.chars().count()
}

/// First `n` characters (Python `s[:n]`).
pub fn cslice(s: &str, n: usize) -> &str {
    match s.char_indices().nth(n) {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

/// Normalize CRLF / CR line endings to LF.
pub fn normalize(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

fn heading_re(name: &str) -> Regex {
    Regex::new(&format!(r"(?m)^##\s*{}\s*$", regex::escape(name))).unwrap()
}

/// Body of the `## name` section up to the next `\n## ` heading, trimmed.
/// `None` when the section does not exist.
pub fn section(text: &str, name: &str) -> Option<String> {
    let re = heading_re(name);
    let m = re.find(text)?;
    let rest = &text[m.end()..];
    let end = rest.find("\n## ").unwrap_or(rest.len());
    Some(rest[..end].trim().to_string())
}

/// Compiled regex cache helper for static patterns.
pub fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).expect("valid regex"))
}

/// Expand a leading `~` to the home directory.
pub fn expand_home(p: &str) -> std::path::PathBuf {
    if let Some(rest) = p.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return std::path::PathBuf::from(home).join(rest);
        }
    }
    std::path::PathBuf::from(p)
}

/// Read a UTF-8 text file; error message is human readable.
pub fn read_text(path: &std::path::Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("读文件失败 {}: {e}", path.display()))?;
    let s =
        String::from_utf8(bytes).map_err(|_| format!("文件不是有效 UTF-8: {}", path.display()))?;
    Ok(normalize(&s))
}

/// Byte offset of the `## name` heading line, if present.
pub fn section_start(text: &str, name: &str) -> Option<usize> {
    heading_re(name).find(text).map(|m| m.start())
}
