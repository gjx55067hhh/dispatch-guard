#![allow(dead_code)]
use std::path::PathBuf;
use std::process::{Command, Output};

pub fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_dispatch-guard"))
}

pub fn run(args: &[&str]) -> Output {
    bin().args(args).output().expect("run binary")
}

pub fn code(o: &Output) -> i32 {
    o.status.code().unwrap_or(-1)
}

pub fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

pub fn all(o: &Output) -> String {
    format!("{}{}", stdout(o), String::from_utf8_lossy(&o.stderr))
}

pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// A fully compliant non-channel task book (built for tests, not copied from the source).
pub const GOOD: &str = "# 任务书：解析器修复\n\n## 过门记录\n已读 worker-dispatch §三 CORE 全文；已运行 preflight，输出摘要：\nOK: 任务书过门记录/四要素/汇报纪律（含水位）/附件/通道纪律齐全\n\n## 目标\n修复 ~/work/parser/parse.py 的「空行解析」bug，并补回归测试\n\n## 结束\n回归测试通过、红例被抓，报告落盘 ~/work/parser/report.md 并回报\n\n## 产出\n脚本 ~/work/parser/parse.py 与报告 ~/work/parser/report.md\n\n## 边界\n只改 parse.py 与其测试，不动其他模块\n\n## 汇报纪律\n阶段文件 ~/work/parser/stage.md，每10分钟写入水位；交接只交终局：结论/证据指针/缺口；工具大输出落文件留指针，回报只留摘要行\n\n## 附件\n- ~/work/parser/input.csv\n\n## 推演单\n- 必错排查：空行与注释行混淆、编码异常、未备份直接改文件，逐项红例验证\n";
