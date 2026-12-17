---
name: ironside-architecture
description: Ironside 十三包扁平 Cargo Workspace 的五层单向依赖架构、功能模块划分、文件行数红线与测试门禁规范。在修改或新增 crates/ 下任何 Rust 代码时遵守。
---

# Ironside Rust 架构与编码规范（`crates/`）

## 1. 十三包扁平 Workspace 与五层单向依赖

`crates/` 采用按功能域划分的扁平 Cargo Workspace（`members = ["crates/*"]`），无冗余中间分类目录。所有 Crate 严格遵守自上而下的五层单向依赖（详见 ADR-0013、ADR-0014 与 ADR-0015），严禁下层反向依赖上层，第 4 层各后端、平台、控件库、插件与协议层之间严禁横向依赖：

1. **第 1 层 — 独立响应式内核（`crates/reactivity` / `ironside-reactivity`）**：
   - 零外部依赖、零内部依赖，按 ADR-002 可独立分发使用。
   - 提供 `Signal`、`ReadSignal`、`WriteSignal`、`Observer` 与订阅管理。
2. **第 2 层 — 共享核心协议层（`crates/core` / `ironside-core`）**：
   - 极简纯数据依赖（仅序列化基础类型；JSON Schema 导出通过可选 `schema` feature 隔离），按功能划分为子模块：`types`、`geometry`、`style`、`component`、`widget`、`scene`、`render`、`text`、`a11y`、`semantic`、`agent`。
   - 仅承载纯数据结构、样式值类型、统一 `Semantic Tree` 与 8 大标准语义族、`Actor`/`Action`/`Revision`/`EditLease`/`Capability`/`Approval` 协议、组件/Widget 协议、`RenderScene` 与 `Renderer` trait，禁止引入 Taffy、wgpu、winit、crossterm 或异步网络运行时等重依赖。
3. **第 3 层 — 双核心运行时层**：
   - `crates/kernel`（`ironside-kernel`）：Sans-I/O 无头确定性 `Agent Kernel`、`KernelApp`、`Semantic Tree` 观测与增量补丁、`Action` 管线、乐观并发、`EditLease`、`Capability` 策略、`Approval` 状态机与 `Action Log` 存储抽象；零图形、零窗口、零终端、零网络依赖，异步 `KernelHandle` 通过可选 feature 提供且不绑定特定异步运行时。
   - `crates/engine`（`ironside-engine`）：单向依赖 `ironside-core`、`ironside-reactivity`、`ironside-kernel` 与 `taffy`，负责 `runtime/`（组件挂载、差分重建、焦点与事件冒泡）、`layout/`（Taffy 样式映射、增量同步、半开区间 `Hit Test` 与共享 `SceneBuilder`）以及 `memory_renderer.rs`。
4. **第 4 层 — 平台、渲染后端、控件库、插件与外部规范协议层（彼此零横向依赖）**：
   - `crates/platform`（`ironside-platform`）：仅依赖 `ironside-core`、`winit` 与平台绑定（macOS `objc2-app-kit`），提供窗口事件、Surface 与 Native View Island 宿主。
   - `crates/render-gpu`（`ironside-render-gpu`）：仅依赖 `ironside-core`、`ironside-engine`、`wgpu` 与 `cosmic-text`。
   - `crates/render-terminal`（`ironside-render-terminal`）：仅依赖 `ironside-core`、`ironside-engine`、`crossterm` 与 `unicode-width`。
   - `crates/widget`（`ironside-widget`）：仅依赖 `ironside-core`、`ironside-reactivity`、`ironside-kernel`、`ironside-engine`、`serde_json` 与其伴生编译期过程宏包 `ironside-widget-macros`（按 ADR-0015 决策 6 豁免第 4 层横向依赖规则），承载标准控件库（`controls/`）与 `Semantic Tree` 默认渲染映射（`semantic_surface/`）。
   - `crates/widget-macros`（`ironside-widget-macros`）：声明式界面过程宏（`proc-macro = true`），仅依赖编译期 `proc-macro2`/`quote`/`syn`，零 Ironside 运行时依赖。
   - `crates/plugins`（`ironside-plugins`）：插件宿主协议（`api`）、清单解析（`manifest`）与运行时（`runtime`），复用 `ironside-core` 统一 `Capability` 契约。
   - `crates/protocol`（`ironside-protocol`）：单向依赖 `ironside-core` 与 `ironside-kernel`，统一承载 JSON Schema Draft 2020-12 契约校验、JSON-RPC 2.0 本地 IPC、MCP 适配器与标准化无头 CLI 协议适配。
5. **第 5 层 — 应用门面与工程工具层**：
   - `crates/ui`（`ironside-ui`）：统一装配各层能力，提供 `DesktopHost`、`AppController`、共享 `TodoApp` 与跨端示例（`examples/`）。
   - `crates/xtask`（`ironside-xtask`）：零外部依赖的发布与门禁 CLI（`cargo release`）。

## 2. 文件组织与模块化规范

- **生产源文件行数硬红线（严格 ≤ 500 行）**：`crates/*/src/**/*.rs` 中任何手写生产源文件严禁超过 500 行；超过时必须按「高内聚、低耦合」原则拆分为同功能子目录模块（例如 `renderer/{mod,pipeline,encode}.rs`、`text/{mod,measurer}.rs`、`cell/{mod,tests}.rs`、`todo_app/{mod,state,widgets}.rs`）。
- **子目录与测试命名**：
  - 同一职责的多文件模块放入独立子目录（`<module>/mod.rs` + 子文件），不要在父目录平铺多个带相同前缀的文件。
  - 子目录内针对主模块的单元测试拆分为同级 `tests.rs`（在 `mod.rs` 中声明 `#[cfg(test)] mod tests;`）；针对特定 `<file>.rs` 的测试命名为 `<file>_tests.rs`，严禁使用 `#[path = "..."]` 属性。
- **规则真源**：仓库级 Agent 规则统一放在 `.agents/rules/*.md`，并通过相对路径软链接（`../../.agents/rules/<name>.md`）挂载到 `.claude/rules/`。

## 3. 提交前必跑质量门禁

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
# 平台门控代码（Linux/Win32 Native Island 等）在 macOS 本机不参与编译，必须交叉检查：
cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
# WebAssembly 门禁（ADR-0018 决策 7；wasm32-wasip2 单元测试需要本机已安装 wasmtime CLI）：
cargo clippy -p ironside-reactivity -p ironside-core -p ironside-kernel -p ironside-engine -p ironside-widget -p ironside-widget-macros -p ironside-protocol --target wasm32-unknown-unknown --locked -- -D warnings
cargo clippy -p ironside-reactivity -p ironside-core -p ironside-kernel -p ironside-engine -p ironside-widget -p ironside-widget-macros -p ironside-protocol --target wasm32-wasip2 --locked -- -D warnings
cargo clippy -p ironside-render-terminal --target wasm32-unknown-unknown --locked -- -D warnings
cargo clippy -p ironside-render-terminal --target wasm32-wasip2 --locked -- -D warnings
cargo clippy -p ironside-ui --target wasm32-unknown-unknown --locked -- -D warnings
cargo test -p ironside-reactivity -p ironside-core -p ironside-kernel -p ironside-engine -p ironside-widget -p ironside-protocol --target wasm32-wasip2 --locked
cargo test -p ironside-kernel --features async-handle --target wasm32-wasip2 --locked
cargo test --workspace --locked
cargo build -p ironside-ui --examples --locked
```

发版演练与正式发布统一通过内置 CLI：

```bash
cargo release <version> --dry-run
cargo release <version> --push
```
