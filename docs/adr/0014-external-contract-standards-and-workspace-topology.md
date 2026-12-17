# 0014: 外部接入权威规范基线与 11 包五层 Workspace 拓扑

为落实 `ADR-0013` 的无头 **Agent Kernel** 与“所有外部接入边界必须遵循对应领域权威规范”的契约红线，我们决定将 `ADR-0012` 的 9 包架构演进为 **11 包五层单向依赖 Workspace**（新增 `crates/kernel` 与 `crates/protocol`），并在仓库级冻结 7 类外部边界的标准规范基线与三层回归验证要求。代码完成拓扑迁入后，本决策正式替代 `ADR-0012` 的 9 包边界清单（仍严格保留单文件 ≤ 500 行与第 4 层零横向依赖规则）。

> **修订注记（ADR-0015）**：第 1 节的包清单已按 [ADR-0015](0015-app-component-api-and-controls-ownership.md) 演进为 13 包五层拓扑，在第 4 层新增 `crates/widget`（`ironside-widget`，迁入 `semantic_surface` 并承载标准控件库）与 `crates/widget-macros`（`ironside-widget-macros`）。

## 决策细节

### 1. 11 包五层单向依赖拓扑

1. **第 1 层 — 独立响应式内核**：`crates/reactivity`（`ironside-reactivity`，零内外依赖）。
2. **第 2 层 — 纯数据、语义原语与核心协议层**：`crates/core`（`ironside-core`），承载基础类型、几何、样式、8 大标准语义节点模型、**Actor**/**Action**/**Capability**/**Approval**/**Revision** 协议、**RenderScene** 与 **Renderer** trait；JSON Schema 导出通过可选 `schema` feature 隔离，保持默认极简依赖。
3. **第 3 层 — 双核心运行时层**：
   - `crates/kernel`（`ironside-kernel`，**新增**）：Sans-I/O 无头 **Agent Kernel** 状态机、**Semantic Tree** 维护、**Action** 管线、乐观并发、**EditLease**、**Capability** 策略、**Approval** 状态机、**Action Log** 存储抽象与可选轻量异步 `KernelHandle`；零图形、零窗口、零终端、零网络依赖。
   - `crates/engine`（`ironside-engine`）：UI 渲染面引擎（组件挂载差分、Taffy 布局、**Hit Test**、**SceneBuilder**、纯内存参考渲染器），附着于 `ironside-kernel` 并将界面交互翻译为 **Action**。
4. **第 4 层 — 渲染后端、平台、插件与外部规范协议层（彼此零横向依赖）**：
   - `crates/platform`（`ironside-platform`）
   - `crates/render-gpu`（`ironside-render-gpu`）
   - `crates/render-terminal`（`ironside-render-terminal`）
   - `crates/plugins`（`ironside-plugins`，与内核共用 **Capability** 模型，面向 WASM Component Model / WIT 契约演进）
   - `crates/protocol`（`ironside-protocol`，**新增**）：所有 **Protocol Adapter** 与外部规范契约校验的唯一归属层，按 Cargo feature 隔离 JSON-RPC/IPC、MCP 与可选 HTTP/OpenAPI/SSE 重依赖。
5. **第 5 层 — 应用门面与工程工具层**：`crates/ui`（`ironside-ui`）、`crates/xtask`（`ironside-xtask`）。

### 2. 七类外部接入边界的权威规范基线（Contract-First）

任何新增外部接口（Agent、CLI、Plugin、远端网关）必须先落入对应权威规范，并配套“协议行为 + 机器可读契约校验 + 真实输入输出实例回归”三层测试，禁止设计无规范的私有临时格式：

| 外部接入边界                                                                   | 冻结权威规范基线                                                                                          | 分阶段落地                           |
| ------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------- | ------------------------------------ |
| 通用数据契约（`Action` 入参/出参、`Custom` 节点、`Plugin Manifest`、CLI JSON） | **JSON Schema Draft 2020-12**（采用标准 validator，同步验证 meta-schema 与真实实例）                      | 首版（阶段 1）                       |
| 本地 IPC 与外部 Agent 接入                                                     | **JSON-RPC 2.0** + **Model Context Protocol (MCP)**（锁定规范版本日期）                                   | 首版（阶段 1）                       |
| 语义树、媒体轨道与增量补丁                                                     | **WAI-ARIA 1.2/1.3** + **WHATWG HTML Elements 语义分类** + **W3C WebVTT** + **RFC 6902（JSON Patch）**    | 首版（阶段 1，媒体 Provider 阶段 2） |
| CLI 命令行接口                                                                 | **POSIX / GNU 约定** + **clig.dev** + 标准退出码 + `--json`（受 JSON Schema 约束，`stdout` 仅输出数据）   | 首版（阶段 1）                       |
| 审计与跨边界链路追踪                                                           | **W3C Trace Context**（`traceparent`）+ **OpenTelemetry** 语义约定                                        | 首版预留字段，逐步接入               |
| HTTP / SSE 远端接入网关                                                        | **RFC 9110** + **OpenAPI（锁定 3.1/3.2.1 工具链基线）** + **RFC 9457**（Problem Details）+ **WHATWG SSE** | 按需启用（阶段 2+）                  |
| 运行期跨语言沙箱插件                                                           | **WebAssembly Component Model + WIT (WASI Preview 2)** + **SemVer 2.0.0** + **SPDX**                      | 按需启用（阶段 2+）                  |

## Considered Options

- **将 `Agent Kernel` 直接合入 `crates/core` 或 `crates/engine`**：维持 9 包不变。放弃原因：并入 `core` 会让纯数据协议包背负状态机与并发状态，迫使所有后端被动耦合；并入 `engine` 会让纯无头 Agent 应用被迫拉入 Taffy 布局引擎等 UI 依赖。
- **将 MCP 数据结构直接作为 `Agent Kernel` 内部原生模型**：减少一层协议映射。放弃原因：核心领域模型将与单一外部协议版本强绑定，未来接入 CLI、HTTP/OpenAPI 或其他 Agent 协议时会出现严重语义泄漏。
- **先用轻量私有 JSON 格式跑通，后期再补 Schema 与 OpenAPI**：前期编码更快。放弃原因：外部生态接入后契约极难重构，且缺少机器可读 Schema 会使 AI Agent 参数校验与自动化契约回归失去客观真源。

## Consequences

- 纯无头 Agent 服务或 CLI 工具只需依赖 `ironside-core` + `ironside-kernel`（按需加 `ironside-protocol`），完全无需编译图形、布局或终端依赖。
- `crates/protocol` 成为重网络/序列化/校验依赖的隔离墙，`ironside-kernel` 的零 I/O 与编译速度不受污染。
- 实施落地开始前，需同步更新 `.agents/rules/ironside-architecture.md` 与 `crates/xtask` 的发版拓扑清单以匹配 11 包结构。
