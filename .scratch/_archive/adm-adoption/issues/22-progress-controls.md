# 22: 进度条、分段进度条与环形进度

**Phase:** 阶段 3：控件库（缺口 5）

**What to build:** 实现进度类控件。

**Blocked by:** 07, 19

**Status:** done

- [x] 线性 Progress（确定/不确定）、分段进度条（多段不同完成度）、环形进度
- [x] `SemanticRole::Progress`/`Meter` 适配与终端降级
- [x] 离线测试：断言 **RenderScene** 中各段几何
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments

### 2026-12-17 完成记录
- 新增 `crates/widget/src/controls/progress.rs`：`ProgressBar`（确定/不确定，支持 `SemanticRole::Progress`/`Meter`）、`SegmentedProgressBar` + `ProgressSegment`（多段独立完成度）、`CircularProgress`（通过 `VectorGraphicData` 圆形轨道 + SVG 弧线绘制，终端自动按 `VectorGraphic` 标题/摘要降级）。
- 新增离线测试 `crates/widget/tests/progress_controls.rs`，验证 `RenderScene` 各段几何尺寸及 `SemanticTree` 投影角色与值。
