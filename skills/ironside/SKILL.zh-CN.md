[English](SKILL.md) | **简体中文**

# Ironside 框架开发与架构指南

Ironside 是面向人类与 AI Agent 双主体的 Rust-first 跨平台应用与混合渲染框架。官方核心与渲染器不依赖 HTML、CSS、DOM 或 WebView，由无头确定性 **Agent Kernel** 与 **Semantic Tree** 驱动多端 **Renderer**（GPU、Software、Native、Terminal、Embedded）及外部协议接入，覆盖七大原生生产目标（桌面三端、移动双端、鸿蒙与嵌入式 MCU）。

## 核心设计原则

1. **语义优先（Semantic-First）**：通过零界面依赖的 `KernelApp` 定义应用状态、带 JSON Schema Draft 2020-12 契约的 `Action` 处理器以及 `Semantic Tree` 投影；人类在渲染面的交互与 AI Agent 调用统一汇聚为 `Action`。
2. **五层单向依赖**：22 个 Workspace Crate 严格按 5 层自上而下单向依赖，禁止循环依赖，第 4 层各后端、平台、控件、插件与协议包之间零横向依赖（仅 `ironside-widget` 依 ADR-0015 豁免依赖编译期宏包 `ironside-widget-macros`）。
3. **文件规模与目录组织红线**：`crates/**/src/**/*.rs` 中任意生产源文件严格 `≤ 500` 行；多文件职责按领域收敛进独立子目录（`<module>/mod.rs` + 角色命名子文件），禁止 `A/A.rs` 模块套娃、禁止重复父目录前缀/后缀、禁止同前缀平铺，子目录单元测试归位至 `<module>/tests.rs`，严禁使用 `#[path = "..."]`。
4. **发布边界清晰**：任何可发布（publishable）Crate 严禁依赖第 5 层门面 `ironside-ui`；第 1 层 `ironside-reactivity`（默认）与 `ironside-debug` 保持零外部依赖，`ironside-render-embedded` 支持纯 `#![no_std]` 零外部依赖构建。
5. **术语一致性**：严格使用 `GLOSSARY.md` 定义的标准领域词（`Agent Kernel`、`Semantic Tree`、`SemanticKey`、`Action`、`Revision`、`EditLease`、`Capability`、`Approval`、`KernelApp`、`Action Log`、`Embedded Renderer`、`Display Target`、`Hardware Preview Bridge`、`Debug Mode`、`Inspector`）。

## 开发工作流

1. **定位所在层级**：先确认变更属于第 1–5 层中的哪一个 Crate，核对依赖方向与第 4 层零横向依赖规则（详见 [references/architecture-and-layers.md](references/architecture-and-layers.md)）。
2. **语义优先与首选 `rsx!`** ：若新增业务状态或交互，先在 `KernelApp` 中设计 `SemanticKey`、所属 8 大标准语义族、`Action` 契约与 `Capability` 策略，再映射到 `ironside-widget` 或各 `Renderer`（详见 [references/semantic-families.md](references/semantic-families.md)）。编写声明式界面视图时，**优先推荐使用 `ironside-widget-macros` 提供的 `rsx!` 过程宏**（经 `ironside::prelude::*` 与 `ironside_widget::rsx!` 直接导出），零运行期开销直编译为原生 `WidgetNode`/`StyledNode`/`Component` 树。
3. **模块化实现**：确保单个生产源文件 `≤ 500` 行，单元测试置于同级 `tests.rs` 或 `<file>_tests.rs`。
4. **执行全量门禁**：提交前优先运行一键门禁 `cargo gate:crates`（或 `cargo gate:web` / `cargo gate:all`），完整覆盖 `fmt`、`xtask audit`、本机及 Linux/Windows 交叉 `clippy`、`wasm32` 检查、全量 `test` 与示例构建（详见 [references/quality-gates.md](references/quality-gates.md)）。

## 相关技能

- 使用首选的 **`rsx!`** 过程宏编写声明式界面、组件、布局与控件：参阅 `ironside-rsx` 技能。
- 使用 `is` 命令行工具诊断、观测、硬件实时预览、调用或启动开发者 MCP 服务端：参阅 `ironside-cli` 技能。
- 进行 ESP32/MCU 免烧录硬件实时预览、`#![no_std]` `ironside-render-embedded` 与独立固件开发：参阅 `ironside-hardware` 技能。
- 对接 MCP `2026-07-28` 无状态协议、JSON Schema Draft 2020-12 契约、`BinaryV1` 硬件帧协议、Trace 与只读时间旅行回放：参阅 `ironside-protocol` 技能。

## 渐进披露参考资料

- [五层单向依赖与 22 包架构规范](references/architecture-and-layers.md)
- [8 大标准语义族与 Agent Kernel 核心原语](references/semantic-families.md)
- [CI 全量质量门禁命令清单](references/quality-gates.md)
