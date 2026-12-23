# DispatchGuard

<p align="center"><img src="assets/banner.png" alt="DispatchGuard banner" width="100%"></p>

**面向多智能体编排的派工纪律门禁。** DispatchGuard 在任务书*派出之前*检查任务书，在工人*启动之前*检查启动请求，在事后*核对*台账。所有检查都是机械判定，退出码确定，只需要一个静态二进制文件。

它通过共享的 JSONL 派工台账（`open` / `bind` / `report` / `amend` / `close` 事件，以及带 A2A 任务状态的快照行）与 [Agent Ratchet](https://github.com/gjx55067hhh/agent-ratchet) 联动。每个门禁都可以通过三种入口使用：**命令行**、**PreToolUse 风格 Hook** 和 **MCP stdio 服务**。

## 为什么需要它

多智能体运行的失败方式往往很固定：任务书没有结束条件、没有证据落点、留着占位符；工人启动时没有带已过门的派工 id；还有活没派，池子却标成空闲；结项条目悄悄超过期限。DispatchGuard 把这些问题变成“通过或拦截”的检查，并记录原因。

## 安装

需要 Rust 1.85 或更高版本。

```bash
cargo install --path .          # 在源码目录中
# 或者
cargo build --release && ./target/release/dispatch-guard --version
```

（尚未发布到 crates.io。）

## 快速开始：零密钥本地演示

```bash
dispatch-guard demo --dir ./demo-out
```

演示会在本地生成合成样例（不联网、不需要凭据），并对每个门禁各跑一个通过样例和一个失败样例。输出最后一行应为：

```
DEMO OK 26/26 cases as expected — report ./demo-out/demo-report.json
```

## 门禁一览

| 命令 | 检查内容 |
|---|---|
| `preflight <taskbook>` | 12 项结构检查：过门记录、四要素（目标/结束/产出/边界）、汇报纪律与水位、附件、通道纪律、登录态具体性、分块回传、停/换流程审计、绝对承诺否决、站点配方节。`--only-check N` 可单独复跑某一项。 |
| `gate <taskbook>` | 派工硬门：文件存在且有实质内容、无占位符、过门记录、附件存在、内容检查、交接契约、阶段文件、10 分钟汇报条款、部署/合并授权引文，并叠加内容门、装包门和 preflight。 |
| `brief-content <taskbook>` | 机械内容门：目标与结束可验证、有证据落点、有必错排查条目。语义层面的内容标为 UNCHECKABLE，不做猜测。 |
| `pack check \| render \| self-test` | 领域工作必须在自动装包节中带上对应技能包和验收标准。 |
| `pool check \| init \| audit \| self-test` | 池清单：每个池要么忙且写明任务，要么闲且写明原因；未结事项必须已分配或已阻塞；代码池空闲时代码活不能全部堆在 subagent 池（实测内存不足时除外）。审计会找出过期、缺失、矛盾或假忙的清单。 |
| `spawn-precheck` | 启动前检查：派工 id 存在且未关闭、过门输出为 OK、池和模型已填、独立审计不放在 subagent 池、引用的任务书与台账一致。 |
| `spawn-audit` | 事后核对：裸启动（无 id、未知 id、任务书不一致）判失败；难以判定的类别给警告，加 `--strict` 时判失败。 |
| `closure <ledger.md>` | 统计未结、已完成、逾期数量。退出码 0 全部关闭，1 有未结，2 有逾期，3 文件错误。 |
| `acceptance <report>` | 验收报告：裁决行、总数对账、重复登记只计一次、逐项列举。 |
| `liveness` | 按输出文件的修改时间和大小判断存活，或按报告中最后一条步骤证据的时间判断。 |
| `compliance` | 按会话统计引用率和完整过门率。 |
| `drift add \| check-fix \| close \| list` | 两端漂移登记。 |
| `ledger inspect` | 读取并合并 Agent Ratchet 派工台账。 |
| `watch` | 定期报告超过水位间隔仍无汇报的未结派工。 |
| `hook` | PreToolUse 风格 Hook（从标准输入读取 JSON）。 |
| `mcp` | MCP stdio 服务。 |

### 退出码

| 退出码 | 含义 |
|---|---|
| 0 | 通过 |
| 2 | 门禁失败 |
| 1 | 用法或 I/O 错误 |

`closure` 沿用源实现的语义：0 全部关闭，1 有未结，2 有逾期，3 文件错误。
`hook`：0 放行，2 拦截。

大多数门禁支持 `--json` 输出机器可读结果。全局参数 `--config <file>`（TOML）可配置池名、代码池、已退役池、技能名和装包表。环境变量：`DISPATCH_GUARD_CONFIG`、`DISPATCH_GUARD_LEDGER`、`DISPATCH_GUARD_STATE_DIR`。

## Hook

Hook 从标准输入读取一个 PreToolUse 格式的 JSON 对象：

```json
{"tool_name": "spawn_subagent", "tool_input": {"prompt": "dsp-aaaaaaaa implement feature X"}}
```

启动类工具必须携带有效派工授权，二者其一即可：

1. 提示词首行（或 `dispatch_id` 字段）中的 `dsp-[0-9a-f]{8}`，且通过 spawn 预检；或
2. Agent Ratchet 一次性 `dispatch_token`（`dg_tok_…`），用共享状态目录密钥校验后，再对绑定任务做 spawn 预检。

只满足其中一种协议的 spawn 不一定满足另一种；DispatchGuard 在校验成功时**两者都接受**，并不放宽“必须有有效授权”的要求。工具名匹配不区分大小写，并识别驼峰/短横线形式（如 `SpawnSubagent`）。非对象 JSON、缺少 `tool_name`、非法 JSON 一律拒绝（退出码 2）。拦截记录追加到 `guard-blocks.jsonl`。非启动类工具放行。

## 工作台

```bash
dispatch-guard serve --bind 127.0.0.1 --port 8787
```

回环、离线、零密钥的本地工作台：可跑 preflight/gate、查看台账与水位、查阅 hook 拦截与过门决策、检查 pool 状态。拒绝非回环绑定。 `Host` 头缺失或不属于 `127.0.0.1`、`localhost`、`[::1]`（可带端口，不区分大小写）的请求返回 **403**，用于阻断 DNS rebinding。
所有 `POST`（包括 `/api/shutdown`）必须携带 `X-Dispatch-Guard: 1` 请求头；若带 `Origin`，必须是 `http://` 回环来源；`Sec-Fetch-Site` 不是 `same-origin`/`none` 时也拒绝（403）。跨站表单或简单请求无法设置自定义请求头，因此网页无法关闭或调用工作台；页面自身会带上该请求头。正常停止：`curl -X POST -H 'X-Dispatch-Guard: 1' http://127.0.0.1:8787/api/shutdown`，或直接停止进程。

## MCP 服务

```bash
dispatch-guard mcp --ledger ./dispatch-ledger.jsonl
```

基于标准输入输出的 JSON-RPC 2.0，协议版本 `2024-11-05`。提供的工具：

`guard_preflight`、`guard_dispatch_gate`、`guard_brief_content`、`guard_pack`、
`guard_pool_check`、`guard_pool_audit`、`guard_spawn_precheck`、`guard_spawn_audit`、
`guard_closure`、`guard_acceptance`、`guard_liveness`、`guard_compliance`、`guard_ledger_status`。

门禁判定失败属于正常的工具结果（`isError: false`），结果中带有 `{ok, exit_code, findings}`。
工具执行出错时 `isError: true`。未知工具返回 `-32602`，未知方法返回 `-32601`，解析错误返回 `-32700`。

客户端配置示例：

```json
{"mcpServers": {"dispatch-guard": {"command": "dispatch-guard", "args": ["mcp"]}}}
```

## 台账兼容性

- 快照行：每个派工 id 一行，包含 `id`、`status`、`pool`、`model`、`gate_output`、`taskbook`、`amendments`、`a2a.state`、`last_report_at` 等字段。
- 事件行：`{"event": "open" | "bind" | "report" | "amend" | "close", "id": ...}`，按 id 合并。
- 格式错误的行会被计数并报告，不会让结果变绿。
- DispatchGuard 不会改写它读取的台账。

## 配置

```toml
pools = ["subagent", "remote", "worktree", "api", "browser", "peer"]
code_pool = "remote"
retired_pools = ["legacy-a"]
manifest_max_age_h = 48
skills_dir = "skills"
```

## 与 Python 源实现的差异

- 水位检查只看 `## 汇报纪律` 这一节本身。源实现对全文搜索，过门记录摘要里的 `汇报纪律（含水位）` 会让这一节为空的任务书也通过。
- 出于同样原因，附件是否存在只在 `## 附件` 节内检查。
- 漂移登记的 `close` 会拒绝未知或已关闭的条目。
- 除 `~/` 和 `<HOME>/` 外，常见根目录下的绝对路径也算证据落点。
- 源派工门引用的 `recipe_gate` **没有包含**在源码包里，因此逐字核对配方库的检查没有移植。preflight 第 12 项（站点配方节）已移植。
- 默认池名是通用名称，可以配置。

## 开发

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo llvm-cov --summary-only
python3 tools/differential.py    # 可选：与 Python 参考实现比较退出码
```

详见 `docs/REQUIREMENTS.md`、`docs/RELEASE_SPEC.md` 和 `FINAL_RELEASE_SPEC.md`。

## 许可证

可在 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 中任选其一。
