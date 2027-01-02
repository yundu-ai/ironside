---
name: ironside-architecture
description: Ironside 二十二包 Cargo Workspace（render/* 与 extras/* 分组）的五层单向依赖架构、功能模块划分、文件行数红线与测试门禁规范。在修改或新增 crates/ 下任何 Rust 代码时遵守。
---

# Ironside Rust 架构与编码规范（`crates/`）

## 1. 二十二包 Workspace（`render/*` 与 `extras/*` 分组）与五层单向依赖

`crates/` 采用按功能域组织的 Cargo Workspace：通用 crate 位于 `crates/<crate>` 顶层，渲染后端家族统一收敛在 `crates/render/{gpu,pdf,embedded,software,terminal}`（ADR-0045），可选重型生态包归入 `crates/extras/*`（如 `crates/extras/updater`）。根 `Cargo.toml` 显式列出顶层成员并包含 `members = ["crates/render/*", "crates/extras/*"]`。所有 Crate 严格遵守自上而下的五层单向依赖（详见 ADR-0013、ADR-0014、ADR-0015、ADR-0019、ADR-0020、ADR-0029 与 ADR-0045），严禁下层反向依赖上层，第 4 层各后端、平台、控件库、插件、更新器与协议层之间严禁横向依赖：

1. **第 1 层 — 独立响应式内核与零依赖调试原语**：
   - `crates/reactivity`（`ironside-reactivity`）：默认零外部依赖、零内部依赖（仅开启 `debug` 时依赖 `ironside-debug`），按 ADR-002 可独立分发使用；提供 `Signal`、`ReadSignal`、`WriteSignal`、`Memo`、`Effect`、`Scope`、`batch` 与订阅管理。
   - `crates/debug`（`ironside-debug`）：零外部依赖、零内部依赖，提供 Debug Event 模型、Debug Sink trait、线程本地有界环形缓冲与零残留埋点宏（ADR-0019）。
2. **第 2 层 — 共享核心协议层（`crates/core` / `ironside-core`）**：
   - 极简纯数据依赖（仅序列化基础类型；JSON Schema 导出通过可选 `schema` feature 隔离），按功能划分为子模块：`types`、`geometry`、`style`、`theme`、`viewport`、`system_ui`、`component`、`widget`、`scene`、`render`、`text`、`rich_text`、`i18n`、`a11y`、`semantic`、`agent`、`native_control`、`native_island`、`os_capabilities`、`hardware`。
   - 仅承载纯数据结构、样式值类型、统一 `Semantic Tree` 与 8 大标准语义族、`Actor`/`Action`/`Revision`/`EditLease`/`Capability`/`Approval` 协议、组件/Widget 协议、`RenderScene` 与 `Renderer` trait，禁止引入 Taffy、wgpu、winit、crossterm 或异步网络运行时等重依赖。
3. **第 3 层 — 双核心运行时层**：
   - `crates/kernel`（`ironside-kernel`）：Sans-I/O 无头确定性 `Agent Kernel`、`KernelApp`、`Semantic Tree` 观测与增量补丁、`Action` 管线、乐观并发、`EditLease`、`Capability` 策略、`Approval` 状态机与 `Action Log` 存储抽象；零图形、零窗口、零终端、零网络依赖，异步 `KernelHandle` 通过可选 feature 提供且不绑定特定异步运行时。
   - `crates/engine`（`ironside-engine`）：单向依赖 `ironside-core`、`ironside-reactivity`、`ironside-kernel` 与 `taffy`，负责 `runtime/`（组件挂载、差分重建、焦点与事件冒泡）、`layout/`（Taffy 样式映射、增量同步、半开区间 `Hit Test` 与共享 `SceneBuilder`）以及 `memory_renderer.rs`。
4. **第 4 层 — 平台、渲染后端、控件库、插件与外部规范协议层（彼此零横向依赖）**：
   - `crates/platform`（`ironside-platform`）：仅依赖 `ironside-core`、`winit` 与平台绑定（macOS `objc2-app-kit`），提供窗口事件、Surface 与 Native View Island 宿主。
   - `crates/render/gpu`（`ironside-render-gpu`）：仅依赖 `ironside-core`、`ironside-engine`、`wgpu` 与 `cosmic-text`（含独立渲染线程、磁盘 `PipelineCache`、`ExternalTextureHandle`、`NV12`/`P010` 着色器与移动 CJK 字体发现）。
   - `crates/render/software`（`ironside-render-software`）：仅依赖 `ironside-core`、`ironside-engine`、`tiny-skia` 与 `cosmic-text`，提供纯 Rust CPU 软件光栅化兜底与帧间局部脏区增量重绘（ADR-0029）。
   - `crates/render/pdf`（`ironside-render-pdf`）：仅依赖 `ironside-core`，提供可选纯 Rust 分页矢量 PDF 1.4 渲染与原生打印接缝（ADR-0039）。
   - `crates/render/embedded`（`ironside-render-embedded`）：默认 `#![no_std]` 零外部依赖（可选 `scene` 仅单向依赖 `ironside-core`），承载嵌入式 MCU 第七生产目标像素编码、O(1) RLE、COBS+CRC-32 `BinaryV1` 硬件预览帧协议、`EmbeddedDisplaySink` 与轻量本地光栅器（ADR-0044）。
   - `crates/render/terminal`（`ironside-render-terminal`）：仅依赖 `ironside-core`、`ironside-engine`、`crossterm` 与 `unicode-width`。
   - `crates/widget`（`ironside-widget`）：仅依赖 `ironside-core`、`ironside-reactivity`、`ironside-kernel`、`ironside-engine`、`serde_json` 与其伴生编译期过程宏包 `ironside-widget-macros`（按 ADR-0015 决策 6 豁免第 4 层横向依赖规则），承载标准控件库（`controls/`）与 `Semantic Tree` 默认渲染映射（`semantic_surface/`）。
   - `crates/widget-macros`（`ironside-widget-macros`）：声明式界面过程宏（`proc-macro = true`），仅依赖编译期 `proc-macro2`/`quote`/`rstml`/`syn`，零 Ironside 运行时依赖；**编写声明式界面优先推荐使用其提供的 `rsx!` 过程宏**（同步提供 `ui!` 块宏）。
   - `crates/plugins`（`ironside-plugins`）：插件宿主协议（`api`）、清单解析（`manifest`）与运行时（`runtime`），复用 `ironside-core` 统一 `Capability` 契约。
   - `crates/protocol`（`ironside-protocol`）：单向依赖 `ironside-core` 与 `ironside-kernel`，统一承载 JSON Schema Draft 2020-12 契约校验、JSON-RPC 2.0 本地 IPC、MCP 适配器与标准化无头 CLI 协议适配。
   - `crates/extras/updater`（`ironside-updater`）：独立可选的桌面安全自动更新包（Ed25519 + SHA-256 + `rustls` HTTPS + 原子替换回滚），从 `ironside-platform` 彻底剥离以保证核心平台层零 TLS/更新器依赖。
5. **第 5 层 — 应用门面与工程工具层**：
   - `crates/ironside`（`ironside`）：可发布的顶层轻量单包入口（`ironside::prelude::*`、卫生宏 `rsx!`、`IronsideApp`、`run_window`、`AppBuilder`、`DesktopSession`、`HeadlessSession`，默认桌面开启 `a11y-accesskit` 且保留 `Platform Slice` 裁剪），仅装配已发布的 Layer 1–4 crates，严禁依赖任何 `publish = false` 的内部包（ADR-0052）。
   - `crates/ui`（`ironside-ui`）：仓内展示与吃狗粮门面（`publish = false`），提供 `DesktopHost`、`AppController`、`Daypulse`、`Gallery`、`TodoApp` 与跨端示例（`examples/`）。
   - `crates/devtools`（`ironside-devtools`）：可发布的调试 Sink、Perfetto Trace 导出、时间旅行回放、本地发现、7 面板回环 Web DevTools 服务端与 `ironside-inspector` TUI/CLI（ADR-0019）。
   - `crates/cli`（`ironside-cli`，二进制名 `is`）：可发布的纯 Rust 统一 CLI（`clig.dev`）与 MCP `2026-07-28` 开发者服务端（`is mcp`，ADR-0020）；仅依赖已发布 crate，严禁依赖 `ironside-ui`。
   - `crates/testing`（`ironside-testing`）：生产隔离的无头 `TestHarness`、跨后端视觉黄金矩阵、属性模糊测试与公开性能基准套件（`publish = false`）。
   - `crates/xtask`（`ironside-xtask`）：零外部依赖的发布、审计与本地 CI 门禁 CLI（`cargo release` / `cargo gate:*` / `cargo xtask audit`，`publish = false`）。

## 2. 文件组织、命名与模块化硬规范

文件夹名称已经确立了模块与领域的命名空间，所有 `crates/**/src/**/*.rs` 必须遵守以下硬性规则（与 `web-architecture.md` 保持一致）：

1. **生产源文件行数硬红线（严格 ≤ 500 行）**：
   - `crates/**/src/**/*.rs` 中任何手写生产源文件严禁超过 500 行；超过时必须按「高内聚、低耦合」原则拆分为同功能子目录模块（例如 `renderer/{mod,pipeline,encode,present}.rs`、`text/{mod,measurer,shaping_cache,atlas}.rs`、`cell/{mod,tests}.rs`、`todo_app/{mod,state,widgets}.rs`）。
2. **禁止 `A/A.rs` 模块套娃（零 `clippy::module_inception`）**：
   - 子目录内的文件严禁与父目录同名或使用 `#[allow(clippy::module_inception)]`（同时避免 crate 根目录下再套同名子目录，如 `crates/kernel/src/pipeline/` 而非 `crates/kernel/src/kernel/`）。
   - 核心实现直接置于 `<module>/mod.rs`，或按职责命名为具象角色名（如 `component/traits.rs`、`scene/types.rs`、`style/properties.rs`、`widget/model.rs`、`runtime/state.rs`）。
3. **禁止重复父目录前缀或后缀**：
   - 子文件只描述当前目录上下文中的职责角色，严禁重复父目录名作为前缀或后缀：
     - 正例：`pickers/{color,date}.rs`、`mobile_bridge/{input,kernel,lifecycle}.rs`、`controls/layout/panels.rs`、`controls/overlay/modals.rs`
     - 反例：`pickers/color_picker.rs`、`mobile_bridge/input_ffi.rs`、`controls/layout_controls.rs`、`controls/overlay_controls.rs`
4. **领域子目录收敛与禁止同前缀平铺**：
   - 同一职责的多文件必须收敛进独立子目录（`<module>/mod.rs` + 子文件），禁止在父目录平铺多个带相同前缀的文件（如已收敛的 `app_controller/mobile/{mod,input,physics}.rs`、`semantic/media/{mod,provider}.rs`、`semantic_surface/widgets/media.rs`）。
   - 控件库等大型集合目录（如 `crates/widget/src/controls/`）按高内聚功能域分目录组织（`app_chrome/`、`charts/`、`code_editor/`、`data/`、`feedback/`、`forms/`、`layout/`、`native_slots/`、`navigation/`、`overlay/`、`pickers/`、`rich_content/`、`table/`、`text_input/`），并通过父级 `mod.rs` 统一 `pub use` 保持对外扁平 API 稳定。
5. **测试文件归位与严禁 `#[path = "..."]`**：
   - 子目录模块的单元测试必须放进该子目录内部的 `tests.rs`（在 `mod.rs` 中声明 `#[cfg(test)] mod tests;`），严禁将已有子目录的测试文件留在父目录（如 `controls/text_input/tests.rs`、`window_control/tests.rs`）。
   - 仅单文件模块的伴生测试命名为同级 `<file>_tests.rs`，全仓严禁使用 `#[path = "..."]` 属性。
6. **规则与技能真源**：
   - 仓库级 Agent 规则统一放在 `.agents/rules/*.md`，并通过相对路径软链接（`../../.agents/rules/<name>.md`）挂载到 `.claude/rules/`。
   - 公开 Agent Skills 统一放在根目录 `skills/<name>/`（遵循 `agentskills.io/specification`），并通过相对路径软链接（`../skills`）挂载到 `.agents/skills` 与 `.claude/skills`。

## 3. 提交前必跑质量门禁

优先通过内置零外部依赖编排器 `cargo gate:*`（`.cargo/config.toml` → `ironside-xtask`）在本地一键复刻 `.github/workflows/ci.yml` 与 `.github/workflows/web.yml` 全套门禁（自动注入 `CARGO_INCREMENTAL=0` / `CARGO_PROFILE_DEV_DEBUG=0`，支持 `--json`、`--dry-run`、`--skip-android`）；完整全仓命令清单统一维护于 [`docs/COMMANDS.md`](../../docs/COMMANDS.md)：

```bash
cargo gate:crates      # 对应 ci.yml `check`（fmt / xtask audit / macOS+Linux+Windows+WASM Clippy / 最小依赖树 / WASM+全工作区+7 项可选特性测试 / 示例 / bindgen / 移动离线契约）
cargo gate:docs        # 对应 ci.yml `docs-check`
cargo gate:native      # 对应 ci.yml `native-desktop`（平台全特性 / GPU+Software / budget / debug_mode_e2e / macOS iOS Sim 静态库）
cargo gate:android     # 对应 ci.yml `android-check`（自动探测 ANDROID_HOME/NDK + APK/AAR）
cargo gate:web         # 对应 web.yml `web`（apps/web: typecheck / test / build，本地额外执行 oxlint）
cargo gate             # 完整复刻 ci.yml（docs + crates + native + android）
cargo gate:all         # 完整全仓门禁（ci.yml + web.yml）
```

如需拆步排查，可按以下原子命令执行：

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
# 平台门控代码（Linux/Win32 Native Island 等）在 macOS 本机不参与编译，必须交叉检查：
cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
# 结构与红线自检（≤ 500 行、零 module_inception、零 #[path]）
python3 -c 'import pathlib; bad=[(sum(1 for _ in p.open("rb")), str(p)) for p in sorted(pathlib.Path("crates").glob("**/src/**/*.rs"))]; assert not [x for x in bad if x[0]>500], bad'
! grep -rn "module_inception\|#\[path" crates/*/src/ crates/render/*/src/ crates/extras/*/src/
# 纯原生六端零 Web DOM/WebView 与无头 WASI 门禁（ADR-0024 / ADR-0026；浏览器调试宿主仅在显式 `--features wasm-debug-host` 下编译）：
cargo clippy -p ironside-reactivity -p ironside-debug -p ironside-core -p ironside-kernel -p ironside-engine -p ironside-widget -p ironside-widget-macros -p ironside-protocol --target wasm32-unknown-unknown --locked -- -D warnings
cargo clippy -p ironside-reactivity -p ironside-debug -p ironside-core -p ironside-kernel -p ironside-engine -p ironside-widget -p ironside-widget-macros -p ironside-protocol --target wasm32-wasip2 --locked -- -D warnings
cargo clippy -p ironside-render-software --target wasm32-unknown-unknown --locked -- -D warnings
cargo clippy -p ironside-render-terminal --target wasm32-unknown-unknown --locked -- -D warnings
cargo clippy -p ironside-render-terminal --target wasm32-wasip2 --locked -- -D warnings
cargo clippy -p ironside-ui --target wasm32-unknown-unknown --locked -- -D warnings
cargo clippy -p ironside-ui --features wasm-debug-host --target wasm32-unknown-unknown --locked -- -D warnings
cargo run -p ironside-xtask --locked -- bindgen --check
cargo test -p ironside-reactivity -p ironside-core -p ironside-kernel -p ironside-engine -p ironside-widget -p ironside-protocol --target wasm32-wasip2 --locked
cargo test -p ironside-kernel --features async-handle --target wasm32-wasip2 --locked
! cargo tree -p ironside-ui --edges normal --locked | grep -Eq "(web-sys|wasm-bindgen|js-sys|wry) "
! cargo tree -p ironside-ui --no-default-features --features bitmap --edges normal --locked | grep -Eq "(winit|web-sys|wasm-bindgen|js-sys|wry) "
# 最小无 winit 特性与 Debug Mode 门禁：
cargo check -p ironside-platform --no-default-features --locked
cargo check -p ironside-ui --no-default-features --features bitmap --locked
cargo test --workspace --locked
cargo test -p ironside-ui --features debug --locked
cargo build -p ironside-ui --examples --locked
```

发版演练与正式发布统一通过内置 CLI：

```bash
cargo release <version> --dry-run
cargo release <version> --push
```
