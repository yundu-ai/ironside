# 01: 核心无障碍投影、稳定节点 ID、增量差分与跨端 DTO 契约

**What to build:** 在保持第 2 层 `ironside-core` 零图形、零窗口、零 AccessKit 重依赖的前提下，将 `crates/core/src/a11y.rs` 演进为模块化 `crates/core/src/a11y/`，实现基于 **SemanticKey** 的稳定 `A11yNodeId`、完整 8 大语义族与原生 **Approval** / **MediaTrack** / **VectorGraphic** 确定性投影、最小增量差分 `AccessibilityTreeUpdate`，以及面向阶段 3B 移动端与鸿蒙的平台无关可序列化 DTO（含可选 JSON Schema Draft 2020-12 导出）。

**Blocked by:** None

**Status:** done

## 实现范围

- [x] 在 `crates/core/src/geometry.rs` 为 `Rect<T>` 派生 `Serialize`、`Deserialize` 与 `#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]`，保持 `ironside-core` 零新增外部依赖
- [x] 将 `crates/core/src/a11y.rs` 拆分为 `crates/core/src/a11y/{mod,projection,diff,dto,tests}.rs`（各文件 ≤ 500 行，维持 `ironside_core::a11y` 原有公共导出兼容）：
  - 引入基于 **SemanticKey** 确定性 64-bit 哈希（FNV-1a 非零 + 建树期线性探测避碰）的稳定 `A11yNodeId(pub u64)`，消除 `SemanticTreeBuilder` 重建导致临时 `NodeId` 漂移引发的焦点抖动
  - 扩展 `Role` 与 `State`（补齐 `Heading`/`Paragraph`/`Code`/`Blockquote`/`Status`/`Alert`/`Video`/`Audio`/`GraphicsObject`/`Canvas`/`Disclosure`/`Meter`/`SpinButton`、`busy`、`live_region: LiveRegionPoliteness`、`heading_level: Option<u8>` 与 `supported_actions: Vec<A11yActionKind>`）
- [x] 在 `projection.rs` 实现 `AccessibilityTree::project(...)` 确定性投影（单一真相源，零平行无障碍状态）：
  - 完整映射全部 59 个 `SemanticRole`（8 大标准语义族），保留 `from_semantic_tree` 兼容快捷入口
  - `Video`/`Audio`/`MediaTrack` 融合 `MediaMetadata::fallback_summary` 与当前时间轴命中的 WebVTT 字幕摘要（活跃字幕轨道赋予 `LiveRegionPoliteness::Polite`）；`VectorGraphic` 融合 `title`、`description` 与具名图元摘要
  - 当 `pending_approvals` 或 `last_notice` 非空时，按保留命名空间 `_ironside/approvals`（`LiveRegionPoliteness::Assertive`，含 `approval:{id}/approve` 与 `approval:{id}/reject` 按钮）与 `_ironside/notice`（`Polite`）挂载合成子树
- [x] 在 `diff.rs` 实现确定性增量差分 `AccessibilityTree::diff(prev, next) -> AccessibilityTreeUpdate`：
  - 首次投影或根变更输出全量；增量仅含新增/字段变更节点（含 `children` 变更父节点）与 `removed_nodes`，保证无孤儿节点且被移除节点不出现在 `updated_nodes`
  - 跟踪 `focus_changed` / `focus_id` 与 `live_announcements: Vec<LiveAnnouncement>`；全无变化时 `is_empty() == true` 短路
- [x] 在 `dto.rs` 定义平台无关、受 `#[serde(deny_unknown_fields)]` 约束的 `A11ySnapshotDto`、`A11yTreeUpdateDto`、`A11yNodeDto`、`A11yActionRequestDto`、`A11yActionKind` 与 `A11yActionPayload`，并在 `crates/protocol` 注册 Draft 2020-12 Schema 导出

## 架构边界与关键文件

- **五层依赖红线**：`crates/core` 严禁引入 `accesskit`、`winit`、`taffy` 或任何平台绑定，仅复用既有 `serde`/`serde_json` 与可选 `schemars`
- **重点锚定文件**：
  - `crates/core/src/geometry.rs`、`crates/core/src/a11y/{mod,projection,diff,dto,tests}.rs`
  - `crates/core/src/semantic/{roles,node,media,tree}.rs`、`crates/core/src/agent/governance.rs`
  - `crates/protocol/tests/semantic_and_schema_contracts.rs`（同步对齐 `Video` 节点映射至 `Role::Video` 并新增 DTO Schema 校验）

## 验收与测试标准

- [x] 单元测试验证：相同 **SemanticKey** 跨不同 `SemanticTreeBuilder` 顺序与列表删首项后 `A11yNodeId` 保持恒定；哈希碰撞探测确定性且无冲突
- [x] 单元测试验证：8 大语义族全量角色、`MediaTrack` 当前字幕、`VectorGraphic` 标题/描述、原生 **Approval** 面板与 `LiveRegionPoliteness` 投影准确；增量差分满足无孤儿、最小变更集与空帧短路
- [x] `crates/protocol` 契约测试验证 `A11ySnapshotDto`、`A11yTreeUpdateDto` 与 `A11yActionRequestDto` 全部通过 JSON Schema Draft 2020-12 meta-schema 与真实实例校验并拒绝未知字段

## 门禁清单

- [x] `cargo fmt --all -- --check`
- [x] 本机、Linux（`x86_64-unknown-linux-gnu`）与 Windows（`x86_64-pc-windows-msvc`）三目标 `cargo clippy --workspace --all-targets --locked -- -D warnings`
- [x] `cargo test --workspace --locked` 且新增与修改生产源文件严格 ≤ 500 行

## Comments
