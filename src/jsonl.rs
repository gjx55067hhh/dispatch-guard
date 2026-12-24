//! Append-only JSONL writes that are atomic per record across processes.
//!
//! Builds the record plus trailing newline in one buffer, takes an exclusive
//! file lock, then issues a single `write_all`. `O_APPEND` alone is not enough
//! when `writeln!` splits a large record into multiple write syscalls.

use fs2::FileExt;
use serde_json::Value;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

/// Append one JSON value as a single locked, single-syscall JSONL record.
pub fn append_jsonl(path: &Path, entry: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
        }
    }
    let mut line = serde_json::to_vec(entry).map_err(|e| format!("JSON 序列化失败: {e}"))?;
    line.push(b'\n');
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        // Windows grants only FILE_APPEND_DATA to an append-only handle, and
        // LockFileEx then fails with "Access is denied"; ask for write access too.
        .write(cfg!(windows))
        .open(path)
        .map_err(|e| format!("打开 JSONL 失败 {}: {e}", path.display()))?;
    f.lock_exclusive()
        .map_err(|e| format!("JSONL 加锁失败 {}: {e}", path.display()))?;
    let result = f
        .write_all(&line)
        .map_err(|e| format!("JSONL 写入失败: {e}"));
    let _ = FileExt::unlock(&f);
    result
}
