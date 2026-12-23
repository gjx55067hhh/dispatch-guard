//! dispatch-guard command line.

use clap::{Parser, Subcommand};
use dispatch_guard::config::Config;
use dispatch_guard::Verdict;
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "dispatch-guard",
    version,
    about = "Dispatch discipline gates for multi-agent orchestration"
)]
struct Cli {
    /// TOML configuration file (pools, skill names, packs)
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Task-book structural preflight
    Preflight {
        taskbook: PathBuf,
        #[arg(long)]
        channel: Option<String>,
        #[arg(long)]
        only_check: Option<u32>,
        #[arg(long)]
        json: bool,
    },
    /// Dispatch hard gate (preconditions + content + packs + preflight)
    Gate {
        taskbook: PathBuf,
        #[arg(long)]
        channel: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Mechanical content gate; pass `self-test` as the task book to run built-in cases
    BriefContent {
        taskbook: String,
        #[arg(long)]
        json: bool,
    },
    /// Auto-pack gate
    #[command(subcommand)]
    Pack(PackCmd),
    /// Pool manifest gate and audit
    #[command(subcommand)]
    Pool(PoolCmd),
    /// Pre-spawn check against the dispatch ledger
    SpawnPrecheck {
        #[arg(long)]
        id: String,
        #[arg(long, default_value = "")]
        message: String,
        #[arg(long)]
        message_file: Option<PathBuf>,
        #[arg(long)]
        ledger: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Post-hoc bare-spawn audit; pass `self-test` via --export self-test
    SpawnAudit {
        /// Pass `self-test` to run the built-in self-test
        mode: Option<String>,
        #[arg(long)]
        export: Option<PathBuf>,
        #[arg(long)]
        ledger: Option<PathBuf>,
        #[arg(long)]
        strict: bool,
        #[arg(long)]
        json: bool,
        /// Run the built-in self-test
        #[arg(long)]
        self_test: bool,
    },
    /// Closure ledger check (exit 0 closed, 1 open, 2 overdue, 3 error)
    Closure {
        ledger: PathBuf,
        #[arg(long)]
        now: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Acceptance report hard check
    Acceptance {
        report: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Liveness by output freshness or report step evidence
    Liveness {
        #[arg(long, default_value_t = 120.0)]
        max_age: f64,
        #[arg(long)]
        pid: Option<u32>,
        #[arg(long)]
        report_text_file: Option<PathBuf>,
        #[arg(long)]
        now: Option<String>,
        #[arg(long, default_value_t = 15.0)]
        evidence_threshold_minutes: f64,
        #[arg(long)]
        json: bool,
        paths: Vec<PathBuf>,
    },
    /// Dispatch compliance audit over an export JSON
    Compliance {
        #[arg(long)]
        export: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Two-end drift register
    Drift {
        #[arg(long)]
        register: Option<PathBuf>,
        #[command(subcommand)]
        cmd: DriftCmd,
    },
    /// Inspect the Agent Ratchet dispatch ledger
    #[command(subcommand)]
    Ledger(LedgerCmd),
    /// PreToolUse-style hook: reads one JSON payload from stdin
    Hook {
        #[arg(long)]
        ledger: Option<PathBuf>,
        #[arg(long)]
        state_dir: Option<PathBuf>,
    },
    /// MCP stdio server (JSON-RPC 2.0)
    Mcp {
        #[arg(long)]
        ledger: Option<PathBuf>,
        #[arg(long)]
        state_dir: Option<PathBuf>,
    },
    /// Watch open dispatches for silence (water level)
    Watch {
        #[arg(long)]
        ledger: Option<PathBuf>,
        #[arg(long, default_value_t = 60)]
        interval: u64,
        #[arg(long)]
        once: bool,
        #[arg(long, default_value_t = 10.0)]
        max_silence_min: f64,
        #[arg(long)]
        stage_dir: Option<PathBuf>,
        #[arg(long)]
        now: Option<String>,
        #[arg(long)]
        json: bool,
        /// Stop after N iterations (loop mode)
        #[arg(long)]
        max_iterations: Option<u64>,
    },
    /// Zero-secret local demo
    Demo {
        #[arg(long)]
        dir: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Local interactive workbench (loopback-only HTTP)
    Serve {
        #[arg(long, default_value = "127.0.0.1")]
        bind: String,
        #[arg(long, default_value_t = 8787)]
        port: u16,
        #[arg(long)]
        ledger: Option<PathBuf>,
        #[arg(long)]
        state_dir: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum PackCmd {
    Check {
        taskbook: PathBuf,
        #[arg(long)]
        json: bool,
    },
    Render {
        #[arg(long)]
        kind: String,
        #[arg(long, default_value = "")]
        needs: String,
        #[arg(long, default_value = "")]
        pool: String,
    },
    SelfTest,
}

#[derive(Subcommand)]
enum PoolCmd {
    Check {
        manifest: PathBuf,
        #[arg(long)]
        json: bool,
    },
    Init {
        path: PathBuf,
        #[arg(long, default_value = "")]
        items: String,
    },
    Audit {
        #[arg(long, default_value = "")]
        dirs: String,
        #[arg(long)]
        max_age_h: Option<f64>,
        #[arg(long)]
        json: bool,
    },
    SelfTest,
}

#[derive(Subcommand)]
enum DriftCmd {
    Add {
        #[arg(long)]
        item: String,
        #[arg(long, default_value = "")]
        fix_end: String,
        #[arg(long, default_value = "")]
        sync_end: String,
        #[arg(long, default_value = "")]
        note: String,
    },
    CheckFix {
        #[arg(long)]
        end: String,
        #[arg(long)]
        item: String,
    },
    Close {
        #[arg(long)]
        item: String,
        #[arg(long, default_value = "")]
        evidence: String,
    },
    List {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum LedgerCmd {
    Inspect {
        #[arg(long)]
        ledger: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
}

fn state_dir(explicit: Option<PathBuf>) -> PathBuf {
    explicit
        .or_else(|| std::env::var_os("DISPATCH_GUARD_STATE_DIR").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(".dispatch-guard"))
}

fn ledger_path(explicit: Option<PathBuf>, sd: &Path) -> PathBuf {
    explicit
        .or_else(|| std::env::var_os("DISPATCH_GUARD_LEDGER").map(PathBuf::from))
        .unwrap_or_else(|| sd.join("dispatch-ledger.jsonl"))
}

fn print_verdict(v: &Verdict, json_out: bool, ok_msg: &str, fail_msg: &str) -> i32 {
    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(
                &json!({"ok": v.ok, "findings": v.findings, "notes": v.notes})
            )
            .unwrap()
        );
    } else if v.ok {
        println!("{ok_msg}");
        for n in v.notes.iter().filter(|n| !n.starts_with("站点配方库")) {
            println!("  {n}");
        }
    } else {
        println!("{fail_msg}");
        for f in &v.findings {
            println!("  - {f}");
        }
    }
    if v.ok {
        0
    } else {
        2
    }
}

fn read_taskbook(p: &Path) -> Result<String, i32> {
    if !p.is_file() {
        eprintln!("FAIL: 任务书不存在 {}", p.display());
        return Err(if p.exists() { 1 } else { 2 });
    }
    dispatch_guard::text::read_text(p).map_err(|e| {
        eprintln!("{e}");
        1
    })
}

fn read_json(p: &Path) -> Result<Value, String> {
    let t = std::fs::read_to_string(p).map_err(|e| format!("读取失败 {}: {e}", p.display()))?;
    serde_json::from_str(&t).map_err(|e| format!("JSON 解析失败 {}: {e}", p.display()))
}

fn run(cli: Cli) -> i32 {
    let cfg = match Config::resolve(cli.config.as_deref()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    match cli.cmd {
        Cmd::Preflight {
            taskbook,
            channel,
            only_check,
            json,
        } => {
            if !taskbook.is_file() {
                eprintln!("FAIL: 任务书不存在或不是文件: {}", taskbook.display());
                return 1;
            }
            let text = match dispatch_guard::text::read_text(&taskbook) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("{e}");
                    return 1;
                }
            };
            let v = match only_check {
                Some(n) => match dispatch_guard::preflight::preflight_only(&text, n, &cfg) {
                    Ok(v) => v,
                    Err(e) => {
                        eprintln!("用法错误: {e}");
                        return 1;
                    }
                },
                None => dispatch_guard::preflight::preflight(&text, channel.as_deref(), &cfg),
            };
            let sd = state_dir(None);
            let _ = dispatch_guard::decisions::record(
                &sd,
                "preflight",
                v.ok,
                &v.findings,
                serde_json::json!({"taskbook": taskbook.display().to_string()}),
            );
            print_verdict(
                &v,
                json,
                "OK: 任务书过门记录/四要素/汇报纪律（含水位）/附件/通道纪律齐全",
                "FAIL: 任务书缺项，禁止派工:",
            )
        }
        Cmd::Gate {
            taskbook,
            channel,
            json,
        } => {
            let opts = dispatch_guard::gate::GateOptions { channel };
            let sd = state_dir(None);
            match dispatch_guard::gate::dispatch_gate_outcome(&taskbook, &opts, &cfg) {
                dispatch_guard::gate::GateOutcome::Verdict(v) => {
                    let _ = dispatch_guard::decisions::record(
                        &sd,
                        "gate",
                        v.ok,
                        &v.findings,
                        serde_json::json!({"taskbook": taskbook.display().to_string()}),
                    );
                    print_verdict(
                        &v,
                        json,
                        "OK: 派工硬检通过（任务书存在、附件齐、preflight OK）",
                        "FAIL: 派工硬检未过，禁止派工:",
                    )
                }
                dispatch_guard::gate::GateOutcome::IoError(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }
        Cmd::BriefContent { taskbook, json } => {
            if taskbook == "self-test" {
                let (ok, log) = dispatch_guard::brief::self_test();
                for l in log {
                    println!("{l}");
                }
                println!(
                    "UNCHECKABLE(查不了标注): {}",
                    dispatch_guard::brief::UNCHECKABLE.join("；")
                );
                return if ok { 0 } else { 2 };
            }
            let text = match read_taskbook(Path::new(&taskbook)) {
                Ok(t) => t,
                Err(c) => return c,
            };
            let mut v = Verdict::from_findings(dispatch_guard::brief::brief_content(&text));
            v.notes = vec![];
            if json {
                println!("{}", serde_json::to_string_pretty(&json!({"ok": v.ok, "missing": v.findings, "uncheckable": dispatch_guard::brief::UNCHECKABLE})).unwrap());
                return if v.ok { 0 } else { 2 };
            }
            let c = print_verdict(
                &v,
                false,
                &format!("OK: 任务书内容门机械面通过: {taskbook}"),
                "FAIL: 任务书内容门未过:",
            );
            println!(
                "UNCHECKABLE(查不了标注): {}",
                dispatch_guard::brief::UNCHECKABLE.join("；")
            );
            c
        }
        Cmd::Pack(pc) => match pc {
            PackCmd::Check { taskbook, json } => {
                let text = match read_taskbook(&taskbook) {
                    Ok(t) => t,
                    Err(c) => return c,
                };
                print_verdict(
                    &Verdict::from_findings(dispatch_guard::pack::pack_check(&text, &cfg)),
                    json,
                    "OK: 自动装包齐全",
                    "FAIL: 自动装包不齐:",
                )
            }
            PackCmd::Render { kind, needs, pool } => {
                let needs: Vec<String> = needs
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                print!(
                    "{}",
                    dispatch_guard::pack::render_pack(&kind, &needs, &pool, &cfg)
                );
                0
            }
            PackCmd::SelfTest => {
                let (ok, fails) = dispatch_guard::pack::self_test(&cfg);
                if ok {
                    println!("SELF-TEST OK: 全装包放行/漏装标本咬住/无域不误拦/元任务不误拦");
                    0
                } else {
                    println!("SELF-TEST FAIL:");
                    for f in fails {
                        println!("  - {f}");
                    }
                    2
                }
            }
        },
        Cmd::Pool(pc) => match pc {
            PoolCmd::Check { manifest, json } => {
                let m = match read_json(&manifest) {
                    Ok(m) => m,
                    Err(e) => {
                        eprintln!("{e}");
                        return 1;
                    }
                };
                let v = Verdict::from_findings(dispatch_guard::pool::pool_check(&m, &cfg));
                let n = m
                    .get("open_items")
                    .and_then(|a| a.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                print_verdict(
                    &v,
                    json,
                    &format!("PASS 池 manifest 齐 open_items={n}"),
                    "FAIL 池 manifest 不合格，当轮补派/补理由重跑:",
                )
            }
            PoolCmd::Init { path, items } => {
                let items: Vec<String> = items
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                let m = dispatch_guard::pool::manifest_init(&items, &cfg);
                if let Err(e) = std::fs::write(&path, serde_json::to_string_pretty(&m).unwrap()) {
                    eprintln!("写入失败: {e}");
                    return 1;
                }
                println!("manifest 骨架已生成 {}：assignments 逐项填 pool+model+kind，pools 填水位后跑 pool check", path.display());
                0
            }
            PoolCmd::Audit {
                dirs,
                max_age_h,
                json,
            } => {
                let dirs: Vec<PathBuf> = if dirs.trim().is_empty() {
                    vec![PathBuf::from("pool-manifests")]
                } else {
                    dirs.split(',')
                        .filter(|d| !d.is_empty())
                        .map(PathBuf::from)
                        .collect()
                };
                let age = max_age_h.unwrap_or(cfg.manifest_max_age_h);
                let r = dispatch_guard::pool::audit_dirs_cfg(
                    &dirs,
                    age,
                    dispatch_guard::timeutil::unix_now(),
                    &cfg,
                );
                if json {
                    println!("{}", serde_json::to_string_pretty(&r).unwrap());
                } else {
                    println!(
                        "池 manifest 审计: 实物 {} 份 最新={} 年龄={}",
                        r.manifests_found,
                        r.latest.clone().unwrap_or_else(|| "-".into()),
                        r.latest_age_h
                            .map(|a| format!("{a}h"))
                            .unwrap_or_else(|| "-".into())
                    );
                    for f in &r.fails {
                        println!("  FAIL {f}");
                    }
                    for w in &r.warns {
                        println!("  WARN {w}");
                    }
                    println!(
                        "POOL-MANIFEST-AUDIT {}",
                        if r.fails.is_empty() {
                            "OK".to_string()
                        } else {
                            format!("FAIL {}", r.fails.len())
                        }
                    );
                }
                if r.fails.is_empty() {
                    0
                } else {
                    2
                }
            }
            PoolCmd::SelfTest => {
                let (ok, log) = dispatch_guard::pool::self_test(&cfg);
                for l in log {
                    println!("  {l}");
                }
                println!("self-test {}", if ok { "PASS" } else { "FAIL" });
                if ok {
                    0
                } else {
                    2
                }
            }
        },
        Cmd::SpawnPrecheck {
            id,
            message,
            message_file,
            ledger,
            json,
        } => {
            let msg = match message_file {
                Some(p) => match dispatch_guard::text::read_text(&p) {
                    Ok(t) => t,
                    Err(e) => {
                        eprintln!("{e}");
                        return 1;
                    }
                },
                None => message,
            };
            let sd = state_dir(None);
            let lp = ledger_path(ledger, &sd);
            let l = match dispatch_guard::ledger::Ledger::load(&lp) {
                Ok(l) => l,
                Err(e) => {
                    eprintln!("{e}");
                    return 1;
                }
            };
            let mut errs = dispatch_guard::spawn::spawn_precheck(&id, &msg, &l);
            if !l.exists {
                errs.insert(0, format!("台账不存在: {}", lp.display()));
            }
            print_verdict(
                &Verdict::from_findings(errs),
                json,
                &format!(
                    "PASS spawn 事前硬检查 {id}（开单/gate/pool-model/首行id/引书/任务书实存全过）"
                ),
                "FAIL spawn 事前硬检查不通过，不许 spawn:",
            )
        }
        Cmd::SpawnAudit {
            mode,
            export,
            ledger,
            strict,
            json,
            self_test,
        } => {
            if self_test
                || mode.as_deref() == Some("self-test")
                || export.as_deref() == Some(Path::new("self-test"))
            {
                let (ok, log) = dispatch_guard::spawn::self_test();
                for l in log {
                    println!("  {l}");
                }
                println!("SELF-TEST {}", if ok { "OK" } else { "FAIL" });
                return if ok { 0 } else { 2 };
            }
            let sd = state_dir(None);
            let ep = export.unwrap_or_else(|| sd.join("spawn-export.json"));
            if !ep.is_file() {
                eprintln!(
                    "FAIL: 导出文件不存在: {}（裸派面未审，不假绿）",
                    ep.display()
                );
                return 2;
            }
            let data = match read_json(&ep) {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("FAIL: 导出文件结构不对: {e}");
                    return 2;
                }
            };
            let Some(spawns) = data.get("spawns").and_then(|s| s.as_array()).cloned() else {
                eprintln!("FAIL: 导出文件结构不对: 缺 spawns 数组");
                return 2;
            };
            let lp = ledger_path(ledger, &sd);
            let l = match dispatch_guard::ledger::Ledger::load(&lp) {
                Ok(l) => l,
                Err(e) => {
                    eprintln!("{e}");
                    return 1;
                }
            };
            let mut r = dispatch_guard::spawn::spawn_audit(&spawns, &l, strict);
            for (n, e) in &l.malformed {
                r.fails.push(format!("台账损坏 line {n}: {e}"));
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&json!({"window": data.get("window"), "spawns": spawns.len(), "ledger": l.rows.len(),
                    "fails": r.fails, "warns": r.warns, "unreferenced_ledger": r.unreferenced})).unwrap());
            } else {
                println!(
                    "对账: spawn 记录 {} 台账 {} 单 窗口={}",
                    spawns.len(),
                    l.rows.len(),
                    data.get("window").cloned().unwrap_or(Value::Null)
                );
                for f in &r.fails {
                    println!("  FAIL {f}");
                }
                println!("  WARN {}（--strict 全判 FAIL）", r.warns.len());
                for w in r.warns.iter().take(20) {
                    println!("  WARN {w}");
                }
                println!(
                    "  台账单窗口内无 spawn 引用 {}（疑未真派/引用未带 id，WARN）",
                    r.unreferenced.len()
                );
                println!(
                    "SPAWN-AUDIT {}",
                    if r.fails.is_empty() {
                        "OK 无裸派".to_string()
                    } else {
                        format!("FAIL 裸派{}", r.fails.len())
                    }
                );
            }
            if r.fails.is_empty() {
                0
            } else {
                2
            }
        }
        Cmd::Closure { ledger, now, json } => {
            let now = match now {
                Some(s) => match dispatch_guard::timeutil::parse_hm(&s) {
                    Some(t) => t,
                    None => {
                        eprintln!("ERROR --now 须为 HH:MM，实得 {s:?}");
                        return 3;
                    }
                },
                None => dispatch_guard::timeutil::now_local().hm(),
            };
            let text = match std::fs::read_to_string(&ledger) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("ERROR cannot read {}: {e}", ledger.display());
                    return 3;
                }
            };
            let r = dispatch_guard::closure::closure_check(&text, now);
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({"exit_code": r.exit_code(), "result": r}))
                        .unwrap()
                );
            } else {
                println!("open={} done={} overdue={}", r.open, r.done, r.overdue);
                for i in &r.open_items {
                    println!("OPEN {i}");
                }
                for i in &r.overdue_items {
                    println!("OVERDUE {i}");
                }
                if r.open == 0 {
                    println!("ALL_CLOSED");
                }
            }
            r.exit_code()
        }
        Cmd::Acceptance { report, json } => {
            let text = match dispatch_guard::text::read_text(&report) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("{e}");
                    return 1;
                }
            };
            let r = dispatch_guard::acceptance::acceptance(&text);
            if json {
                println!("{}", serde_json::to_string_pretty(&json!({"ok": r.ok(), "failures": r.failures.iter().map(|(i, m)| json!({"rule": i, "message": m})).collect::<Vec<_>>(), "passed": r.oks})).unwrap());
            } else if !r.ok() {
                for (i, m) in &r.failures {
                    println!("FAIL {i}: {m}");
                }
                println!("裁决: 不合格，共 {} 项校验不过", r.failures.len());
            } else {
                for o in &r.oks {
                    println!("OK {o}");
                }
                println!("裁决: 合格，五项全过");
            }
            if r.ok() {
                0
            } else {
                2
            }
        }
        Cmd::Liveness {
            max_age,
            pid,
            report_text_file,
            now,
            evidence_threshold_minutes,
            json,
            paths,
        } => {
            if let Some(rf) = report_text_file {
                let Some(now_s) = now else {
                    eprintln!("用法错误: --report-text-file 须配 --now \"YYYY-MM-DD HH:MM\"");
                    return 1;
                };
                let Some(now_dt) = dispatch_guard::timeutil::parse_minute(&now_s) else {
                    eprintln!("用法错误: --now 须为 YYYY-MM-DD HH:MM，实得 {now_s:?}");
                    return 1;
                };
                let report = match dispatch_guard::text::read_text(&rf) {
                    Ok(t) => t,
                    Err(e) => {
                        eprintln!("{e}");
                        return 1;
                    }
                };
                let r = dispatch_guard::liveness::step_evidence_check(
                    &report,
                    now_dt,
                    evidence_threshold_minutes,
                );
                if json {
                    println!("{}", serde_json::to_string_pretty(&r).unwrap());
                } else {
                    println!("{}", r.message);
                }
                return if r.ok { 0 } else { 2 };
            }
            if paths.is_empty() {
                eprintln!("用法错误: 须给产物路径，或用 --report-text-file 新模式");
                return 1;
            }
            let dead = dispatch_guard::liveness::liveness_paths(&paths, max_age, pid);
            if let Some(p) = pid {
                if !dispatch_guard::liveness::pid_alive(p) {
                    println!("注: pid {p} 已退出");
                }
            }
            if json {
                println!("{}", json!({"ok": dead.is_empty(), "findings": dead}));
            } else if dead.is_empty() {
                println!("OK: 全部产物在窗口内有更新且非空");
            } else {
                println!("DEAD/STALE: 判活不过:");
                for d in &dead {
                    println!("  - {d}");
                }
            }
            if dead.is_empty() {
                0
            } else {
                2
            }
        }
        Cmd::Compliance { export, json } => {
            if !export.is_file() {
                eprintln!("FAIL: 导出文件不存在: {}", export.display());
                return 2;
            }
            let data = match read_json(&export) {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("FAIL: 导出文件结构不对: {e}");
                    return 2;
                }
            };
            let out = match dispatch_guard::compliance::compliance(&data) {
                Ok(o) => o,
                Err(e) => {
                    eprintln!("FAIL: {e}");
                    return 2;
                }
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&out).unwrap());
            } else {
                println!("窗口: {}", out["window"]);
                println!(
                    "{:<40} {:<7} {:>5} {:>5} {:>5} {:>7} {:>7}",
                    "会话", "类", "派工", "引书", "全门", "引书率", "全门率"
                );
                if let Some(g) = out["groups"].as_object() {
                    for (k, v) in g {
                        let (sess, kind) = k.rsplit_once('|').unwrap_or((k, ""));
                        let f = |x: &Value| {
                            if x.is_null() {
                                "-".to_string()
                            } else {
                                x.to_string()
                            }
                        };
                        println!(
                            "{:<40} {:<7} {:>5} {:>5} {:>5} {:>7} {:>7}",
                            sess,
                            kind,
                            v["n"],
                            v["cites"],
                            v["full"],
                            f(&v["cite_rate"]),
                            f(&v["full_gate_rate"])
                        );
                    }
                }
                println!("注: {}", out["note"].as_str().unwrap_or(""));
            }
            0
        }
        Cmd::Drift { register, cmd } => {
            let rp = register.unwrap_or_else(|| state_dir(None).join("drift-register.jsonl"));
            let mut d = match dispatch_guard::drift::DriftRegister::load(&rp) {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("{e}");
                    return 1;
                }
            };
            if !d.malformed.is_empty() {
                eprintln!("WARN 登记册含 {} 行损坏记录", d.malformed.len());
            }
            match cmd {
                DriftCmd::Add {
                    item,
                    fix_end,
                    sync_end,
                    note,
                } => match d.add(&item, &fix_end, &sync_end, &note) {
                    Ok(true) => {
                        println!("已登记漂移 {item} {fix_end}->{sync_end} 待同步");
                        0
                    }
                    Ok(false) => {
                        println!("已登记 open {item}");
                        0
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        2
                    }
                },
                DriftCmd::CheckFix { end, item } => {
                    let (ok, msg) = d.check_fix(&end, &item);
                    println!("{msg}");
                    if ok {
                        0
                    } else {
                        2
                    }
                }
                DriftCmd::Close { item, evidence } => match d.close(&item, &evidence) {
                    Ok(()) => {
                        println!("已销项 {item}");
                        0
                    }
                    Err(e) => {
                        println!("{e}");
                        2
                    }
                },
                DriftCmd::List { json } => {
                    let open = d.open_items();
                    if json {
                        println!("{}", serde_json::to_string_pretty(&json!({"open": open.len(), "items": open.iter().map(|i| json!({"item": i.item, "fix_end": i.fix_end, "sync_end": i.sync_end, "note": i.note})).collect::<Vec<_>>()})).unwrap());
                    } else {
                        println!("双端漂移 open={}", open.len());
                        for i in open {
                            println!("- {} {}->{} {}", i.item, i.fix_end, i.sync_end, i.note);
                        }
                    }
                    0
                }
            }
        }
        Cmd::Ledger(LedgerCmd::Inspect { ledger, json }) => {
            let sd = state_dir(None);
            let lp = ledger_path(ledger, &sd);
            let l = match dispatch_guard::ledger::Ledger::load(&lp) {
                Ok(l) => l,
                Err(e) => {
                    eprintln!("{e}");
                    return 1;
                }
            };
            if !l.exists {
                eprintln!("FAIL: 台账不存在: {}", lp.display());
                return 2;
            }
            let open = l.open_rows().len();
            let closed = l
                .rows
                .values()
                .filter(|r| r.get("status").and_then(|s| s.as_str()) == Some("closed"))
                .count();
            if json {
                println!("{}", serde_json::to_string_pretty(&json!({"ledger": lp.display().to_string(), "rows": l.rows.len(), "open": open, "closed": closed,
                    "malformed": l.malformed.iter().map(|(n, e)| json!({"line": n, "error": e})).collect::<Vec<_>>(),
                    "ids": l.rows.keys().collect::<Vec<_>>()})).unwrap());
            } else {
                println!(
                    "ledger {} rows={} open={} closed={} malformed={}",
                    lp.display(),
                    l.rows.len(),
                    open,
                    closed,
                    l.malformed.len()
                );
                for (n, e) in &l.malformed {
                    println!("  MALFORMED line {n}: {e}");
                }
            }
            if l.malformed.is_empty() {
                0
            } else {
                2
            }
        }
        Cmd::Hook {
            ledger,
            state_dir: sd,
        } => {
            let sd = state_dir(sd);
            let lp = ledger_path(ledger, &sd);
            let mut raw = String::new();
            if std::io::stdin().read_to_string(&mut raw).is_err() {
                raw = String::new();
            }
            let (code, decision) = dispatch_guard::hook::evaluate(&raw, &lp, &sd, &cfg);
            println!("{}", serde_json::to_string_pretty(&decision).unwrap());
            code
        }
        Cmd::Mcp {
            ledger,
            state_dir: sd,
        } => {
            let sd = state_dir(sd);
            let lp = ledger_path(ledger, &sd);
            let ctx = dispatch_guard::mcp::McpContext {
                cfg,
                ledger: lp,
                state_dir: sd,
            };
            let stdin = std::io::stdin();
            match dispatch_guard::mcp::serve(&ctx, stdin.lock(), std::io::stdout()) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("mcp io error: {e}");
                    1
                }
            }
        }
        Cmd::Watch {
            ledger,
            interval,
            once,
            max_silence_min,
            stage_dir,
            now,
            json,
            max_iterations,
        } => {
            let sd = state_dir(None);
            let lp = ledger_path(ledger, &sd);
            let fixed_now = match now {
                Some(s) => match dispatch_guard::timeutil::parse_minute(&s) {
                    Some(m) => Some(m),
                    None => {
                        eprintln!("用法错误: --now 须为 YYYY-MM-DD HH:MM");
                        return 1;
                    }
                },
                None => None,
            };
            let mut iter = 0u64;
            loop {
                let t = fixed_now.unwrap_or_else(dispatch_guard::timeutil::now_local);
                let (code, v) = match dispatch_guard::watch::check(
                    &lp,
                    t,
                    max_silence_min,
                    stage_dir.as_deref(),
                ) {
                    Ok(x) => x,
                    Err(e) => {
                        eprintln!("FAIL: {e}");
                        return 2;
                    }
                };
                if json {
                    println!("{}", serde_json::to_string(&v).unwrap());
                } else {
                    println!(
                        "watch {} open={} silent={}",
                        v["at"].as_str().unwrap_or(""),
                        v["open"],
                        v["silent"].as_array().map(|a| a.len()).unwrap_or(0)
                    );
                    if let Some(s) = v["silent"].as_array() {
                        for x in s {
                            println!(
                                "  SILENT {} gap={} limit={}",
                                x["id"].as_str().unwrap_or(""),
                                x["gap_minutes"],
                                x["limit_minutes"]
                            );
                        }
                    }
                }
                iter += 1;
                if once || max_iterations.map(|m| iter >= m).unwrap_or(false) {
                    return code;
                }
                std::thread::sleep(std::time::Duration::from_secs(interval.max(1)));
            }
        }
        Cmd::Demo { dir, json } => {
            let d = dir.unwrap_or_else(|| std::env::temp_dir().join("dispatch-guard-demo"));
            match dispatch_guard::demo::run(&d, &cfg) {
                Ok((ok, out)) => {
                    if json {
                        println!("{}", serde_json::to_string_pretty(&out).unwrap());
                    } else {
                        println!("dispatch-guard demo — fixtures in {}", d.display());
                        for c in out["cases"].as_array().unwrap() {
                            println!(
                                "  {} {:<58} expected={} actual={}",
                                if c["as_expected"] == true {
                                    "OK  "
                                } else {
                                    "MISS"
                                },
                                c["case"].as_str().unwrap_or(""),
                                c["expected"].as_str().unwrap_or(""),
                                c["actual"].as_str().unwrap_or("")
                            );
                        }
                        println!(
                            "{} {}/{} cases as expected — report {}",
                            if ok { "DEMO OK" } else { "DEMO FAIL" },
                            out["as_expected"],
                            out["total"],
                            d.join("demo-report.json").display()
                        );
                    }
                    if ok {
                        0
                    } else {
                        2
                    }
                }
                Err(e) => {
                    eprintln!("demo 失败: {e}");
                    1
                }
            }
        }
        Cmd::Serve {
            bind,
            port,
            ledger,
            state_dir: sd,
        } => {
            let sd = state_dir(sd);
            let lp = ledger_path(ledger, &sd);
            let ctx = dispatch_guard::workbench::WorkbenchCtx {
                cfg,
                ledger: lp,
                state_dir: sd,
            };
            match dispatch_guard::workbench::serve(&bind, port, ctx) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            }
        }
    }
}

fn main() -> ExitCode {
    // "dispatch-guard help --help" / "help -h": print top-level help, exit 0.
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 3 && args[1] == "help" && (args[2] == "--help" || args[2] == "-h") {
        use clap::CommandFactory;
        let _ = Cli::command().print_help();
        println!();
        return ExitCode::SUCCESS;
    }
    let cli = match Cli::try_parse() {
        Ok(c) => c,
        Err(e) => {
            let code = if e.use_stderr() { 1 } else { 0 };
            let _ = e.print();
            return ExitCode::from(code);
        }
    };
    ExitCode::from(run(cli) as u8)
}
