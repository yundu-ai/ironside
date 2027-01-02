# 07: 新建 ironside-widget / ironside-widget-macros 并迁入 semantic_surface

**Phase:** 阶段 1：输入基础（缺口 1、3）

**What to build:** 按 ADR-0015 决策 1 新建第 4 层 `crates/widget`（`ironside-widget`）与 `crates/widget-macros`（`ironside-widget-macros`，空的过程宏骨架），把 `ironside-engine::semantic_surface` 整体迁入 `ironside-widget`。纯迁移，不改行为。

**Blocked by:** None (can start immediately)

**Status:** done

- [x] 新建两个 crate 并加入 workspace 依赖声明，`ironside-widget` 只依赖 core、reactivity、kernel、engine（及 `ironside-widget-macros`、`serde_json`）
- [x] `semantic_surface` 迁入 `ironside-widget`，`ironside-ui` 改为依赖并重新导出；全部现有测试与示例通过
- [x] 同步 `.agents/rules/ironside-architecture.md`（13 包）、ADR-0014 包清单说明、GLOSSARY、`README.md`/`README.zh-CN.md`
- [x] 同步 `apps/web` 文档站中英双语的 crate 清单与可发布包数量，跑通 web 门禁
- [x] 同步 `crates/xtask` 发版拓扑（`xtask` 动态扫描根 `Cargo.toml` 的 `[workspace.dependencies]` 中所有 `ironside-*` 项并由 `cargo publish --workspace` 按拓扑发布，无需改动发布流程）
- [x] `ironside-widget` 的 crates.io 描述说明与 0.2.0 旧包内容不同
- [x] 两个新 crate 在 `wasm32-unknown-unknown` 与 `wasm32-wasip2` 上通过 clippy（ADR-0018 A 档）
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments

### 2026-12-17 完成记录
- 新建第 4 层 `crates/widget`（含 `clippy.toml` `disallowed-methods`、`controls/` 占位与整体迁入的 `semantic_surface/`）和 `crates/widget-macros`（空过程宏骨架）。
- `ironside-ui` 改为依赖并重新导出 `ironside-widget::semantic_surface`。
- 同步 13 包拓扑与 10 个可发布包清单至 `.agents/rules/ironside-architecture.md`、`.github/workflows/ci.yml`、ADR-0014、`GLOSSARY.md`、`README*.md` 与 `apps/web` 中英双语资源及测试。
