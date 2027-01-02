# Spec: Agent Skills、统一 `is` CLI 与 MCP `2026-07-28` 协议升级

Status: ready-for-agent

## Problem Statement

Ironside 的定位是面向人类与 AI Agent 双主体的 Rust-first 跨平台应用框架，但当前面向外部开发者与 AI Agent 的工具链存在三个明显痛点：

1. **缺乏开放标准的 Agent Skills**：仓库中只有面向仓库内部维护者的规则文档，没有遵循 Agent Skills 规范（`agentskills.io/specification`）的可安装技能包。外部开发者和 AI 编程助手无法直接安装官方技能来掌握 **Agent Kernel**、**Semantic Tree**、**Widget** 与五层架构规范，也无法快速学会安全使用官方 CLI 与协议工具。
2. **CLI 入口割裂且命令冗长**：现有能力分散在运行期无头 CLI 适配器、调试观察器与内部发布工具三处，缺少一个短命令名、可独立安装、全面遵循 `clig.dev` 规范的统一顶层 CLI，既不方便人类日常高频输入，也不便于 AI Agent 跨仓库组合调用。
3. **MCP 协议滞后于 `2026-07-28` 且缺少开发者侧 MCP Server**：当前 **Protocol Adapter** 仍锁定在有状态握手的 `2025-03-26` 版本，未支持无状态核心、`server/discover`、per-request `_meta` 协议版本声明、标准版本拒绝错误码 `-32022`、Streamable HTTP 路由头以及工具 `annotations`/`structuredContent`；同时缺少一个开箱即用、零外部运行时依赖的开发者侧 MCP Server，供 AI 编程助手离线查询 Schema/语义族/Trace 或在线附着调试运行中的应用。

## Solution

以纯 Rust、零 Web/Node/Python 运行时依赖的方式，构建「开放标准 Skills + 统一短命令 CLI（`is`）+ 无状态 MCP `2026-07-28`」三位一体能力，并同步升级运行期 **Protocol Adapter**：

1. **升级运行期 `ironside-protocol`**：将默认 MCP 规范升级至 `2026-07-28`（无状态核心、`server/discover`、`_meta` 版本声明、`-32022` 版本拒绝、工具 `annotations`/`outputSchema`/`structuredContent`、Streamable HTTP 无状态 `/mcp` 端点及缓存/路由头），同时向后兼容 `2025-03-26` 握手客户端；按 `clig.dev` 为无头 CLI 补齐 `doctor`、色彩/TTY 感知与可执行错误建议。
2. **新增统一可发布纯 Rust CLI（`ironside-cli`，二进制名 `is`）**：作为第 5 层独立可发布 crate，聚合离线诊断（`doctor`）、JSON Schema Draft 2020-12 导出与校验（`schema`）、Trace 分析与只读 **Revision** 时间旅行回放（`trace`）、本机 Debug Mode 应用发现与附着（`apps` / `observe` / `actions` / `invoke`）、原始 JSON-RPC 2.0 逃生舱（`rpc`）、Shell 补全（`completions`），以及内置的统一 MCP `2026-07-28` 服务端（`is mcp`，支持 `stdio` 与 Streamable HTTP）。
3. **发布符合 Agent Skills 规范的公开技能集**：在仓库根目录提供 `ironside`（框架开发主技能）、`ironside-cli`（`is` 伴生技能）与 `ironside-protocol`（MCP `2026-07-28` / Schema / 调试专项技能），严格遵守渐进披露与 frontmatter 规范，并配套自动化清单校验与只读评估用例。

## User Stories

### MCP `2026-07-28` 运行期协议升级

1. 作为接入 Ironside 应用的现代 MCP 客户端，我希望在不执行 `initialize` 握手的情况下直接发起带 `_meta` 协议版本声明的 `tools/list`、`tools/call` 与 `resources/read` 请求，以便在无状态网关和负载均衡环境中直接工作。
2. 作为现代 MCP 客户端，我希望调用 `server/discover` 一次获取服务端支持的协议版本列表、能力集、服务端标识、使用指引与缓存策略，以便避免多次探测请求。
3. 作为遵循 `2026-07-28` 的 MCP 客户端，当我声明了服务端不支持的协议版本时，我希望收到标准 JSON-RPC 错误码 `-32022` 及支持的协议版本列表，以便明确感知版本不兼容并自动降级或报错。
4. 作为存量 `2025-03-26` MCP 客户端，我希望仍然能够通过 `initialize` 握手接入 **Protocol Adapter** 并正常读写资源和调用工具，以便平滑过渡而不破坏现有集成。
5. 作为 AI Agent 编排器，我希望每个 MCP 工具都带有 `readOnlyHint`、`destructiveHint`、`idempotentHint`、`openWorldHint` 注解和 `outputSchema`，且调用返回包含 `structuredContent`，以便自动区分只读观测与破坏性写操作并可靠解析结构化结果。
6. 作为远程或多客户端接入方，我希望通过 Streamable HTTP 的无状态 `/mcp` 端点发送 JSON-RPC 请求，并通过 `MCP-Protocol-Version`、`Mcp-Method`、`Mcp-Name` 头部支持网关路由与鉴权，同时让 `server/discover`、`tools/list`、`resources/list` 返回可缓存响应头。

### 无头 CLI `clig.dev` 契约补齐

7. 作为使用无头 **Protocol Adapter** CLI 的运维人员或 AI Agent，我希望运行 `doctor` 子命令获取内核与协议版本、支持模式和 Schema 校验引擎状态，以便在执行后续操作前快速自检环境。
8. 作为在非 TTY 管道或设置了 `NO_COLOR` 环境中运行 CLI 的用户，我希望人类可读输出自动禁用 ANSI 颜色、诊断信息只写 `stderr`、结构化数据只写 `stdout`，以便脚本与管道解析不被污染。
9. 作为遇到参数或契约错误的 CLI 用户，我希望错误信息给出明确的修复建议与可执行的下一步命令，并返回稳定的确定性退出码（`0`–`5`）。

### 统一纯 Rust CLI（`is`）

10. 作为 Ironside 开发者或 AI Agent，我希望使用简短的全局命令 `is`（而非冗长的包名或 `cargo run`）完成日常诊断、Schema 校验、应用观测与调试，以便显著降低交互成本并跨仓库复用。
11. 作为首次安装 `is` 的开发者，我希望运行 `is --json doctor`（即使当前没有任何运行中的 Ironside 应用）即可得到机器可读的完整环境诊断报告，包括工具链状态、协议版本、发现目录路径与已发现应用数量，而不会因缺少运行时应用而报错退出。
12. 作为需要验证数据契约的开发者，我希望通过 `is schema list`、`is schema export` 与 `is schema validate` 离线列出、导出并校验全部核心 JSON Schema Draft 2020-12 契约，以便不启动应用即可验证外部集成载荷。
13. 作为调试性能或行为异常的开发者，我希望通过 `is trace summary`、`is trace export` 与 `is trace replay` 在统一命令下汇总 `.ironside-trace`、导出 Perfetto JSON 并按目标 **Revision** 只读回放 **Action Log**，以便快速定位问题。
14. 作为需要附着本地 Debug Mode 应用的开发者或 AI Agent，我希望通过 `is apps list`（支持 `--prune` 清理失效记录）与 `is apps resolve` 按应用名或 PID 解析出稳定端点，以便后续命令无需重复扫描发现目录。
15. 作为附着到运行中应用的开发者或 AI Agent，我希望通过 `is observe`（支持按 **SemanticKey** 子树分页与全量快照）观测 **Semantic Tree**，通过 `is actions` 查看已授权 **Action** 与 Schema，通过 `is invoke` 携带参数、目标节点与乐观并发 **Revision** 调用动作（支持 `--dry-run` 预演校验）。
16. 作为需要调用高级或实验性协议方法的开发者，我希望通过 `is rpc` 作为原始 JSON-RPC 2.0 逃生舱向指定端点发送请求，并复用统一的 JSON 输出包络、错误分类与脱敏规则。
17. 作为终端重度用户，我希望通过 `is completions` 生成主流 Shell（bash/zsh/fish/powershell）自动补全脚本，以便获得原生级命令行体验。
18. 作为使用 `--json` 模式消费输出的脚本或 AI Agent，我希望 `is` 所有子命令的成功与错误响应都严格遵循受 JSON Schema Draft 2020-12 约束的统一信封格式，且绝不泄露敏感凭证。

### 统一开发者 MCP Server（`is mcp`）

19. 作为使用 Claude / Cursor / Antigravity 等 AI 编程助手的开发者，我希望通过单一命令 `is mcp`（默认 `stdio` 传输，日志严格走 `stderr`）即可为助手挂载 Ironside MCP `2026-07-28` 服务端，零 Node/Python 依赖。
20. 作为多客户端或远程团队环境使用者，我希望通过 `is mcp --transport http --bind <addr>` 启动无状态 Streamable HTTP MCP 服务端，以便多个客户端并发接入。
21. 作为 AI 编程助手，我希望所有由 `is mcp` 暴露的工具采用一致的 `ironside_<action>_<resource>` 命名，支持 `json` / `markdown` 输出格式与分页参数（`limit` / `offset` / `has_more`），并带有准确的 `annotations`。
22. 作为正在编写 Ironside 代码的 AI 编程助手，我希望离线调用 `ironside_doctor`、`ironside_list_schemas`、`ironside_get_schema`、`ironside_validate_schema`、`ironside_list_semantic_families` 与 `ironside_summarize_trace`，以便无需运行应用即可查阅准确契约与语义族定义。
23. 作为正在联调运行中 Ironside 应用的 AI 编程助手，我希望通过 `ironside_list_apps`、`ironside_observe_tree`、`ironside_list_actions`、`ironside_invoke_action` 与 `ironside_replay_action_log` 直接发现并附着本机 Debug Mode 应用进行观测、受控操作与只读回放。

### 公开 Agent Skills（`agentskills.io/specification`）

24. 作为外部开发者，我希望能够通过开放技能生态（如 `npx skills add`）从 Ironside 仓库安装官方技能包，而无需手工复制粘贴仓库内部规则。
25. 作为使用 Ironside 开发跨平台应用的 AI Agent，我希望激活 `ironside` 主技能后，按渐进披露先读简洁指引，再按需加载五层架构、8 大标准语义族与全量质量门禁参考资料，以节省上下文窗口。
26. 作为使用 `is` CLI 的 AI Agent，我希望激活 `ironside-cli` 伴生技能后，明确知道标准工作流顺序（检查安装 → `is --json doctor` → 发现应用 → 只读观测/Schema/Trace → 安全写操作 → `is rpc` 逃生舱 → 禁做红线）并直接复用可执行示例。
27. 作为对接 MCP `2026-07-28`、JSON Schema 或 Debug Mode 的 AI Agent，我希望激活 `ironside-protocol` 专项技能后，准确掌握无状态请求格式、`server/discover`、版本错误码与时间旅行调试步骤。
28. 作为仓库维护者，我希望有自动化契约测试持续校验所有公开技能的 YAML frontmatter（名称与目录一致、字符集与长度合规、描述必填与长度限制）、正文行数上限以及引用文件存在性，防止技能文档随版本演进腐化。

## Implementation Decisions

1. **遵循 ADR-0014、ADR-0019 与 ADR-0020 架构边界**：
   - Workspace 从 15 包扩展为 16 包，新增第 5 层可发布 crate `ironside-cli`（对外二进制名为 `is`），crates.io 发布集合由 12 包增至 13 包。
   - `ironside-cli` 仅依赖已发布 crate（`ironside-core`、`ironside-kernel`、`ironside-protocol`、`ironside-devtools` 及标准 CLI/序列化依赖），严禁依赖 `ironside-ui`（`publish = false`）。
   - 所有新增与修改的生产源文件严格保持 ≤ 500 行，高内聚职责拆分为子目录模块。
2. **MCP `2026-07-28` 双时代兼容策略**：
   - `ironside-protocol` 的主协议版本升级为 `"2026-07-28"`，保留 `"2025-03-26"` 为兼容旧版本。
   - 核心调度器默认无状态：不再要求先调用 `initialize` 才放行后续请求；支持从 `params._meta["io.modelcontextprotocol/protocolVersion"]` 或 HTTP `MCP-Protocol-Version` 头解析每请求版本；遇到不支持版本时返回 `-32022` 与 `supportedVersions`。
   - 新增 `server/discover` RPC 返回标准 `DiscoverResult`（`resultType`、`supportedVersions`、`capabilities`、`_meta` 服务端信息、`instructions`、`ttlMs`、`cacheScope`），同时保留 `initialize` 以兼容旧客户端。
   - 全部 MCP 工具补充 `annotations` 与 `outputSchema`，调用结果同时提供可读文本与 `structuredContent`。
   - Streamable HTTP 端点（挂载在 `ironside-protocol` 的 `http` feature 下）提供无状态 `POST /mcp`，校验协议版本头，透传/识别 `Mcp-Method` 与 `Mcp-Name`，并为可缓存列表/发现响应设置 `Cache-Control`。
3. **`is` CLI 命令面与输出契约**：
   - 命令名固定为 `is`（已实测本机 PATH 无冲突），包名 `ironside-cli`，在文档与伴生技能中提示检查 `command -v is`。
   - 统一复用 `ironside-protocol` 的 `CliJsonEnvelope`（受 JSON Schema Draft 2020-12 校验）与确定性退出码 `0`–`5`。
   - 严格区分 `stdout`（纯数据）与 `stderr`（诊断/日志），全面尊重 `NO_COLOR`、`CLICOLOR` 与 TTY 检测；离线命令（`doctor`、`schema`、`trace`、`completions`）在无运行中应用与无网络环境下必须正常工作。
   - `is mcp` 默认提供 `stdio` 传输，通过可选（默认开启）的 `http` feature 提供 `--transport http` Streamable HTTP 模式，复用 `ironside-protocol` 的 MCP `2026-07-28` 编解码与 HTTP 路由能力。
4. **公开 Agent Skills 结构与渐进披露**：
   - 在仓库根目录提供 3 个符合 `agentskills.io/specification` 的技能：`ironside`、`ironside-cli`、`ironside-protocol`。
   - 每个技能主体文档严格控制在 500 行以内，详细参考材料（架构分层、8 大语义族、质量门禁、MCP `2026-07-28` 契约、Schema 与调试参考）按主题拆分到各自 `references/` 目录中。
   - 配套提供只读 MCP 评估用例集（10 个独立、可验证的只读问答对）以检验工具描述与返回格式对 AI Agent 的可用性。
5. **发布与治理同步**：
   - 同步更新 workspace 成员清单、架构规则文档、中英文 README 以及 `xtask` 发布拓扑清单，确保全量跨平台、WASM 与 `cargo publish --dry-run` 门禁持续通过。

## Testing Decisions

### 什么是好测试

- **只测外部契约行为，不绑定内部实现细节**：验证 JSON-RPC 帧、HTTP 状态码与响应头、CLI 的 `stdout`/`stderr`/退出码、JSON Schema Draft 2020-12 实例合规性，以及公开 Skill 目录的外部规范合规性。
- **零 mock 传输**：在线附着与代理测试一律连接测试内启动的真实本地端点与临时发现目录，暴露真实的序列化、传输与并发问题。

### 三条高层测试接缝与覆盖模块

1. **`ironside-protocol` 协议适配层接缝（复用既有接缝）**：
   - MCP 流式与 HTTP 入口：覆盖 `server/discover`、无握手直接调用 `tools/list`/`tools/call`/`resources/read`、`-32022` 不支持版本拒绝、`annotations`/`structuredContent`、`2025-03-26` 向后兼容、以及 Streamable HTTP `POST /mcp` 的头部校验与缓存控制。
   - 无头 CLI 入口：覆盖 `doctor --json`、Draft 2020-12 信封校验、`NO_COLOR` 行为与错误建议。
   - 既有先例：`ironside-protocol` 既有的 MCP 协议适配器集成测试、HTTP 网关契约测试与无头 CLI 契约测试。
2. **`is` 二进制进程边界接缝（新增最高层单一入口）**：
   - 直接以子进程方式执行编译后的 `is` 二进制，覆盖全部离线命令（`doctor`、`schema`、`trace`、`completions`）、在线附着命令（`apps`、`observe`、`actions`、`invoke`、`rpc`）以及 `is mcp`（`stdio` 与 Streamable HTTP）。
   - 在线场景在测试临时目录拉起真实 `McpServerAdapter` 端点并写入临时发现描述符，验证完整端到端行为。
   - 既有先例：`ironside-devtools` 的端到端 CLI 与本地端点发现测试。
3. **`skills/` 静态清单契约接缝（新增集成测试）**：
   - 解析仓库内所有公开技能的 YAML frontmatter 与引用路径，校验 `agentskills.io/specification` 强制字段、目录名匹配、长度/字符集限制、正文行数上限与 `references/` 可达性。

## Out of Scope

- 不构建 TypeScript 或 Python 版本的独立 MCP Server 或 CLI（坚持纯 Rust 单二进制交付）。
- 不实现远程 OAuth 2.1 / OpenID Connect 身份提供商基础设施（`is mcp --transport http` 面向本机/受控开发网关场景，留待远端云托管阶段扩展）。
- 不在本轮实现 MCP Apps 服务端渲染 UI 扩展（`io.modelcontextprotocol/apps`）或长任务异步扩展（`io.modelcontextprotocol/tasks`），仅在 `server/discover` 的 `extensions` 字段保留扩展位。
- 不替换或删除 `ironside-inspector` 的 TUI 调试界面；`is` 与 `ironside-inspector` 共享 `ironside-devtools` 核心库，TUI 交互继续由 `ironside-inspector` 承载。
- 不在本轮自动向 crates.io 或 skills.sh 执行真实外部发布操作（仅确保 `cargo publish --workspace --dry-run --locked` 与本地安装冒烟通过）。

## Further Notes

- 对应正式架构决策记录为 ADR-0020。
- 命令名 `is` 虽在本机环境无冲突，但在部分开发者的自定义 Shell 配置中可能存在个人 alias，需在 `ironside-cli` 文档与伴生技能中显式提示验证 `command -v is`。
- 后续拆分工单时，应遵循垂直切片（tracer-bullet）原则，使每个工单都可独立演示、独立通过质量门禁并适配单个上下文窗口。
