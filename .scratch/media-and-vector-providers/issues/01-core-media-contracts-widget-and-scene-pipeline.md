# 01: 核心媒体 Provider 契约、矢量样式属性与 SceneBuilder 管线贯通

**What to build:** 在保持 `ironside-core` 零解码器、零 XML、零图形驱动依赖的前提下，补齐 `VectorPrimitive` 向后兼容的可选绘制样式、`MediaProvider` 纯协议 Trait 与 `MediaFrame`/`MediaCommand` 载荷，并打通 `WidgetNode`/`WidgetKind` → `reconcile`/`layout`/`hit_test`/`SceneBuilder` → `DrawCall::VectorGraphic` 与 `DrawCall::Image` 的共享管线骨架。

**Blocked by:** None

**Status:** done

## 实现范围

- [x] 在 `crates/core/src/style/color.rs` 为 `Color` 派生 `Hash`、`Serialize`、`Deserialize` 与 `#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]`，保持 `ironside-core` 零新增外部依赖
- [x] 在 `crates/core/src/semantic/media.rs` 完成两项向后兼容增量：
  - 为 `VectorPrimitive` 增补带 `#[serde(default, skip_serializing_if = "Option::is_none")]` 的可选绘制属性（`Rect`/`Circle`/`Path`：`fill`/`stroke`/`stroke_width`；`Line`：`stroke`/`stroke_width`；`Text`：`fill`/`font_size`），确保阶段 1 既有 JSON 载荷 100% 反序列化兼容
  - 在 `MediaCapabilityMatrix` 补充 `gpu_with_media_provider()`，完整保留既有 `headless_or_terminal()` 与 `gpu_without_media_provider()`
- [x] 新增 `crates/core/src/semantic/media_provider.rs`（经 `semantic/mod.rs` 公开重导出），定义纯数据与 Sans-I/O 友好协议：
  - `MediaFrame { width, height, pts_ms, rgba }`（构造函数强校验非零尺寸且 `rgba.len() == width * height * 4`）
  - `MediaCommand`（`Play`/`Pause`/`Seek { position_ms }`/`SetVolume { volume, muted }`/`SelectTrack { track_id }`）及 `MediaCommand::from_action(action, params)` 统一解析 `ACTION_MEDIA_*`
  - `MediaProviderError` 与对象安全 `MediaProvider` Trait（`name`、`capabilities`、`open`、`apply_command`、`advance`、`metadata`、`active_cue`、`poll_video_frame`、`close`）
- [x] 在 `crates/core/src/scene/scene.rs` 新增 `DrawCall::VectorGraphic { rect: Rect<f32>, data: Arc<VectorGraphicData> }`，保持既有 `DrawCall::Image` 与 `DrawCall::Path` 签名不变
- [x] 在 `crates/core/src/component/node.rs` 与 `crates/core/src/widget/widget.rs` 新增叶子变体 `WidgetNode::Image` / `WidgetNode::VectorGraphic` 与 `WidgetKind::Image` / `WidgetKind::VectorGraphic(Arc<VectorGraphicData>)`（按需移除 `WidgetKind` 未被依赖的 `Eq` 派生，保留 `PartialEq`）
- [x] 在 `crates/engine` 与第 4 层各 `Renderer` 完成骨架适配：
  - `runtime/reconcile.rs`、`layout/sync.rs`、`layout/hit_test.rs` 按叶子节点处理 `Image` 与 `VectorGraphic`
  - `layout/scene_builder.rs` 将 `WidgetKind::Image` / `WidgetKind::VectorGraphic` 翻译为对应 `DrawCall`（保留背景色与边框矩形发射）
  - `memory_renderer.rs`、`crates/render-terminal/src/renderer/mod.rs`（诊断模式记录降级提示、静默忽略不崩溃）与 `crates/render-gpu/src/renderer/encode.rs`（临时安全跳过，由 Issue 02 落地）完整覆盖 `DrawCall::VectorGraphic`

## 架构边界与关键文件

- **五层依赖红线**：`crates/core` 严格零新增外部依赖，严禁引入解码器、XML 解析器或图形驱动；第 4 层 `crates/render-gpu` 与 `crates/render-terminal` 保持零横向依赖
- **重点锚定文件**：
  - `crates/core/src/style/color.rs`、`crates/core/src/semantic/{mod,media,media_provider}.rs`
  - `crates/core/src/scene/scene.rs`、`crates/core/src/component/node.rs`、`crates/core/src/widget/widget.rs`
  - `crates/engine/src/runtime/reconcile.rs`、`crates/engine/src/layout/{sync,hit_test,scene_builder}.rs`、`crates/engine/src/memory_renderer.rs`
  - `crates/render-terminal/src/renderer/mod.rs`、`crates/render-gpu/src/renderer/encode.rs`
- **兼容性注意**：`VectorPrimitive` 枚举新增可选字段需同步更新 `crates/protocol/tests/semantic_and_schema_contracts.rs` 中的 Rust 结构体字面量，但序列化 JSON 对阶段 1 旧数据保持 100% 向后兼容

## 验收与测试标准

- [x] 同步更新 `crates/protocol/tests/semantic_and_schema_contracts.rs`：验证含新样式字段与不含样式字段（阶段 1 旧格式）的 `VectorGraphicData` 均通过 JSON Schema Draft 2020-12 meta-schema 与实例校验
- [x] 单元测试与集成测试覆盖 `MediaFrame` 缓冲区长度越界拒绝、`MediaCommand::from_action` 全部 5 类动作与非法参数错误、`SceneBuilder` 发射 `DrawCall::Image`/`DrawCall::VectorGraphic` 以及 `TerminalRenderer` 诊断记录回归

## 门禁清单

- [x] `cargo fmt --all -- --check`
- [x] 本机、Linux（`x86_64-unknown-linux-gnu`）与 Windows（`x86_64-pc-windows-msvc`）三目标 `cargo clippy --workspace --all-targets --locked -- -D warnings`
- [x] `cargo test --workspace --locked`、`cargo build -p ironside-ui --examples --locked` 且所有生产源文件严格 ≤ 500 行

## Comments
