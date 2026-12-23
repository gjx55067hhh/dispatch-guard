#!/usr/bin/env python3
"""Differential parity check: Python reference scripts vs the Rust dispatch-guard binary.

Generates deterministic mutations of seed task books / manifests / reports and compares
exit codes. The reference dispatch_gate.py imports recipe_gate, which is NOT in the
handover pack; a no-op stub is injected ONLY into a scratch copy of the reference so it
can run. Output: evidence/differential.json + summary on stdout.
"""
import json, os, random, shutil, subprocess, sys, tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
# Reference scripts: first CLI argument, else $DISPATCH_GUARD_REF_SRC, else the
# extracted handover pack next to this repository (../handover/extracted/...).
REF = Path(
    sys.argv[1]
    if len(sys.argv) > 1
    else os.environ.get(
        "DISPATCH_GUARD_REF_SRC",
        ROOT.parent / "handover" / "extracted" / "dispatch-guard" / "src",
    )
)
RUST = ROOT / "target" / "release" / "dispatch-guard"
rng = random.Random(20261223)

GOOD = (ROOT / "tests/fixtures/good-brief.md").read_text()
CHANNEL = """
需要浏览器操作。

## 通道纪律
只用指定浏览器操作；登录态保护：不破坏登录会话与 cookie；遇验证码试一次即停回报；找不到目标先核查再下结论。
不许退出登录、不许清除 cookie、不许切换账号。
Computer Use 要点已附。

## 站点配方
无在册站点配方。停表分类：可关弹窗先按配方处置，关不掉才按登录墙停手回报。
"""
SECTIONS = ["目标", "结束", "产出", "边界", "汇报纪律", "附件", "推演单", "过门记录"]
INJECT = ["（填写）", "细节待补", "本单誓死完成。", "结果百分百成功。", "若超限停生成。", "换工人。",
          "逐块生成视频片段。", "去拿骨骼图，取图即可。", "完成后部署到生产环境。", "memory 续记 chunk06 片段。",
          "规则讨论「誓死完成」一词。", "尽量优化一下", "做好就行", " ", "🙂 emoji"]

def mutate(text):
    t = text
    for _ in range(rng.randint(1, 3)):
        op = rng.choice(["drop_section", "inject", "replace_tilde", "truncate", "crlf", "rename"])
        if op == "drop_section":
            s = rng.choice(SECTIONS)
            t = t.replace("## " + s, "## " + s + "x", 1)
        elif op == "inject":
            t = t + "\n" + rng.choice(INJECT) + "\n"
        elif op == "replace_tilde":
            t = t.replace("~/", "", rng.randint(1, 3))
        elif op == "truncate":
            lines = t.splitlines()
            if len(lines) > 4:
                del lines[rng.randrange(len(lines))]
            t = "\n".join(lines) + "\n"
        elif op == "crlf":
            t = t.replace("\n", "\r\n")
        elif op == "rename":
            t = t.replace("阶段文件", "进度档案", 1)
    return t

def run(cmd, env=None):
    try:
        return subprocess.run(cmd, capture_output=True, text=True, timeout=30, env=env).returncode
    except Exception:
        return -1

def main():
    scratch = Path(tempfile.mkdtemp(prefix="dg-diff-"))
    ref = scratch / "ref"
    shutil.copytree(REF, ref)
    (ref / "recipe_gate.py").write_text("def check(text):\n    return []\n")
    home = scratch / "home"
    (home / "work/parser").mkdir(parents=True)
    (home / "work/parser/input.csv").write_text("a,b\n")
    env = dict(os.environ, HOME=str(home))
    results = {}

    def record(name, py, rs, detail):
        r = results.setdefault(name, {"cases": 0, "agree": 0, "disagree": []})
        r["cases"] += 1
        if py == rs:
            r["agree"] += 1
        else:
            r["disagree"].append({"python": py, "rust": rs, **detail})

    seeds = [GOOD, GOOD + CHANNEL]
    books = []
    for i in range(400):
        b = mutate(rng.choice(seeds))
        if rng.random() < 0.15:
            b = rng.choice(seeds)
        p = home / f"case{i}-brief.md"
        p.write_text(b)
        books.append(p)
    for p in books:
        ch = rng.choice([None, "browser", "none"])
        extra_py = ["--channel", ch] if ch else []
        extra_rs = ["--channel", ch] if ch else []
        record("preflight", run([sys.executable, str(ref / "dispatch_preflight.py"), str(p)] + extra_py, env),
               run([str(RUST), "preflight", str(p)] + extra_rs, env), {"file": p.name, "channel": ch})
        record("dispatch_gate", run([sys.executable, str(ref / "dispatch_gate.py"), str(p)] + extra_py, env),
               run([str(RUST), "gate", str(p)] + extra_rs, env), {"file": p.name, "channel": ch})
        record("brief_content", run([sys.executable, str(ref / "brief_content_gate.py"), str(p)], env),
               run([str(RUST), "brief-content", str(p)], env), {"file": p.name})
        record("pack", run([sys.executable, str(ref / "pack_gate.py"), str(p)], env),
               run([str(RUST), "pack", "check", str(p)], env), {"file": p.name})

    # acceptance reports
    base = (ROOT / "src/demo.rs").read_text()
    reports = [
        "总数对账：声明总数 3 件，实际清单独立去重 2 件。\nEXP-07 缺失，清单中无此文件。\nBK-02.zip 重复登记，按一件计。\n产物 3602747B，ffprobe 实测通过，组装完成。\n不合格项：EXP-07, BK-02.zip\n裁决：不合格，差异 2 条\n",
        "总数 2 件，实际清单 2 件，一致。\n不合格项：无\n",
        "计划已定版落盘。\n总数 3，实际清单 2。\n不合格项：总数\n",
    ]
    toks = ["EXP-07", "BK-02.zip", "总数", "总数不符", "old-release.pkg", "SYN-21哈希", "T-05"]
    for i in range(300):
        t = rng.choice(reports)
        for _ in range(rng.randint(0, 3)):
            op = rng.random()
            if op < 0.3:
                t = t.replace("差异 2 条", f"差异 {rng.randint(0, 3)} 条")
            elif op < 0.6:
                t = t.replace("不合格项：EXP-07, BK-02.zip", "不合格项：" + "、".join(rng.sample(toks, rng.randint(1, 3))))
            elif op < 0.8:
                t = rng.choice(["通过率 90% 与明细不符。\n", "汇总数字对不上。\n", "FR-04.png 在清单中重复登记。\n", "生成成功，首帧目视正常，460 帧。\n", "已交付，产物 99KB，抽帧核过，但待终审。\n"]) + t
            else:
                lines = t.rstrip("\n").split("\n")
                rng.shuffle(lines)
                t = "\n".join(lines) + "\n"
        p = scratch / f"acc{i}.md"
        p.write_text(t)
        record("acceptance", run([sys.executable, str(ref / "acceptance_gate.py"), str(p)]),
               run([str(RUST), "acceptance", str(p)]), {"file": p.name})

    # closure ledgers
    for i in range(150):
        lines = []
        for _ in range(rng.randint(0, 5)):
            mark = rng.choice([" ", "x", "X"])
            due = f"（判时:{rng.randint(0, 23):02d}:{rng.randint(0, 59):02d}）" if rng.random() < 0.6 else ""
            lines.append(f"- [{mark}] 事项{rng.randint(1, 99)}{due}")
        p = scratch / f"clo{i}.md"
        p.write_text("\n".join(lines) + "\n")
        now = f"{rng.randint(0, 23):02d}:{rng.randint(0, 59):02d}"
        record("closure", run([sys.executable, str(ref / "closure_ledger_check.py"), str(p), "--now", now]),
               run([str(RUST), "closure", str(p), "--now", now]), {"file": p.name})

    # liveness report-text mode
    for i in range(150):
        parts = []
        for _ in range(rng.randint(0, 4)):
            parts.append(f"{rng.randint(20, 23)}:{rng.randint(0, 59):02d} " + rng.choice(["产物 10 字节", "无产物", "日志正常", "在代码工作区", "未见日志", "接触表已出"]))
        p = scratch / f"rep{i}.txt"
        p.write_text("。".join(parts))
        now = f"2026-12-07 23:{rng.randint(0, 59):02d}"
        record("liveness_report", run([sys.executable, str(ref / "liveness_check.py"), "--report-text-file", str(p), "--now", now]),
               run([str(RUST), "liveness", "--report-text-file", str(p), "--now", now]), {"file": p.name})

    # pool manifests (reference uses internal pool nicknames; map them to generic names for Rust)
    sys.path.insert(0, str(REF))
    import proactive_pool_check  # reference pool list, read at runtime
    ref_pools = list(proactive_pool_check.POOLS)
    generic = ["subagent", "remote", "worktree", "api", "browser"]
    mapping = dict(zip(ref_pools, generic))
    items_pool = ["前端施工", "时序错位修复", "外部审计复跑", "资料调研", "后端接口"]
    for i in range(300):
        items = rng.sample(items_pool, rng.randint(0, 3))
        m = {"open_items": items, "assignments": {}, "blocked": {}, "pools": {}}
        for it in items:
            if rng.random() < 0.1:
                continue
            if rng.random() < 0.15:
                m["assignments"][it] = rng.choice(ref_pools)
            else:
                m["assignments"][it] = {"pool": rng.choice(ref_pools + ["retired-x"]), "model": rng.choice(["m1", "", "todo"]), "kind": rng.choice(["code", "audit", "research"])}
        for pl in ref_pools:
            if rng.random() < 0.1:
                continue
            if rng.random() < 0.5:
                m["pools"][pl] = {"state": "busy", "task": rng.choice(["施工", ""])}
            else:
                m["pools"][pl] = {"state": rng.choice(["idle", "idle", "weird"]), "idle_reason": rng.choice(["", "无适配活", "等边界", "内存红线: 实测空闲2.1GB", "实测空闲4GB"]),
                                  "idle_detail": {it: "无通道" for it in items} if rng.random() < 0.5 else {}}
        if rng.random() < 0.1:
            m["pools"]["retired-x"] = {"state": "idle", "idle_reason": "x"}
        p = scratch / f"pool-manifest-{i}.json"
        p.write_text(json.dumps(m, ensure_ascii=False))
        def remap(o):
            if isinstance(o, dict):
                return {mapping.get(k, k): remap(v) for k, v in o.items()}
            if isinstance(o, list):
                return [remap(v) for v in o]
            if isinstance(o, str):
                return mapping.get(o, o)
            return o
        rm = remap(m)
        q = scratch / f"rust-pool-manifest-{i}.json"
        q.write_text(json.dumps(rm, ensure_ascii=False))
        record("pool_check", run([sys.executable, str(ref / "pool_manifest_gate.py"), "check", str(p)]),
               run([str(RUST), "pool", "check", str(q)]), {"file": p.name})

    summary = {k: {"cases": v["cases"], "agree": v["agree"], "agreement": round(v["agree"] / v["cases"], 4),
                   "disagree_count": len(v["disagree"]), "disagreements": v["disagree"][:40]} for k, v in results.items()}
    out = {"note": "Random mutations (seed 20261223) of seed fixtures; agreement = same exit code. Inputs are synthetic, not field data.",
           "reference": "handover Python scripts (recipe_gate stubbed as no-op because it is absent from the pack)",
           "results": summary}
    (ROOT / "evidence").mkdir(exist_ok=True)
    (ROOT / "evidence" / "differential.json").write_text(json.dumps(out, ensure_ascii=False, indent=1))
    for k, v in summary.items():
        print(f"{k:<18} cases={v['cases']:<4} agree={v['agree']:<4} ({v['agreement']*100:.1f}%) disagree={v['disagree_count']}")
    if os.environ.get("KEEP"):
        print("scratch", scratch)
    else:
        shutil.rmtree(scratch)

if __name__ == "__main__":
    main()
