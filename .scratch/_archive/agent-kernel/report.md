# Agent-First 无头确定性内核与 11 包架构验收报告（阶段 1）

**日期：** 2026-12-16  
**范围：** `.scratch/agent-kernel/spec.md`（Issue 01–08 全部完成，对应 `ADR-0013` 与 `ADR-0014`）  
**运行示例：**
- `cargo run -p ironside-ui --example todo-agent -- --json observe`
- `cargo run -p ironside-ui --example todo-agent -- --mcp-stdio`
- `cargo run -p ironside-ui --example todo-agent -- --terminal`
- `cargo run -p ironside-ui --example todo-agent -- --gpu`

**验证环境：** macOS (`Darwin arm64`)，`rustc` 工具链按 `rust-toolchain.toml` 锁定，`--locked` 依赖锁文件模式

---

## 一、8 个 Issue 交付物逐项验收结论

| Issue | 交付主题 | 状态 | 核心交付物与验证依据 |
| ----- | -------- | ---- | -------------------- |
| **01** | 11 包 Workspace 拓扑与最小无头 Agent Kernel | ✅ 通过 | 新增第 3 层 `crates/kernel`（`ironside-kernel`）与第 4 层 `crates/protocol`（`ironside-protocol`），严格落实五层单向依赖与第 4 层零横向依赖；实现 Sans-I/O 单写者 `AgentKernel`、`KernelApp`、稳定 `SemanticKey`、`Actor`/`Action`/`Revision` 基础协议。`minimal_headless_kernel` 3 项测试通过。 |
| **02** | 8 大标准语义族、无障碍投影与 JSON Schema Draft 2020-12 | ✅ 通过 | `ironside-core::semantic` 实现 8 大标准语义族（含 `MediaTrack` WebVTT 轨道、`VectorGraphic`、`NativeIsland` 与带 Schema 的 `Custom` 节点），`a11y.rs` 收敛为从 `SemanticTree` 派生的确定性投影，通过可选 `schema` feature 导出 Draft 2020-12 Schema。`invariants` 4 项、`semantic_and_schema_contracts` 3 项、`schema_properties` 2 项测试通过。 |
| **03** | 乐观并发、TTL EditLease、统一 Capability 与原生 Approval | ✅ 通过 | `ironside-kernel` 落地固定顺序 Action 管线（Schema 校验 → `expected_revision` → `EditLease` 逻辑时钟 TTL → 默认拒绝 `Capability` → 原生 `Approval` 状态机 → 单写者提交与 `Revision` 递增）；`ironside-plugins` 复用统一 `Capability` 契约。`concurrency_capability_approval` 4 项、`state_machine_properties` 2 项、插件单测 5 项通过。 |
| **04** | 按需语义观测、RFC 6902 增量补丁、Action Log 与异步 KernelHandle | ✅ 通过 | 支持摘要视图（大集合折叠）、按 `SemanticKey`/角色分页查询子树、RFC 6902（JSON Patch）增量差异流、带 `traceparent` 的 `EventStore`/`SnapshotStore` 抽象（内存窗口 + NDJSON 导入导出与确定性离线回放）以及运行时无关异步 `KernelHandle`。`observation_patch_replay_and_handle` 3 项测试通过。 |
| **05** | 标准 JSON-RPC 2.0 本地 IPC 与 MCP 协议适配器 | ✅ 通过 | `ironside-protocol` 实现基于双工字节流的 JSON-RPC 2.0 帧处理器与锁定 `2025-03-26` 版本的 MCP 服务端适配器，将 `Semantic Tree` 与审批队列映射为 MCP Resources/Subscriptions，将获授权 Action 映射为带 Draft 2020-12 `inputSchema` 的 MCP Tools。`mcp_protocol_adapter` 集成测试通过。 |
| **06** | 标准化无头 CLI（`--json` 与退出码契约） | ✅ 通过 | `ironside-protocol::cli` 遵循 POSIX/GNU 与 clig.dev 约定，支持 `observe`/`actions`/`invoke`/`approvals`/`export-log`/`replay` 子命令，`--json` 下 `stdout` 仅输出受 Schema 校验的 JSON、`stderr` 输出诊断并映射标准退出码。`headless_cli_contract` 集成测试通过。 |
| **07** | Semantic Tree 默认渲染映射、视图覆盖与双端宿主唤醒 | ✅ 通过 | `ironside-engine::semantic_surface` 实现 `Semantic Tree -> Widget Tree` 默认渲染映射器（含原生 `Approval` 面板）、按 `SemanticKey` 自定义 `Component` 覆盖表与 `EditLease` 自动维护；`TerminalHost` 与 `WinitHost`（`EventLoopProxy`）补齐外部异步唤醒。`semantic_surface_rendering` 集成测试通过。 |
| **08** | 标杆 Todo KernelApp 与多端协同验收闭环 | ✅ 通过 | 重构共享 `TodoKernelApp`，统一驱动无头 CLI、MCP stdio、Terminal `CellBuffer` 与 Desktop GPU 离屏 RGBA 渲染面，完整验证 `EditLease` 冲突防护、高风险删除 `Approval` 挂起与批准、三端 `Revision`/内容一致及 NDJSON 离线回放等价性。`agent_kernel_todo_e2e` 端到端测试通过。 |

---

## 二、测试 Seam 覆盖与属性测试矩阵

严格围绕 Spec 确认的 3 类高层 Seam 组织回归，全套测试在无图形显示器、无 TTY、无外网环境下 100% 确定性通过：

1. **Seam 1 — 内存双工协议边界（`ironside-protocol` + `ironside-kernel` 公开接口）**
   - `crates/protocol/tests/mcp_protocol_adapter.rs`：真实 JSON-RPC 2.0 / MCP 握手、Resources 观测、Tools 发现与调用、Schema 报错、订阅推送与结构化错误码回归。
   - `crates/protocol/tests/headless_cli_contract.rs`：CLI `--json` stdout/stderr 分离、标准退出码映射、Schema 契约与 NDJSON 回放回归。
   - `crates/protocol/tests/semantic_and_schema_contracts.rs` & `schema_properties.rs`：全部导出 Schema 的 Draft 2020-12 meta-schema 校验、真实实例回归与 `SemanticKey` 正则/Rust 校验器等价属性测试。
2. **Seam 2 — 离线多端并发协同闭环（`CellBuffer` + 离屏 `GpuRenderer` + 内存 MCP/CLI）**
   - `crates/ui/tests/semantic_surface_rendering.rs`：默认语义渲染映射、自定义视图覆盖、`EditLease` 管理和审批交互跨 Terminal 与 GPU 同步验证。
   - `crates/ui/tests/agent_kernel_todo_e2e.rs`：同一 `AgentKernel` 同时服务 MCP/CLI、离线 `TerminalRenderer`（`CellBuffer`）与无头 `GpuRenderer`（RGBA 像素回读），覆盖编辑租约拦截 → 高风险删除触发审批 → 渲染面批准 → 三端画面与 Revision 一致 → NDJSON 回放。
3. **Seam 3 — Sans-I/O 逻辑时钟确定性与核心热路径属性测试**
   - `crates/kernel/tests/state_machine_properties.rs` & `concurrency_capability_approval.rs`：逻辑时钟 TTL 租约自动过期、审批超时与过时拒绝、状态机确定性重放属性测试。
   - `crates/reactivity/tests/properties.rs`（5 项，含多订阅共享 `SubscriberNode` 重入自取消/交叉取消与槽位复用属性测试）与 `crates/engine/tests/layout_and_runtime_properties.rs`（6 项）及 `layout_incremental_equivalence.rs`（4 项，显式尺寸跳过文本测量、首次计算跳过冗余 `mark_dirty` 与局部脏子树增量重算等价性属性测试）。

---

## 三、基准实测结果（`--profile bench`）

### 1. 热路径优化对比（对比 POC-1 / POC-2 基线）

| 基准项 | 优化前基线（POC-1 / POC-2） | 阶段 1 优化后实测 | 变化与说明 |
| ------ | --------------------------- | ----------------- | ---------- |
| `reactivity`: `subscribe_and_fifo_unsubscribe_2000` | —（新增热路径基准） | Median **175.583 µs** | 嵌入式 O(1) 双向链表槽位表 + 合并分配 `SubscriberNode` |
| `engine/layout`: `full_layout_1000_nodes` | Median 666.333 µs / P99 1,097.167 µs | Median **284.125 µs** / P99 **576.958 µs** | 中位数提速 **2.35×**、P99 提速 **1.90×**（远低于 1,000 µs 目标） |
| `engine/layout`: `incremental_single_update_1000_nodes` | Median 87.223 µs / P99 109.058 µs | Median **11.065 µs** / P99 **13.577 µs** | 中位数提速 **7.88×**、P99 提速 **8.03×**（局部脏子树剪枝 + 显式尺寸跳过测量 + `WidgetIdHasher`） |
| `engine/layout`: `hit_test_1000_nodes` | Median 17.300 µs / P99 18.590 µs | Median **0.391 µs** / P99 **0.497 µs** | 中位数提速 **44.2×**（子树精确半开包围盒剪枝 + `WidgetIdHasher`） |
| `engine/runtime`: `mount_100_widgets` | Median 38.542 µs | Median **40.459 µs**（P95 79.542 µs） | 稳定维持 < 1,000 µs 量级 |
| `engine/runtime`: `single_signal_update_100_widgets` | Median 0.470 µs | Median **0.524 µs**（P95 0.616 µs） | 稳定维持亚微秒量级（< 1,000 µs 目标） |
| `engine/runtime`: `single_event_bubbling_dispatch` | Median 0.126 µs | Median **0.128 µs**（P95 0.149 µs） | 稳定维持 0.13 µs（< 100 µs 目标） |

### 2. 新增 `kernel` 与 `protocol` 热路径基线

| 基准项 | 实测 Median | 说明 |
| ------ | ----------: | ---- |
| `kernel`: `rfc6902_patch_1000_nodes_single_change` | **44.908 µs** | 1,000 节点 `SemanticTree` 单节点变更生成 RFC 6902 Patch |
| `kernel`: `kernel_commit_1000_nodes_single_update` | **563.867 µs** | 1,000 节点完整 `AgentKernel` 提交闭环（校验 + 投影 + Patch + Log） |
| `protocol`: `validate_action_input_params` | **1.317 µs** | Draft 2020-12 Schema 实例参数校验 |
| `protocol`: `mcp_tools_call_roundtrip` | **23.075 µs** | 内存双工 JSON-RPC 2.0 / MCP `tools/call` 全链路往返 |

---

## 四、统一质量门禁输出摘要

| 检查项 | 命令 | 结果 |
| ------ | ---- | ---- |
| Rust 格式化 | `cargo fmt --all -- --check` | ✅ 通过（0 差异） |
| Rust Clippy（本机 macOS） | `cargo clippy --workspace --all-targets --locked -- -D warnings` | ✅ 通过（0 告警） |
| Rust Clippy（Linux 交叉检查） | `cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings` | ✅ 通过（0 告警） |
| Rust Clippy（Windows 交叉检查） | `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` | ✅ 通过（0 告警） |
| Rust 全量测试 | `cargo test --workspace --locked` | ✅ 全部通过（覆盖 11 个工作区 crate 与全部属性/集成测试） |
| 门面示例构建 | `cargo build -p ironside-ui --examples --locked` | ✅ 通过 |
| crates.io 打包演练 | `cargo publish --workspace --dry-run --locked --allow-dirty` | ✅ 8 个可发布 crate 按五层拓扑打包校验通过 |
| 前端官网门禁（`apps/web`） | `pnpm typecheck && pnpm test && pnpm build && pnpm exec oxlint` | ✅ 全部通过（12/12 测试，0 error，0 warning） |
| 单文件 ≤ 500 行红线 | 扫描 `crates/*/src/**/*.rs` 与 `apps/web/src/**/*.{ts,tsx}` | ✅ 0 文件超限 |

---

## 五、明确划入阶段 2+ 的范围边界

以下能力在阶段 1 已完成规范基线冻结或核心契约预留，具体运行期实现按规划留待阶段 2+ 独立推进：

1. **上层 LLM 推理编排与模型 SDK 生态**：`ironside-kernel` 保持模型无关与确定性定位，不内置 LLM SDK 或 Prompt 循环。
2. **真实音视频解码与 GPU 帧纹理 Provider**：阶段 1 已冻结 `Audio`/`Video`/`MediaTrack`（W3C WebVTT）语义模型与无头/终端确定性降级，解码与流媒体 Provider 在阶段 2 扩展。
3. **复杂矢量路径完整 GPU 光栅化与 SVG 解析**：阶段 1 完成 `VectorGraphic` 结构化语义与降级契约，完整光栅化归属阶段 2。
4. **HTTP / OpenAPI / RFC 9457 / WHATWG SSE 远端网络网关**：规范已在 `ADR-0014` 冻结，实现归属阶段 2+。
5. **WASM Component Model / WIT（WASI Preview 2）动态插件沙箱**：阶段 1 已统一 `Capability` 契约，沙箱加载器归属阶段 2+。
6. **磁盘持久化引擎（SQLite / WAL）**：阶段 1 提供 `EventStore`/`SnapshotStore` Trait、内存窗口与 NDJSON 导入/导出，外部磁盘存储可按需接入。
7. **移动端实机完整宿主与操作系统原生无障碍桥接（AccessKit / VoiceOver / AT-SPI / ArkUI）**：基于已建立的统一 `Semantic Tree` 无障碍投影在阶段 2+ 对接各平台原生 API。
