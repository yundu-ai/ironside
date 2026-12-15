---
name: ironside-architecture
description: Ironside 九包扁平 Cargo Workspace 的五层单向依赖架构、功能模块划分、文件行数红线与测试门禁规范。在修改或新增 crates/ 下任何 Rust 代码时遵守。
---

# Ironside Rust 架构与编码规范（`crates/`）

## 1. 九包扁平 Workspace 与五层单向依赖

`crates/` 采用按功能域划分的扁平 Cargo Workspace（`members = ["crates/*"]`），无冗余中间分类目录。所有 Crate 严格遵守自上而下的五层单向依赖，严禁下层反向依赖上层，第 4 层各后端与平台之间严禁横向依赖：

1. **第 1 层 — 独立响应式内核（`crates/reactivity` / `ironside-reactivity`）**：
   - 零外部依赖、零内部依赖，按 ADR-002 可独立分发使用。
   - 提供 `Signal`、`ReadSignal`、`WriteSignal`、`Observer` 与订阅管理。
2. **第 2 层 — 共享核心协议层（`crates/core` / `ironside-core`）**：
   - 零外部运行时依赖，按功能划分为子模块：`types`、`geometry`、`style`、`component`、`widget`、`scene`、`render`、`text`、`a11y`。
   - 仅承载纯数据结构、样式值类型、组件/Widget 协议、`RenderScene` 与 `Renderer` trait，禁止引入 Taffy、wgpu、winit、crossterm 等重依赖。
3. **第 3 层 — 核心引擎层（`crates/engine` / `ironside-engine`）**：
   - 单向依赖 `ironside-core`、`ironside-reactivity` 与 `taffy`。
   - 按功能划分为三大子模块：
     - `runtime/`：组件挂载、差分重建、焦点与事件冒泡调度；
     - `layout/`：Taffy 样式映射、增量同步、半开区间 `Hit Test` 与共享 `SceneBuilder`；
     - `memory_renderer.rs`：纯内存参考渲染器（用于无头验证与契约测试）。
4. **第 4 层 — 平台、渲染后端与插件层（彼此零横向依赖）**：
   - `crates/platform`（`ironside-platform`）：仅依赖 `ironside-core`、`winit` 与平台绑定（macOS `objc2-app-kit`），提供窗口事件、Surface 与 Native View Island 宿主。
   - `crates/render-gpu`（`ironside-render-gpu`）：仅依赖 `ironside-core`、`ironside-engine`、`wgpu` 与 `cosmic-text`。
   - `crates/render-terminal`（`ironside-render-terminal`）：仅依赖 `ironside-core`、`ironside-engine`、`crossterm` 与 `unicode-width`。
   - `crates/plugins`（`ironside-plugins`）：插件宿主协议（`api`）、清单解析（`manifest`）与运行时（`runtime`）。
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
cargo test --workspace --locked
cargo build -p ironside-ui --examples --locked
```

发版演练与正式发布统一通过内置 CLI：

```bash
cargo release <version> --dry-run
cargo release <version> --push
```
