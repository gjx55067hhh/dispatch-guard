# DispatchGuard — Requirements (定版前需求)

Source: sanitized handover pack `dispatch-guard.tar.gz`
(sha256 `9d1f581ceee3583f73dc05180c6c4caf059b8895814a48b1e20876dfc7361bdd`, 15 Python scripts + README).

## 1. Goal

A dispatch discipline layer for multi-agent orchestration: mechanical hard gates that run
before a task is dispatched, before a worker is spawned, and after the fact (audits).
It interoperates with Agent Ratchet through the shared JSONL dispatch ledger
(`dispatch-ledger.jsonl`, one row per dispatch id, A2A task states) and exposes the same
checks through a CLI, a PreToolUse-style hook entry, and an MCP stdio server.

Production grade = a stranger installs one static binary, runs `dispatch-guard demo`,
and every gate behaves deterministically with documented exit codes.

## 2. Functional requirements (ported behaviour)

| ID | Source script | Requirement |
|----|---------------|-------------|
| F1 | dispatch_preflight.py | 12 structural checks on a task book: gate record (OK/FAIL summary, skill+§+CORE, past tense, within first 2000 chars), four elements (目标/结束/产出/边界), 汇报纪律 section, staged-report water level, 附件, channel double-layer (通道纪律 + Computer Use), 4 channel items, login-state concreteness, chunk return + account pinning, stop/replace process audit, absolute-promise veto, site recipe section. `--only-check N` replay for 1/9/10/11/12. |
| F2 | dispatch_gate.py | Hard gate before dispatch: file exists/non-empty (>=200 chars), no `（填写）` placeholders, gate record carries OK:/FAIL:, attachment paths exist, content checks (goal/end/output/boundary shell detection, self-declared unreadiness), handoff contract, stage-file path, 10-minute report clause, deploy/merge authorization quote, plus F3, pack gate and in-process preflight. |
| F3 | brief_content_gate.py | Content gate: verifiable goal/end, no unmeasured vague words, evidence path, known-pitfall entry; semantic aspects reported as UNCHECKABLE. |
| F4 | pack_gate.py | Auto-pack gate: domain keywords / declared kind => `## 自动装包` section must carry each domain skill and acceptance criteria; meta kinds (research/audit/teaching) do not trigger construction packs; pack section itself excluded from keyword scan. Pack table configurable. |
| F5 | proactive_pool_check.py + pool_manifest_gate.py | Pool manifest gate: every configured pool reports busy+task or idle+reason; open items assigned or blocked; assignments carry pool+model; code items all on subagent while the code pool is idle => FAIL unless measured free memory < 3 GB; "无适配活" must be explained per open item. `init` writes a skeleton. |
| F6 | pool_manifest_audit.py | Audit manifests on disk: missing/stale (>48h), retired pools, contradiction (assigned to idle pool), fake busy, placeholder model, duplicate items, template idle reasons (WARN). |
| F7 | spawn_precheck.py | Pre-spawn check: id in ledger and open, gate_output OK, pool+model filled, independent audit not on subagent, first line carries id, cited brief matches ledger brief/amendments, brief file exists. |
| F8 | spawn_audit.py | Post-hoc reconciliation of spawn export vs ledger: bare spawns (no id / unknown id / brief mismatch) FAIL; browser/follow-up/no-session buckets WARN, FAIL with `--strict`; unreferenced ledger rows WARN. |
| F9 | closure_ledger_check.py | Closure ledger: open/done/overdue counts, exit 0 all closed, 1 open, 2 overdue, 3 file error. |
| F10 | acceptance_gate.py | Acceptance report: verdict line + token form, total reconciliation, duplicate registrations in verdict set, per-item enumeration, count≠completion evidence. |
| F11 | liveness_check.py | Liveness by output mtime/size (+optional pid info) and report-text last step-evidence time mode. |
| F12 | compliance_audit.py | Cite rate and full-gate rate per session, first/follow split. |
| F13 | drift_register_gate.py | Two-end drift register: add/check-fix/close(with evidence)/list. |
| F14 | README (interface) | Read Agent Ratchet ledger rows (snapshot JSONL keyed by id, merged) and event-style JSONL (`event`: open/bind/report/close). Never rewrite Ratchet's ledger. |
| F15 | README (interface) | Hook entry: stdin JSON `{tool_name, tool_input}`; spawn-like tools must pass F7, otherwise exit 2 and record the block in `guard-blocks.jsonl`. MCP stdio JSON-RPC 2.0 server exposing every gate as a tool. |
| F16 | new | `watch` daemon/loop: periodic liveness + water-level check of open ledger rows, JSONL status output. |
| F17 | new | `demo`: zero-secret local demo generating fixtures in a temp dir and running all gates. |

## 3. Non-functional requirements

- N1 Single static binary, no runtime dependencies; Rust (default per brief; fits CLI + daemon + MCP stdio).
- N2 Deterministic exit codes: 0 pass, 2 gate fail, 1 usage/IO error (closure keeps 0/1/2/3).
- N3 `--json` machine-readable output on gates.
- N4 Corrupt ledger/export lines are reported, never silently skipped into a green result.
- N5 Configuration file (TOML) for pools, code pool, retired pools, skill names, pack table.
- N6 Desensitized: no personal names, internal agent/model nicknames tied to the operator, company names, internal hosts, home paths.
- N7 Tests: unit + integration + adversarial; coverage >= 80% lines.
- N8 Not published anywhere until independent audit passes.

## 4. Deliberate deviations from the source (documented)

- `recipe_gate` is imported by `dispatch_gate.py` but is **not included** in the handover pack; the verbatim recipe-library check is therefore not ported. Preflight check 12 (site recipe section) is ported.
- Default pool names are generic (`subagent`, `remote`, `worktree`, `api`, `browser`), aligned with Agent Ratchet's `VALID_POOLS`. The source's internal pool nicknames are accepted as configurable aliases only if the operator configures them.
- Ledger loading merges rows by id (last non-null field wins) in both spawn audit and precheck; the source merged only in precheck.
- Drift `close` refuses unknown or already-closed items (source appended blindly).
