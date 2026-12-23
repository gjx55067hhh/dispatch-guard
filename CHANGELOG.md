# Changelog

## 0.1.0 — re-review fix (unreleased)

- `/api/watch` returns 200 with a structured missing result when the ledger does not exist
  (fresh directory), consistent with `/api/ledger`; unreadable ledgers still return 500.
- Requests carrying more than one `Host` header are rejected with 403 on every method.
- `dispatch-guard help --help` (and `help -h`) prints help and exits 0.
- `GET /favicon.ico` returns 204.
- Red phase: `56bf6cb`. `cargo test --locked`: 146 passed.

## 0.1.0 — demo consistency follow-up (unreleased)

- `evidence/demo` regenerated from a clean fresh run of the current binary; accumulated
  `guard-blocks.jsonl` lines from earlier runs removed.
- `demo-report.json` records `"dir": "<demo-dir>"` regardless of the output location.
- Each demo run removes an earlier `guard-blocks.jsonl` in its output directory.
- Added `tests/demo_consistency.rs`: compares a fresh demo run with `evidence/demo`, ignoring
  only timestamps; fails on changed, added or removed files. Red phase: `f6c8a7f`.
- Recorded `evidence/security-red-on-15f9a31.log` showing the workbench security checks fail on `15f9a31`.
- `cargo test --locked`: 139 passed.

## 0.1.0 — workbench security and path follow-up (unreleased)

- `serve` rejects requests with a missing or non-loopback `Host` header with 403
  (allowed: `127.0.0.1`, `localhost`, `[::1]`, optional port, case-insensitive), closing DNS rebinding.
- Every `POST` route, including `/api/shutdown`, now requires `X-Dispatch-Guard: 1`, rejects a
  non-loopback or `null` `Origin`, and rejects `Sec-Fetch-Site` other than `same-origin`/`none`
  (403). Previously a cross-site `text/plain` POST with `Origin: http://evil.example` stopped the server.
  The embedded UI sends the header; tests stop the server with the header.
- `demo` writes `~/...` evidence paths (resolved against the demo directory during the run)
  and a repository-relative `dir` in `demo-report.json`, so generated files no longer embed the
  machine's absolute path. Committed demo outputs regenerated.
- `tools/differential.py` and `tools/latency.py` locate the Python reference via argument,
  `DISPATCH_GUARD_REF_SRC`, or `../handover/extracted/dispatch-guard/src` instead of a box path.
- Absolute build paths removed from committed evidence logs.
- `cargo test --locked`: 136 passed (3 new workbench security tests).

## 0.1.0 — local audit-fix candidate (unreleased)

### Fixed (independent audit of 37e43f4)

- Hook tool-name matching is case-insensitive and recognizes camelCase / PascalCase / kebab-case spawn names (e.g. `SpawnSubagent`).
- Hook fails closed on non-object JSON, missing `tool_name`/`name`, and malformed JSON.
- `guard-blocks.jsonl` and drift register appends use a single `write_all` of the record plus newline under an exclusive file lock (`fs2`), fixing cross-process corruption of ~10 KB concurrent writes.
- `pool audit` accepts Agent Ratchet 0.2.1 manifests (`total`/`open`/`closed` + `peer` pool) while keeping the handover `state: busy|idle` format.
- Hook accepts either a `dsp-[0-9a-f]{8}` id or a verified Agent Ratchet `dispatch_token` (`dg_tok_…`) against the shared state-dir secret.
- README hook examples use a real `dsp-xxxxxxxx` id; documented example is covered by a regression test.
- Added loopback-only offline workbench: `dispatch-guard serve`.
- Gate/preflight decisions are recorded to append-only `gate-decisions.jsonl` (same atomic locked write) and shown in the workbench.
- Replaced an internal quota-catalog display label with `额度登记` (FetchTree-aligned).
- CI main test job uses `--locked`.
- Latency chart marks the pool row as non-comparable (Python reference exit 2).

### Boundaries (honest)

- Watermark discipline remains a text check on `## 汇报纪律`; the ledger is read-only.
- `小审计` does not appear in the source pack and is not implemented.
- Token verification requires the shared Ratchet secret in the state dir (or `DISPATCH_GATEWAY_SECRET`).

## 0.1.0 — coverage follow-up (unreleased)

- Added in-process workbench tests (`tests/workbench.rs`) covering the page, every API
  endpoint, bad JSON, oversized body (413), unknown path, wrong method, HTML escaping and
  read-only ledger behaviour; added `tests/coverage_audit_fix.rs` for dispatch_token, hook
  token branches, Ratchet manifest validation errors and JSONL error paths.
- `serve` now stops gracefully on `POST /api/shutdown` (loopback only) and exits 0, so spawned
  servers write their coverage profile; tests no longer end them with SIGKILL.
- Removed unreachable Ratchet branches in `pool.rs` left after the manifest fix.
- Line coverage re-measured: 94.03% (`evidence/coverage-summary-audit-fix.txt`); `cargo test --locked` 133 passed.
- `FINAL_RELEASE_SPEC.md` section 4 now separates pre-fix measurements from current results
  (133 passed, pool_check 298/300, 94.03% coverage); section 7 corrected to state the file lock.
