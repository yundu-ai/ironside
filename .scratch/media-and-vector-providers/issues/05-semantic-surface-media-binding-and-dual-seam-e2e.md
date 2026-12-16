# 05: 语义面能力协商映射与双 Seam 离线端到端回归

**What to build:** 在第 3 层 `crates/engine/src/semantic_surface/` 接入 `MediaCapabilityMatrix` 与 `MediaTextureRegistry`，为 `VectorGraphic`、`Video`、`Audio` 与 **MediaTrack** 实现按能力自动协商的默认映射（GPU 模式输出 `WidgetNode::VectorGraphic`/`WidgetNode::Image` + 字幕/控制条；无 Provider/无头/终端严格走 `FallbackSummary`），并构建共享媒体+矢量 **KernelApp** 完成离屏 GPU 像素与无 TTY `CellBuffer` 双 Seam 端到端闭环验证。

**Blocked by:** `02: GPU RGBA8 纹理缓存管线与 VectorGraphic 离屏光栅化`, `03: 标准 SVG 子集到 VectorGraphicData 确定性解析转换器`, `04: 媒体播放状态机、离线确定性 SyntheticMediaProvider 与后端扩展入口`

**Status:** done

## 实现范围

- [x] 升级 `crates/engine/src/semantic_surface/mod.rs`（保持既有 `KernelSurface::attach` 源码 100% 向后兼容）：
  - 在 `SemanticViewContext` 增补 `capabilities: MediaCapabilityMatrix`（默认：`terminal()` 对应 `headless_or_terminal()`，`desktop()` 对应 `gpu_without_media_provider()`）与可选 `MediaTextureRegistry`
  - 提供 `KernelSurface::attach_with_media(kernel, actor, metrics, capabilities, textures, overrides)` 装配入口
- [x] 更新 `crates/engine/src/semantic_surface/mapper.rs`（必要时将富媒体默认渲染辅助拆分至 `semantic_surface/media_widgets.rs`，确保单文件严格 ≤ 500 行）：
  - `SemanticRole::VectorGraphic`：`vector_graphic == GpuTexture` 时映射为按 `view_box` 比例定尺寸的 `WidgetNode::VectorGraphic`；`FallbackSummary` 时确定性渲染标题、描述与图元计数摘要（复用 `node.fallback_summary()`）
  - `SemanticRole::Video`：`video == GpuTexture` 且绑定了 `ImageId` 时映射为「`WidgetNode::Image` 视频画面 + 当前命中的 WebVTT 字幕行 + 播放状态/绑定 `ACTION_MEDIA_*` 控制按钮」容器；`FallbackSummary` 时确定性渲染节点标题/描述 + `MediaMetadata::fallback_summary("video")`（含状态、时间戳、总时长与当前命中字幕线索）
  - `SemanticRole::Audio` 与 `SemanticRole::MediaTrack`：统一输出结构化标题/描述、播放状态、轨道摘要及当前时间轴字幕线索与子交互控件
- [x] 在第 5 层 `crates/ui/tests/` 新增双 Seam 端到端集成测试 `media_and_vector_providers_e2e.rs`：
  - 构建包含 SVG 解析 `VectorGraphic` 节点与带双语 WebVTT `MediaTrackData` 轨道的 `Video` 节点的轻量 **KernelApp**，经 **Agent Kernel** 暴露并调度 `ACTION_MEDIA_PLAY`/`PAUSE`/`SEEK`/`SET_VOLUME`/`SELECT_TRACK`
  - 提供同步辅助：将 `SyntheticMediaProvider::poll_video_frame` 产出的脏帧经 `MediaTextureRegistry` 映射为 `ImageId` 并提交给 `GpuRenderer::upload_rgba_texture`

## 架构边界与关键文件

- **单一语义真源跨端投影**：同一 `AgentKernel` 实例同时服务桌面 **GPU Renderer** 与 **Terminal Renderer**，能力差异完全由 `MediaCapabilityMatrix` 决定，业务 **KernelApp** 无需感知具体渲染器
- **重点锚定与新增文件**（全部单文件严格 ≤ 500 行）：
  - 修改：`crates/engine/src/semantic_surface/{mod,mapper}.rs`（必要时拆分 `media_widgets.rs`）
  - 新增：`crates/ui/tests/media_and_vector_providers_e2e.rs`
- **兼容与降级保障**：
  - 既有 `KernelSurface::attach` 签名与行为保持 100% 向后兼容；`TerminalRenderer` 在整个闭环中不触发任何纹理上传、不依赖 `ironside-render-gpu`

## 验收与测试标准

- [x] **Seam ①（离屏 `GpuRenderer::render_to_rgba` 像素回读）**：
  - 断言 SVG 解析后的 `VectorGraphic` 全部支持图元在目标区域渲染出预期 RGBA 颜色，且超出 `view_box` 边界的几何被严格裁剪
  - 经 `AgentKernel::dispatch` 执行 `ACTION_MEDIA_PLAY` + 逻辑时钟 `advance` 与 `ACTION_MEDIA_SEEK` 后同步帧纹理并再次离屏渲染，断言视频区域像素发生确定性变化、画面与 **Semantic Tree** 最新 `current_time_ms` 及字幕一致
- [x] **Seam ②（无 TTY `TerminalRenderer` + `CellBuffer` 断言）**：
  - 将**同一个 `AgentKernel` 实例**以 `MediaCapabilityMatrix::headless_or_terminal()` 附着至 `TerminalRenderer`，断言 `CellBuffer::to_plain_text()` 准确包含矢量图标题/描述、视频标题/描述、当前播放状态与时间戳以及命中的 WebVTT 字幕文本；派发 `ACTION_MEDIA_SEEK` 与 `ACTION_MEDIA_SELECT_TRACK` 后终端输出同步切换对应字幕线索

## 门禁清单

- [x] `cargo fmt --all -- --check`
- [x] `cargo clippy --workspace --all-targets --locked -- -D warnings` 及 `cargo clippy -p ironside-render-gpu --no-default-features --all-targets --locked -- -D warnings`
- [x] `cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings`
- [x] `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`
- [x] `cargo test --workspace --locked`、`cargo build -p ironside-ui --examples --locked` 且全仓生产源文件严格 ≤ 500 行

## Comments
