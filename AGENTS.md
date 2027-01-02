<!-- HIGHEST PRIORITY RULE -->

## 🔴 语言规则（最高优先级）

**必须用简体中文回答所有问题，无例外。**

- 代码注释可以用英文
- 所有解释、分析、建议必须是中文
- 即使用户用英文提问，也用中文回答

## 🔴 文件组织、命名与模块化硬规范（最高优先级红线）

**所有 `crates/**/src/**/*.rs` 的新建、拆分与重构必须严格遵守以下硬性红线（完整细则见 `.agents/rules/ironside-architecture.md` 第 2 节与 `.agents/rules/web-architecture.md`）：**

1. **严格 ≤ 500 行**：任何手写生产源文件严禁超过 500 行；逼近或超过时必须按「高内聚、低耦合」拆为同功能子目录模块。
2. **零 `A/A.rs` 模块套娃**：严禁子文件与父目录同名或使用 `#[allow(clippy::module_inception)]`（同时避免 crate 根目录下再套同名子目录）。
3. **禁止重复父目录前缀/后缀**：子文件只描述当前目录上下文中的职责角色（如 `pickers/{color,date}.rs`，严禁 `pickers/color_picker.rs`）。
4. **领域子目录收敛、禁止同前缀平铺**：同一职责的多文件必须收敛进独立子目录（`<module>/mod.rs` + 子文件），严禁在父目录平铺多个同前缀文件（如 `gesture.rs` + `gesture_arena/` 应收敛为 `gesture/{mod,recognizer,arena,physics,tests}.rs`）。
5. **测试归位、严禁 `#[path = "..."]`**：子目录模块的单元测试统一放进该子目录内部的 `tests.rs`；仅单文件模块的伴生测试命名为同级 `<file>_tests.rs`；避免在接近 400 行的生产文件末尾继续堆积内联 `#[cfg(test)] mod tests`；全仓严禁 `#[path = "..."]`。
6. **规则与技能单一真源**：仓库规则放 `.agents/rules/*.md`（软链至 `.claude/rules/`）；公开 Skills 放 `skills/<name>/`（软链至 `.agents/skills` 与 `.claude/skills`）。
7. **声明式界面首选 `rsx!`**：在示例、业务视图或控件组合中编写声明式 UI 时，**优先使用 `ironside-widget-macros` 提供的 `rsx!` 过程宏**（经 `ironside::prelude::*` 或 `ironside_widget::rsx!` 直接导出），零运行期开销直编译为原生控件树。

> 每次修改完 `crates/` 代码，提交前必须核查行数与结构红线（`<= 500` 行、零 `module_inception`、零 `#[path]`）。

## 🔴 核心架构边界与职责红线（最高优先级）

**所有新增能力立项、Crate 拆分、平台接入、控件增删与 DevTools 设计必须严格遵守 `.agents/rules/ironside-scope-and-boundaries.md`：**

1. **三条裁判法则**：OS/硬件耦合能力与引擎原语（如 `Sticky`、滚动条、字体/排版/SVG/图像、虚拟化、懒加载、输入/手势/IME、完整 `WindowInsets`/`SafeArea`/`SystemBars`/窗口/显示/OS 服务）必须由框架提供；**上层 UI 模板（骨架屏、`AdSlot`、`BentoGrid` 等）、网络协议（HTTP/SSE 流）与业务 SDK 严禁进入核心框架**。
2. **反过度碎片化与按 OS 拆后端**：禁止拆碎 `ironside-core`，禁止把强耦合平台抽象拆成孤立微包；已完成 P0（`ironside-core::system_ui`）、P2（引擎级 `Position::Sticky`）、`crates/extras/updater` 独立剥离与 `ironside-widget` `extra-*` 特性隔离；后续目标演进方向为按 OS 物理拆分平台后端（`platform/{core,macos,windows,linux,ios,android,harmonyos}`）并将重型组件（`markdown`/`editor`/`dock`/`charts`）归入 `crates/extras/*`。
3. **DevTools 零残留与探针分离**：支持全功能类浏览器 Inspector（LayoutTree / SemanticTree / Performance / Console+ActionLog / Reactivity / Cache / Storage / Network），但必须严格隔离于 Layer 5 + `#[cfg(feature = "debug")]`（Release 零残留），且应用层 Network/Storage 仅通过观测 Provider Trait 接入，绝不倒逼核心引入 HTTP/ORM 依赖。

## 🧭 新 Session 启动流程（跨 Agent 统一协议）

无论使用哪款 Coding Agent（Antigravity、Claude Code、Codex、Cursor 等），开启新会话后按以下顺序建立上下文：

1. **`AGENTS.md`**（本文件）：先遵守语言红线、核心架构边界红线与通用编码行为准则。
2. **`CONTEXT.md`**：必读，快速获取项目纯原生七端定位、22-crate 五层架构、当前进度与质量门禁。
3. **`.agents/rules/` 与 `.agents/skills/`**：改 Rust 代码必读 `.agents/rules/ironside-architecture.md` 与 `.agents/rules/ironside-scope-and-boundaries.md`；改官网文档站读 `.agents/rules/web-architecture.md`；涉及 CLI/MCP/架构任务按需读对应 Skill。
4. **`docs/`（按需下钻，禁止全量盲读）**：核对术语看 `GLOSSARY.md`，核对平台能力看 `FEATURE_MATRIX.md`，遇到工程坑查 `docs/avoiding-pitfalls-guide/`（历史 ADR 已于 `3856a9a` 归档，可按需通过 git 历史查阅）。
5. **会话收尾沉淀**：凡产出重要架构决策（新 ADR）、核心功能落地、平台能力状态升级、红线或门禁变化等关键里程碑时，务必在收尾前评估并同步更新 `CONTEXT.md`，确保跨 Session / 跨 Agent 不丢上下文。

# AGENTS.md

Guidance for agents working in this repository.

## AI agent 行为准则

# [CLAUDE.md](https://github.com/forrestchang/andrej-karpathy-skills/blob/main/CLAUDE.md)

Behavioral guidelines to reduce common LLM coding mistakes. Merge with project-specific instructions as needed.

**Tradeoff:** These guidelines bias toward caution over speed. For trivial tasks, use judgment.

## 1. Think Before Coding

**Don't assume. Don't hide confusion. Surface tradeoffs.**

Before implementing:

- State your assumptions explicitly. If uncertain, ask.
- If multiple interpretations exist, present them - don't pick silently.
- If a simpler approach exists, say so. Push back when warranted.
- If something is unclear, stop. Name what's confusing. Ask.

## 2. Simplicity First

**Minimum code that solves the problem. Nothing speculative.**

- No features beyond what was asked.
- No abstractions for single-use code.
- No "flexibility" or "configurability" that wasn't requested.
- No error handling for impossible scenarios.
- If you write 200 lines and it could be 50, rewrite it.

Ask yourself: "Would a senior engineer say this is overcomplicated?" If yes, simplify.

## 3. Surgical Changes

**Touch only what you must. Clean up only your own mess.**

When editing existing code:

- Don't "improve" adjacent code, comments, or formatting.
- Don't refactor things that aren't broken.
- Match existing style, even if you'd do it differently.
- If you notice unrelated dead code, mention it - don't delete it.

When your changes create orphans:

- Remove imports/variables/functions that YOUR changes made unused.
- Don't remove pre-existing dead code unless asked.

The test: Every changed line should trace directly to the user's request.

## 4. Goal-Driven Execution

**Define success criteria. Loop until verified.**

Transform tasks into verifiable goals:

- "Add validation" → "Write tests for invalid inputs, then make them pass"
- "Fix the bug" → "Write a test that reproduces it, then make it pass"
- "Refactor X" → "Ensure tests pass before and after"

For multi-step tasks, state a brief plan:

```
1. [Step] → verify: [check]
2. [Step] → verify: [check]
3. [Step] → verify: [check]
```

Strong success criteria let you loop independently. Weak criteria ("make it work") require constant clarification.

---

**These guidelines are working if:** fewer unnecessary changes in diffs, fewer rewrites due to overcomplication, and clarifying questions come before implementation rather than after mistakes.

> ⚠️ Reminder: Always respond in Simplified Chinese.

## 🔴 核心红线（防呆备忘）

- **必须用简体中文回答所有问题。**

## Agent skills

### Issue tracker

Issue 与 spec 以 markdown 文件存放在本仓库 `.scratch/<feature>/` 下。See `docs/agents/issue-tracker.md`.

### Triage labels

使用 5 个默认角色标签（needs-triage / needs-info / ready-for-agent / ready-for-human / wontfix），记录在 issue 文件的 `Status:` 行。See `docs/agents/issue-tracker.md`.

### Domain docs

Single-context：根目录 `GLOSSARY.md` + Git 历史归档 ADR（`3856a9a` 前位于 `docs/adr/`）。See `docs/agents/domain.md`.

### Xcode tooling

Apple 平台（iOS / macOS）Xcode Skills 分档适配、Xcode CLI 与 `xcrun mcpbridge` 接入规范。See `docs/agents/xcode-tooling.md`.

### HarmonyOS tooling

HarmonyOS（DevEco / ArkUI / N-API）Skills 分档、`devecocli` / `hdc` / `hvigorw` / `is` CLI 与 `deveco-mcp` / `is mcp` 接入规范。See `docs/agents/harmonyos-tooling.md`.

### Android tooling

Android 平台（模拟器 / 真机）调试 Skills、ADB/设备驱动 CLI 与 MCP 工具链适配规范。See `docs/agents/android-tooling.md`.
