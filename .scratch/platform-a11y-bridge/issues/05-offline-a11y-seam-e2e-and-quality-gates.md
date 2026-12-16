# 05: 离线无障碍协议测试 Seam 端到端回归与全量门禁

**What to build:** 在无需启动真实操作系统读屏软件（VoiceOver / NVDA / Orca）或图形窗口的离线环境中，落地覆盖三条端到端无障碍测试 Seam 的集成测试套件，并完成默认特性与 `--features a11y-accesskit` 双组合下的全量工程质量门禁验证。

**Blocked by:** `04: DesktopHost、WinitHost 生命周期接入与 AppController 移动端钩子`

**Status:** ready-for-agent

## 实现范围

- [ ] 新增离线端到端集成测试 `crates/ui/tests/a11y_bridge_e2e.rs`（严格 ≤ 500 行，按需拆分辅助模块），覆盖以下三条完整测试 Seam：
  - **Seam ① — 8 大语义族全量投影、真实布局几何与 AccessKit 结构完整性**：
    - 构造包含全部 8 大语义族、带活跃 WebVTT 字幕的 **MediaTrack** 音视频节点、含标题/描述/具名图元的 **VectorGraphic** 以及挂起 **Approval** 面板的 **KernelApp**
    - 经 `KernelSurface` → `DesktopApp`（真实 Taffy `LayoutTree` + `CosmicTextMeasurer`）产出带非零 **Computed Geometry** 的 `AccessibilityTree` 与 `AccessibilityTreeUpdate`
    - 在 `#[cfg(feature = "a11y-accesskit")]` 下通过 `to_accesskit_update` 生成真实 `accesskit::TreeUpdate`，递归校验根节点可达性、零孤儿节点、父子引用一致性、HiDPI `scale_factor` 物理矩形换算，以及变更单节点时的最小增量约束
  - **Seam ② — 焦点迁移、防抖动稳定 ID 与高风险 `Approval` 实时播报**：
    - 在 `TodoKernelApp` 上移动焦点并删除列表首条待办，断言剩余条目 `A11yNodeId` 绝对稳定不变、增量仅包含移除条目与更新后的列表容器，杜绝读屏软件焦点抖动
    - 由 AI Agent 派发高风险 `todo.delete` 触发挂起 **Approval**，同步刷新后断言增量新增 `_ironside/approvals` 子树并产生 `LiveRegionPoliteness::Assertive` 审批播报记录
  - **Seam ③ — 模拟读屏操作回放端到端驱动真实 `TodoKernelApp`（含 `AppController` 路径）**：
    - 通过 `MockAccessibilityHost` + `DesktopApp`（及 `AppController` 移动端钩子）按序回放读屏操作：`Focus("todo/input")` → 验证内核持有 **EditLease** 且并发 AI Agent 写冲突返回 `LeaseConflict` → `SetValue("买牛奶")` 写入草稿 → `Click("todo/input")` 触发 `todo.add` → `Click("todo/list/item:1/toggle")` 触发 `todo.toggle` → AI Agent 触发高风险 `todo.delete` 挂起后回放 `Click("_ironside/approvals/approval:1/approve")` 完成审批裁决
    - 在 `#[cfg(feature = "a11y-accesskit")]` 下额外经 `accesskit::ActionRequest` → `from_accesskit_action` → `DesktopApp::dispatch_a11y_action` 跑通真实 AccessKit 请求解码闭环
    - 断言每步操作均单调推进 **Revision**、最终状态与 **Semantic Tree** 一致，且 **Action Log** 精确记录人类 **Actor**（`Actor::human("local-user").with_session("a11y")`）与审批裁决审计条目
- [ ] 在 `crates/protocol/tests/semantic_and_schema_contracts.rs` 补齐真实运行时导出 `A11ySnapshotDto` / `A11yTreeUpdateDto` / `A11yActionRequestDto` 的 JSON Schema Draft 2020-12 双向校验回归

## 架构边界与关键文件

- **离线零依赖测试保证**：所有测试在无显示器、无辅助功能权限、无 TTS 服务的 CI 容器与 macOS/Linux/Windows 本地环境中 100% 确定性通过
- **重点锚定文件**：
  - `crates/ui/tests/a11y_bridge_e2e.rs`
  - `crates/protocol/tests/semantic_and_schema_contracts.rs`

## 验收与测试标准

- [ ] 三条离线测试 Seam 在 `cargo test --workspace --locked` 与 `cargo test --workspace --features ironside-ui/a11y-accesskit --locked` 下全部稳定通过（连续运行无偶发波动）
- [ ] 核验全仓 `crates/*/src/**/*.rs` 所有新增与修改生产源文件严格 ≤ 500 行，无 `#[path = "..."]`，无第 4 层横向依赖或跨层反向依赖

## 门禁清单

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets --locked -- -D warnings`
- [ ] `cargo clippy --workspace --all-targets --features ironside-ui/a11y-accesskit --locked -- -D warnings`
- [ ] `cargo clippy --workspace --all-targets --features ironside-ui/a11y-accesskit --locked --target x86_64-unknown-linux-gnu -- -D warnings`
- [ ] `cargo clippy --workspace --all-targets --features ironside-ui/a11y-accesskit --locked --target x86_64-pc-windows-msvc -- -D warnings`
- [ ] `cargo test --workspace --locked`、`cargo test --workspace --features ironside-ui/a11y-accesskit --locked`、`cargo build -p ironside-ui --examples --locked` 与 `--features a11y-accesskit` 示例构建全部通过

## Comments
