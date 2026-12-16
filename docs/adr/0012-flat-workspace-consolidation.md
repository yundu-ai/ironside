# ADR-0012: 九包扁平 Cargo Workspace 收敛与模块化约束

## 状态

已批准 - 2026-12-14

## 背景

在完成 POC-1 ~ POC-6 后，仓库一度演化为 12 个分类子目录、21 个 crate（其中 11 个 crate 仅有 1~2 个源文件、44~260 行），而部分后端与示例源文件超过 500 行。这种结构带来了三重维护摩擦：

1. 7 个分类目录下仅有单个 crate，目录层级冗余（翻 4 层才能看到源码）；
2. 细碎的纯数据/协议 crate（`types`、`geometry`、`style`、`component`、`widget`、`scene`、`render`、`text`、`a11y`）导致跨 crate 改动和拓扑发版成本过高；
3. 缺少显式的单文件行数上限与单向依赖治理规则。

## 决策

将仓库按功能域收敛为 **9 个扁平 crate（`members = ["crates/*"]`）**，按严格五层单向依赖组织，仅在“独立零依赖分发”或“隔离重依赖/平台绑定”的真实边界处拆分 crate：

1. **第 1 层**：`crates/reactivity`（`ironside-reactivity`，零外部/内部依赖，继续满足 ADR-002）；
2. **第 2 层**：`crates/core`（`ironside-core`，零外部运行时依赖，收敛 `types` / `geometry` / `style` / `component` / `widget` / `scene` / `render` / `text` / `a11y`）；
3. **第 3 层**：`crates/engine`（`ironside-engine`，收敛 `runtime` / `layout` / `memory_renderer`）；
4. **第 4 层（零横向依赖）**：`crates/platform`、`crates/render-gpu`、`crates/render-terminal`、`crates/plugins`（收敛原 3 个 plugin crate）；
5. **第 5 层**：`crates/ui`（门面与示例）、`crates/xtask`（内置发布 CLI）。

同步在 `.agents/rules/ironside-architecture.md`（并软链至 `.claude/rules/`）固化工程红线：

- 所有生产源文件（`crates/*/src/**/*.rs`）严格 ≤ 500 行；
- 同职责多文件模块归入独立子目录，测试采用同级 `tests.rs` / `<file>_tests.rs`。

## 影响

- 可发布 crate 数量从 14 个收敛至 6 个，打包干跑与 CI 校验耗时减半；
- `v0.2.0` 已发布在 crates.io 的细碎旧包自然停留在 `0.2.0`，自 `v0.3.0` 起统一以 6 个核心 crate 演进；
- 废弃未纳入构建的占位包 `ironside-theme`，待后续主题系统正式落地时以 `ironside-core` 子模块或独立 crate 演进。
