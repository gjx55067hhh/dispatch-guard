# DispatchGuard 0.1.0 — FINAL RELEASE SPEC (local release candidate)

Status: local audit-fix candidate after BLOCKED verdict on 37e43f4. **Not published** to GitHub, crates.io or PyPI.

## 1. What this is

A Rust 2021 crate producing one binary, `dispatch-guard`, that ports the dispatch discipline
layer from the handover pack `dispatch-guard.tar.gz`
(sha256 `9d1f581ceee3583f73dc05180c6c4caf059b8895814a48b1e20876dfc7361bdd`).

Language choice: Rust. The brief asks for a Rust daemon/CLI by default, and the job is a
single distributable binary with deterministic exit codes, a long-running `watch` loop, a
stdin hook and an MCP stdio server. No reason was found to prefer another language.

Toolchain used: rustc 1.85.1, cargo 1.85.1. MSRV declared: 1.85. License: MIT OR Apache-2.0
(`LICENSE-MIT`, `LICENSE-APACHE`).

## 2. Process record

1. Requirements: `docs/REQUIREMENTS.md` (F1–F17, N1–N8), written after reading every file in the pack.
2. Release spec before code: `docs/RELEASE_SPEC.md`.
3. Red before green: `evidence/red-01-tests-before-implementation.log`. The test suites failed to
   compile because the modules did not exist yet.
4. Implementation, then unit/integration/adversarial tests, then fixes found by tests
   (UTF-8 slicing panics on multibyte text, directory passed as task book, liveness mtime tie,
   demo with a relative `--dir`).
5. Quality gates recorded in `evidence/quality-gates.log`.
6. Independent audit of `37e43f4` returned **BLOCKED** (7 must-fix items). Red-phase regression tests committed as `1438301` (`evidence/audit-fix-red-run.log`: 10 failed / 4 passed). Green-phase fixes follow in the next commit; green run in `evidence/audit-fix-green-run.log`.

## 3. Implemented surface

CLI subcommands: `preflight`, `gate`, `brief-content`, `pack`, `pool`, `spawn-precheck`,
`spawn-audit`, `closure`, `acceptance`, `liveness`, `compliance`, `drift`, `ledger inspect`,
`hook`, `mcp`, `watch`, `demo`, `serve`. Global `--config`; env `DISPATCH_GUARD_CONFIG`,
`DISPATCH_GUARD_LEDGER`, `DISPATCH_GUARD_STATE_DIR`.

- Hook: PreToolUse-shaped stdin JSON `{tool_name, tool_input}`. Spawn authorization is either
  an open gated `dsp-[0-9a-f]{8}` id (spawn precheck) **or** a verified Agent Ratchet
  `dispatch_token` (`dg_tok_…`) against the shared state-dir secret; otherwise exit 2 and
  append to `guard-blocks.jsonl` (atomic locked write). Tool-name matching is case-insensitive
  and camelCase-aware. Non-object JSON, missing tool name, and malformed JSON fail closed.
- Workbench: `dispatch-guard serve` binds loopback only; offline embedded UI for gates, ledger,
  watermark, hook blocks, gate decisions, and pool status.
- Gate decisions: each CLI/workbench preflight and gate evaluation appends to
  `gate-decisions.jsonl` under the state dir (same locked JSONL writer).
- MCP: JSON-RPC 2.0 over stdio, protocol `2024-11-05`, 13 tools (`guard_*`). Gate FAIL is a valid
  result (`isError: false`); execution errors set `isError: true`.
- Ledger: reads Agent Ratchet snapshot rows and event rows (`open`/`bind`/`report`/`amend`/`close`),
  folds by id, reports malformed lines, never rewrites the ledger.
- `watch`: periodic silence check of open ledger rows, `--once` or loop.

## 4. Observed results

### 4a. Pre-fix measurement (`37e43f4`, before the independent audit; measured on this box, Linux x86_64, 2026-12-23 CST)

| Check | Result | Evidence |
|---|---|---|
| `cargo fmt --check` | exit 0 | `evidence/quality-gates.log` |
| `cargo clippy --all-targets -- -D warnings` | exit 0 | `evidence/quality-gates.log` |
| `cargo test` | exit 0; 100 passed, 0 failed (adversarial 7, audits 20, extra 7, gate 19, interfaces 6, ledger_spawn 7, pool 11, preflight 23; lib/bin unit tests 0) | `evidence/quality-gates.log` |
| Line coverage (cargo-llvm-cov 0.6.21) | 93.73% lines (4066 lines, 255 missed); 88.53% regions; 81.74% functions | `evidence/coverage-summary.txt` |
| Demo | `DEMO OK 26/26`, exit 0 | `evidence/demo/demo-report.json` |
| Differential vs Python reference, exit codes, seed 20261223 | preflight 398/400; dispatch_gate 400/400; brief_content 400/400; pack 400/400; acceptance 300/300; closure 150/150; liveness_report 150/150; pool_check 300/300 | `evidence/differential.log` (pre-fix run) |
| Latency, median ms, Rust vs Python reference | preflight 3.08 / 27.77; gate 10.91 / 65.45; brief-content 4.62 / 29.78; pack 2.44 / 22.63; pool 1.14 / 19.72; closure 1.67 / 17.40. MCP session of 3 requests (Rust only): 3.22 ms | `evidence/latency.json` |

### 4b. Current results (after audit fixes, coverage follow-up, workbench security follow-up, , demo consistency follow-up, and re-review fix)

| Check | Result | Evidence |
|---|---|---|
| `cargo fmt --check` | exit 0 | this run |
| `cargo clippy --all-targets --all-features -- -D warnings` | exit 0 | this run |
| `cargo test --locked` | exit 0; **146 passed, 0 failed** (139 before the re-review fix, plus 7 re-review regression tests). The same 146 pass inside the packaged crate; `cargo package --locked` verifies | `evidence/rereview-tests.log` |
| Line coverage (cargo-llvm-cov 0.6.21) | **94.09% lines (5077 lines, 300 missed)**; 89.13% regions; 82.50% functions. Previous follow-up recorded 94.07%; line coverage varies slightly between runs | `evidence/coverage-summary-rereview.txt` (previous: `evidence/coverage-summary-demo-consistency.txt`; pre-fix: `evidence/coverage-summary.txt`, 93.73%) |
| Differential vs Python reference, exit codes, seed 20261223 | preflight 398/400; dispatch_gate 400/400; brief_content 400/400; pack 400/400; acceptance 300/300; closure 150/150; liveness_report 150/150; **pool_check 298/300** | `evidence/differential.json`, `evidence/differential-audit-fix.log` |

Current pool_check disagreements: the two manifests omit `peer`, which became a required
default pool so that Agent Ratchet manifests (which include `peer`) audit cleanly. Rust exits 2,
the Python reference exits 0. The preflight 398/400 disagreements are the intentional
water-level tightening described in section 5.

Re-review fix: in a fresh directory without a ledger, `GET /api/watch` now returns 200
with `exists: false`, `missing: true` and an empty result, consistent with `/api/ledger`.
A ledger that exists but cannot be read still returns 500. A request with more than one
`Host` header returns 403 on every method, like a missing or non-loopback Host. Optional:
`dispatch-guard help --help` prints help and exits 0, and `GET /favicon.ico` returns 204.
Red phase: `56bf6cb` (`evidence/rereview-red.log`, 5 fail / 2 pass).

Demo consistency follow-up: `evidence/demo` was regenerated from a clean run of the current
binary into an empty directory. Before that it held four accumulated `guard-blocks.jsonl` lines
from earlier runs (two with the pre-token wording), a `dir` of `evidence/demo` that depended on
where the demo ran, and an old drift timestamp. `demo-report.json` now always records
`"dir": "<demo-dir>"`, and each demo run removes an earlier `guard-blocks.jsonl` in its output
directory, so rerunning into the same directory does not accumulate lines. `tests/demo_consistency.rs`
runs the demo into a temp dir and compares every file with `evidence/demo`, ignoring only the
`"at"` and `"ts"` timestamp values; it fails on changed, added or removed files. It was committed
first and failed (2 fail / 1 pass, `evidence/demo-consistency-red.log`, commit `f6c8a7f`); the
regeneration and the stable `dir` made it pass. A fresh `dispatch-guard demo --dir /tmp/...`
now matches `evidence/demo` exactly apart from timestamps.

The workbench hardening `9ff0e75` has no separate red-phase commit. Afterwards, without rewriting
history, the security tests were copied onto a detached worktree of `15f9a31`: they do not compile
there because `host_allowed`/`origin_allowed` do not exist yet. A black-box HTTP probe
(`tools/workbench_security_probe.py`) shows `15f9a31` answering `Host: evil.example` and a
missing Host with 200, and the cross-site and header-less shutdown requests with 200 while stopping
the server; the current binary returns 403 and stays up (`evidence/security-red-on-15f9a31.log`).

Workbench security follow-up: `src/workbench.rs` line coverage is 94.72%. Every request must
carry a `Host` of `127.0.0.1`, `localhost` or `[::1]` (optional port, case-insensitive);
missing or other hosts get 403. Every `POST`, including shutdown, must carry
`X-Dispatch-Guard: 1`; a present `Origin` must be an `http://` loopback origin whose host and port match the
request `Host` header; and
`Sec-Fetch-Site`, when present, must be `same-origin` or `none`. Otherwise 403, and a rejected
shutdown does not stop the server. The review reproduction (`POST /api/shutdown`,
`Content-Type: text/plain`, `Origin: http://evil.example`) now returns 403 and the server
keeps running; `Host: evil.example` returns 403.

Coverage follow-up notes: `src/workbench.rs` was 94.26% line (was 2.96%). The server
accepts `POST /api/shutdown` (now requiring the checks above) and then returns
normally, so spawned servers exit 0 and their coverage profile is written; tests no longer
SIGKILL them. Unreachable Ratchet branches left in `pool.rs` after the manifest fix
(the handover path never receives Ratchet entries because `pool_check` routes them to
`audit_ratchet_manifest`) were removed; handover-format behaviour is unchanged (all pool tests pass).

Latency notes: wall-clock process time including startup, 55 measured runs after 5 warm-ups,
synthetic demo fixtures. The Python dispatch gate cannot run as shipped because it imports
`recipe_gate`, which is absent from the pack; the latency harness stubs it as a no-op. For
`pool`, the Python reference exits 2 because the demo manifest uses the generic pool names,
so that pair compares a failing Python run with a passing Rust run. Latency is a local
micro-benchmark, not a field workload.

## 5. Synthetic vs observed

- All test fixtures, demo fixtures and differential inputs are **synthetic**, generated locally.
- No field data, production ledger or operator workload was available or used.
- The differential run compares against the handover Python scripts with `recipe_gate` stubbed
  as a no-op. It measures exit-code agreement on synthetic mutations only.
- The two preflight disagreements are intentional: Python exits 0, Rust exits 2, on mutated books
  whose report-discipline section body was deleted while the gate-record summary still contains
  the text `汇报纪律（含水位）`. Rust flags the missing water level.

## 6. Deliberate differences from the Python source

1. Water-level check reads the `## 汇报纪律` section itself (hardening described above).
2. Attachment existence is checked inside the `## 附件` section, for the same reason.
3. Drift `close` refuses unknown or already-closed items.
4. Absolute paths under common filesystem roots also count as evidence paths, in addition to `~/` and `<HOME>/`.
5. Ledger loading merges rows by id in both spawn audit and spawn precheck.
6. Default pool names are generic (`subagent`, `remote`, `worktree`, `api`, `browser`), aligned with
   Agent Ratchet pool names; pools, retired pools, skill names and pack table are configurable in TOML.
7. A directory passed as a task book is an I/O error (exit 1), not a gate failure.

## 7. Known gaps

- `recipe_gate` is imported by the source `dispatch_gate.py` but was not in the handover pack.
  The verbatim recipe-library check is therefore not ported. Preflight check 12 (site recipe
  section) is ported.
- Appends to `guard-blocks.jsonl`, `gate-decisions.jsonl` and the drift register build the
  record plus newline in one buffer and write it with a single `write_all` while holding an
  exclusive `flock` (`fs2`). (Pre-fix text said there was no lock; fixed in the audit-fix round.)
- No Windows or macOS run was performed locally; CI is configured for those platforms but has not run.
- `pool` audit keeps two closely related directory-audit paths (`audit_dirs`, `audit_dirs_cfg`).
- Not tested against a live Agent Ratchet installation; ledger compatibility is based on the
  Ratchet ledger format and its hook/MCP shapes.

## 8. Desensitization

Internal pool nicknames, retired-pool nicknames and the internal model-store wording from the
source were replaced with generic names or removed. The differential harness reads the
reference pool list from the reference module at runtime instead of spelling internal names.
Scan results are recorded in `evidence/desensitization-scan.txt`.

Path follow-up: committed files no longer contain the absolute build directory. The demo now
writes `~/...` paths and a relative `dir`; the differential and latency tools use a relative
default reference directory; evidence logs had the build prefix replaced with `.`. Earlier
commits still contain those absolute paths, and history was not rewritten. The `/workspace`
alternative inside the path-detection regexes in `src/brief.rs` and `src/gate.rs` is a pattern
for recognising evidence paths, not a local path.

## 9. Audit-fix boundaries (honest)
- Differential re-run after audit fixes (seed 20261223): preflight 398/400 (unchanged intentional
  tightening on empty `## 汇报纪律`); pool_check 298/300 — the two new disagrees are manifests that
  omit the newly required `peer` pool (added for Agent Ratchet compatibility). Other gates 100%.


- Watermark discipline is still enforced by text checks on `## 汇报纪律`; the Agent Ratchet ledger remains **read-only**.
- Hook blocks and gate decisions are both append-only JSONL; there is still no full “task gate stack ledger” beyond `gate-decisions.jsonl` + `guard-blocks.jsonl`.
- `小审计` does not appear in the source pack requirements and is **not** implemented.
- Pool latency vs Python is **not** a like-for-like speed comparison when the reference exits 2 (documented on the chart and in `evidence/latency.json`).
- Agent Ratchet public URL `https://github.com/gjx55067hhh/agent-ratchet` was verified reachable (`gh repo view`, public) and left unchanged.
- Desensitization scan re-run over worktree + full git history after this fix round; see `evidence/desensitization-scan.txt`.

## 10. Artifacts

- `README.md`, `README.zh-CN.md`
- `assets/banner.png`, `assets/social-preview.png`, `assets/latency-chart.png`,
  `assets/differential-chart.png`, `assets/coverage-chart.png` (rendered from `evidence/coverage-summary-audit-fix.txt`; charts rendered from the evidence files)
- `.github/workflows/ci.yml`
- `tools/differential.py`, `tools/latency.py`, `tools/make_visuals.py`
