# DispatchGuard

<p align="center"><img src="assets/banner.png" alt="DispatchGuard banner" width="100%"></p>

**Dispatch discipline gates for multi-agent orchestration.** DispatchGuard checks a task book
*before* it is dispatched, checks a worker *before* it is spawned, and reconciles the ledger
*after* the fact — mechanically, with deterministic exit codes, from one static binary.

It interoperates with [Agent Ratchet](https://github.com/gjx55067hhh/agent-ratchet) through the
shared JSONL dispatch ledger (`open` / `bind` / `report` / `amend` / `close` events and snapshot
rows with A2A task states), and exposes every gate through three entry points: a **CLI**, a
**PreToolUse-style hook**, and an **MCP stdio server**.

## Why

Multi-agent runs fail in predictable ways: a task book with no end condition, no evidence
path, a placeholder left in, a worker spawned without a gated dispatch id, a pool marked idle
while work is open, a closure item that quietly ages past its deadline. DispatchGuard turns
those into checks that either pass or block, and records why.

## Install

Requires Rust 1.85 or newer.

```bash
cargo install --path .          # from a checkout
# or
cargo build --release && ./target/release/dispatch-guard --version
```

(Not yet published to crates.io.)

## Quick start: zero-secret demo

```bash
dispatch-guard demo --dir ./demo-out
```

The demo writes synthetic fixtures locally (no network, no credentials) and runs every gate on
a green and a red case. Expected output ends with:

```
DEMO OK 26/26 cases as expected — report ./demo-out/demo-report.json
```

## Gates

| Command | What it checks |
|---|---|
| `preflight <taskbook>` | 12 structural checks: gate record, four elements (goal / end / output / boundary), report discipline and water level, attachments, channel rules, login-state concreteness, chunk return, stop/replace audit, absolute-promise veto, site recipe section. `--only-check N` replays one check. |
| `gate <taskbook>` | Dispatch hard gate: file present and substantive, no placeholders, gate record, attachments exist, content checks, handoff contract, stage file, 10-minute report clause, deploy/merge authorization quote, plus the content gate, pack gate and preflight. |
| `brief-content <taskbook>` | Mechanical content gate: verifiable goal and end, evidence path, known-pitfall entry. Semantic aspects are reported as UNCHECKABLE, never guessed. |
| `pack check \| render \| self-test` | Domain work must carry its skill pack and acceptance criteria in an auto-pack section. |
| `pool check \| init \| audit \| self-test` | Pool manifest: every pool busy-with-task or idle-with-reason, open items assigned or blocked, code work not piled on the subagent pool while the code pool idles (unless measured memory is low); audit finds stale, missing, contradictory or fake-busy manifests. |
| `spawn-precheck` | Before spawn: dispatch id exists and is open, gate output OK, pool and model filled, independent audit not on the subagent pool, cited brief matches the ledger. |
| `spawn-audit` | After the fact: bare spawns (no id, unknown id, brief mismatch) fail; ambiguous buckets warn, or fail with `--strict`. |
| `closure <ledger.md>` | Open / done / overdue counts. Exit 0 closed, 1 open, 2 overdue, 3 file error. |
| `acceptance <report>` | Acceptance report: verdict line, total reconciliation, duplicates counted once, per-item enumeration. |
| `liveness` | Output freshness by mtime/size, or last step-evidence time in a report. |
| `compliance` | Cite rate and full-gate rate per session. |
| `drift add \| check-fix \| close \| list` | Two-end drift register. |
| `ledger inspect` | Read and fold the Agent Ratchet dispatch ledger. |
| `watch` | Periodically report open dispatches that went silent past the water-level interval. |
| `hook` | PreToolUse-style hook (stdin JSON). |
| `mcp` | MCP stdio server. |

### Exit codes

| Code | Meaning |
|---|---|
| 0 | pass |
| 2 | gate fail |
| 1 | usage or I/O error |

`closure` keeps its source semantics: 0 all closed, 1 open, 2 overdue, 3 file error.
`hook`: 0 allow, 2 block.

Most gates accept `--json` for machine-readable output. Global `--config <file>` (TOML) sets
pools, the code pool, retired pools, skill names and the pack table. Environment:
`DISPATCH_GUARD_CONFIG`, `DISPATCH_GUARD_LEDGER`, `DISPATCH_GUARD_STATE_DIR`.

## Hook

The hook reads one JSON object from stdin, in the PreToolUse shape:

```json
{"tool_name": "spawn_subagent", "tool_input": {"prompt": "dsp-aaaaaaaa implement feature X"}}
```

Spawn-like tools must carry a valid dispatch authorization in one of two forms:

1. An open, gated dispatch id matching `dsp-[0-9a-f]{8}` on the first line of the prompt
   (or a `dispatch_id` field), that passes spawn precheck; or
2. A single-use Agent Ratchet `dispatch_token` (`dg_tok_…`) verified against the shared
   state-dir secret (`DISPATCH_GATEWAY_SECRET` or `.dispatch-secret`) and ledger, then
   spawn-prechecked for the bound task id.

A spawn that satisfies only one of these protocols may not satisfy the other; DispatchGuard
accepts **either** when verification succeeds, without weakening the requirement that a
spawn carry valid authorization. Tool-name matching is case-insensitive and recognizes
camelCase / PascalCase / kebab-case (e.g. `SpawnSubagent`). Non-object JSON, missing
`tool_name`, and malformed JSON all fail closed (exit 2). Otherwise the hook exits 2 and
appends the block to `guard-blocks.jsonl`. Non-spawn tools are allowed.

## Workbench

```bash
dispatch-guard serve --bind 127.0.0.1 --port 8787
```

Opens a loopback-only, offline, zero-secret workbench for preflight/gate checks, ledger
and watermark inspection, hook block / gate-decision review, and pool status. Non-loopback
binds are refused. Requests whose `Host` header is missing or is not `127.0.0.1`, `localhost`
or `[::1]` (optional port, case-insensitive) get **403**, which blocks DNS rebinding. Every
`POST` (including `/api/shutdown`) must carry the header `X-Dispatch-Guard: 1`; if it also
carries an `Origin`, that origin must be an `http://` loopback origin, and a
`Sec-Fetch-Site` other than `same-origin`/`none` is refused (403). A cross-site form or
simple request cannot set a custom header, so a web page cannot stop or drive the workbench.
The UI sends the header itself. Stop the server normally with:

```bash
curl -X POST -H 'X-Dispatch-Guard: 1' http://127.0.0.1:8787/api/shutdown
```

or by stopping the process.

## MCP server

```bash
dispatch-guard mcp --ledger ./dispatch-ledger.jsonl
```

JSON-RPC 2.0 over stdio, protocol version `2024-11-05`. Tools:

`guard_preflight`, `guard_dispatch_gate`, `guard_brief_content`, `guard_pack`,
`guard_pool_check`, `guard_pool_audit`, `guard_spawn_precheck`, `guard_spawn_audit`,
`guard_closure`, `guard_acceptance`, `guard_liveness`, `guard_compliance`, `guard_ledger_status`.

A gate FAIL is a valid tool result (`isError: false`) carrying `{ok, exit_code, findings}`.
Tool execution errors set `isError: true`. Unknown tool: `-32602`. Unknown method: `-32601`.
Parse error: `-32700`.

Example client config:

```json
{"mcpServers": {"dispatch-guard": {"command": "dispatch-guard", "args": ["mcp"]}}}
```

## Ledger compatibility

- Snapshot rows: one row per dispatch id with `id`, `status`, `pool`, `model`, `gate_output`,
  `taskbook`, `amendments`, `a2a.state`, `last_report_at` and related fields.
- Event rows: `{"event": "open" | "bind" | "report" | "amend" | "close", "id": ...}`, folded by id.
- Malformed lines are counted and reported; they never turn a result green.
- DispatchGuard never rewrites the ledger it reads.

## Configuration

```toml
pools = ["subagent", "remote", "worktree", "api", "browser", "peer"]
code_pool = "remote"
retired_pools = ["legacy-a"]
manifest_max_age_h = 48
skills_dir = "skills"
```

## Differences from the Python source

- Water-level check reads the `## 汇报纪律` section itself. The source searched the whole book,
  so the gate-record summary line `汇报纪律（含水位）` could satisfy it even when the section was empty.
- Attachment existence is checked inside the `## 附件` section for the same reason.
- Drift `close` refuses unknown or already-closed items.
- Absolute paths under common roots also count as evidence paths, in addition to `~/` and `<HOME>/`.
- `recipe_gate`, imported by the source dispatch gate, was **not included** in the source
  package, so the verbatim recipe-library check is not ported. Preflight check 12 (site recipe
  section) is ported.
- Default pool names are generic and configurable.

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo llvm-cov --summary-only
python3 tools/differential.py    # optional: compares exit codes with the Python reference
```

See `docs/REQUIREMENTS.md`, `docs/RELEASE_SPEC.md` and `FINAL_RELEASE_SPEC.md`.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
