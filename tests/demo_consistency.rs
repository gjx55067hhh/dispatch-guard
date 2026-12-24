//! The committed demo outputs in evidence/demo must be exactly what the current
//! binary writes on a fresh run. Only wall-clock timestamps are ignored.

mod common;
use common::*;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

fn collect(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            collect(root, &p, out);
        } else {
            let rel = p
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let mut bytes = fs::read(&p).unwrap();
            // Git may check text files out with CRLF on Windows; compare content only.
            if let Ok(text) = std::str::from_utf8(&bytes) {
                if text.contains("\r\n") {
                    bytes = text.replace("\r\n", "\n").into_bytes();
                }
            }
            out.insert(rel, bytes);
        }
    }
}

/// Replace the value of every "at"/"ts" timestamp field with a fixed marker.
fn normalize(bytes: &[u8]) -> String {
    let s = String::from_utf8_lossy(bytes).to_string();
    let mut out = String::new();
    let mut rest = s.as_str();
    loop {
        let next = ["\"at\":\"", "\"ts\":\""]
            .iter()
            .filter_map(|k| rest.find(k).map(|i| (i, k.len())))
            .min();
        let Some((i, klen)) = next else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..i + klen]);
        out.push_str("<timestamp>");
        let after = &rest[i + klen..];
        match after.find('"') {
            Some(end) => rest = &after[end..],
            None => return out,
        }
    }
}

/// Returns a list of differences between a fresh demo directory and the committed one.
fn compare(fresh: &Path, committed: &Path) -> Vec<String> {
    let mut a = BTreeMap::new();
    let mut b = BTreeMap::new();
    collect(fresh, fresh, &mut a);
    collect(committed, committed, &mut b);
    let mut diffs = Vec::new();
    for k in a.keys() {
        if !b.contains_key(k) {
            diffs.push(format!("missing from committed evidence/demo: {k}"));
        }
    }
    for k in b.keys() {
        if !a.contains_key(k) {
            diffs.push(format!("committed evidence/demo has extra file: {k}"));
        }
    }
    for (k, v) in &a {
        if let Some(w) = b.get(k) {
            if normalize(v) != normalize(w) {
                diffs.push(format!("content differs: {k}"));
            }
        }
    }
    diffs
}

fn fresh_demo() -> tempfile::TempDir {
    let td = tempfile::tempdir().unwrap();
    let out = td.path().join("demo");
    let o = run(&["demo", "--dir", out.to_str().unwrap()]);
    assert_eq!(code(&o), 0, "{}", all(&o));
    td
}

fn committed() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("evidence/demo")
}

fn copy_dir(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for e in fs::read_dir(src).unwrap() {
        let p = e.unwrap().path();
        let t = dst.join(p.file_name().unwrap());
        if p.is_dir() {
            copy_dir(&p, &t);
        } else {
            fs::copy(&p, &t).unwrap();
        }
    }
}

#[test]
fn committed_demo_matches_fresh_run_of_current_binary() {
    let td = fresh_demo();
    let diffs = compare(&td.path().join("demo"), &committed());
    assert!(
        diffs.is_empty(),
        "evidence/demo is not a fresh demo output: {diffs:?}"
    );
}

#[test]
fn fresh_demo_dir_field_is_independent_of_output_location() {
    let td = fresh_demo();
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(td.path().join("demo/demo-report.json")).unwrap())
            .unwrap();
    assert_eq!(report["dir"], "<demo-dir>");
    let inside = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/demo-consistency-inside");
    let _ = fs::remove_dir_all(&inside);
    let o = run(&["demo", "--dir", inside.to_str().unwrap()]);
    assert_eq!(code(&o), 0, "{}", all(&o));
    let report2: serde_json::Value =
        serde_json::from_slice(&fs::read(inside.join("demo-report.json")).unwrap()).unwrap();
    let _ = fs::remove_dir_all(&inside);
    assert_eq!(report2["dir"], "<demo-dir>");
}

#[test]
fn comparison_detects_changed_added_and_removed_committed_files() {
    let td = fresh_demo();
    let fresh = td.path().join("demo");
    let base = td.path().join("copy");
    copy_dir(&committed(), &base);

    // changed content
    let c = td.path().join("changed");
    copy_dir(&base, &c);
    let mut s = fs::read_to_string(c.join("good-brief.md")).unwrap();
    s.push_str("\nchanged\n");
    fs::write(c.join("good-brief.md"), s).unwrap();
    assert!(compare(&fresh, &c)
        .iter()
        .any(|d| d.contains("good-brief.md")));

    // changed guard-blocks content (not just timestamp)
    let c = td.path().join("changed-blocks");
    copy_dir(&base, &c);
    let s = fs::read_to_string(c.join("guard-blocks.jsonl")).unwrap();
    fs::write(c.join("guard-blocks.jsonl"), format!("{s}{s}")).unwrap();
    assert!(compare(&fresh, &c)
        .iter()
        .any(|d| d.contains("guard-blocks.jsonl")));

    // added file
    let c = td.path().join("added");
    copy_dir(&base, &c);
    fs::write(c.join("extra.txt"), "x").unwrap();
    assert!(compare(&fresh, &c).iter().any(|d| d.contains("extra.txt")));

    // removed file
    let c = td.path().join("removed");
    copy_dir(&base, &c);
    fs::remove_file(c.join("bad-brief.md")).unwrap();
    assert!(compare(&fresh, &c)
        .iter()
        .any(|d| d.contains("bad-brief.md")));

    // timestamp-only change is ignored
    let c = td.path().join("ts");
    copy_dir(&base, &c);
    let s = fs::read_to_string(c.join("drift.jsonl")).unwrap();
    let n = normalize(s.as_bytes());
    fs::write(
        c.join("drift.jsonl"),
        s.replace("\"ts\":\"", "\"ts\":\"1999-"),
    )
    .unwrap();
    assert_eq!(normalize(&fs::read(c.join("drift.jsonl")).unwrap()), n);
}
