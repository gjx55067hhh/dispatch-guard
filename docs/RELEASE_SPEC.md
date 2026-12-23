# DispatchGuard — Release Spec (定版文件, written before implementation)

## Deliverable
`dispatch-guard` 0.1.0, Rust 2021, MSRV 1.85, license MIT OR Apache-2.0.
One binary `dispatch-guard` with subcommands:

```
preflight <taskbook> [--channel C] [--only-check N] [--json]
gate <taskbook> [--channel C] [--json]            # dispatch hard gate (F2)
brief-content <taskbook> [--json] | brief-content self-test
pack check <taskbook> | pack render --kind K [--needs a,b] [--pool P] | pack self-test
pool check <manifest> | pool init <path> --items a,b | pool audit [--dirs d1,d2] [--max-age-h 48] [--json] | pool self-test
spawn-precheck --id ID (--message M | --message-file F) [--ledger L] [--json]
spawn-audit [--export E] [--ledger L] [--strict] [--json] | spawn-audit self-test
closure <ledger.md> [--now HH:MM] [--json]
acceptance <report>
liveness [--max-age 120] [--pid PID] PATH... | liveness --report-text-file F --now "YYYY-MM-DD HH:MM" [--evidence-threshold-minutes 15]
compliance --export E [--json]
drift [--register R] add|check-fix|close|list ...
ledger inspect [--ledger L] [--json]               # Ratchet ledger reader (F14)
hook [--ledger L] [--state-dir D]                  # stdin PreToolUse JSON (F15)
mcp [--ledger L] [--state-dir D]                   # MCP stdio server (F15)
watch [--ledger L] [--interval S] [--once] [--max-silence-min 10] [--json]
demo [--dir D]
```

Global: `--config FILE` (TOML). Env: `DISPATCH_GUARD_CONFIG`, `DISPATCH_GUARD_LEDGER`, `DISPATCH_GUARD_STATE_DIR`.

## Exit codes
0 pass · 2 gate fail · 1 usage/IO. closure: 0 all closed · 1 open · 2 overdue · 3 file error.
hook: 0 allow · 2 block.

## MCP tools
`guard_preflight`, `guard_dispatch_gate`, `guard_brief_content`, `guard_pack`, `guard_pool_check`,
`guard_pool_audit`, `guard_spawn_precheck`, `guard_spawn_audit`, `guard_closure`, `guard_acceptance`,
`guard_liveness`, `guard_compliance`, `guard_ledger_status`.
Protocol: JSON-RPC 2.0, MCP protocolVersion `2024-11-05`, methods `initialize`, `ping`,
`tools/list`, `tools/call`, notifications ignored. Tool results carry `structuredContent`-equivalent
JSON text `{ok, exit_code, findings[], ...}` and `isError=false` for gate failures (a FAIL verdict is a
valid result, not a protocol error); unknown tool => JSON-RPC error -32602.

## Ledger compatibility (Agent Ratchet)
- Snapshot rows: `{id, title, taskbook, pool, model, kind, needs, gate_output, status, worker_id, a2a{state,...}, opened_at, last_report_at, reports[], amendments[], closed_at}`.
- Event rows: `{event: open|bind|report|close|amend, id, ...}`; folded into rows.
- Malformed lines: counted and reported as findings; ledger commands exit 2 if any malformed line exists.

## Quality gates for release candidate
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` all green.
- Line coverage >= 80% (cargo-llvm-cov).
- Red-before-green recorded in `evidence/`.
- Desensitization scan zero hits.
- Local only; no publish.
