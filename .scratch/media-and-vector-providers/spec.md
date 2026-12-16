# 阶段 2C：富媒体解码与 VectorGraphic GPU 光栅化 Provider

**Status:** done

---

## 问题陈述

阶段 1 已在 `ironside-core`（`crates/core/src/semantic/media.rs`）建立第 6、7 语义族的统一数据契约——涵盖 `MediaMetadata`、`MediaPlaybackState`、`ACTION_MEDIA_*` 标准播放控制动作、遵循 W3C WebVTT 语义的 **MediaTrack**（`MediaTrackData` / `WebVttCue`）、结构化 **VectorGraphic**（`VectorGraphicData` / `VectorPrimitive`）以及能力协商结构 `MediaRenderMode` / `MediaCapabilityMatrix`。但审视当前从 **Semantic Tree** 到 **GPU Renderer** 的完整渲染与媒体链路，仍存在五类核心缺口：

1. **视觉场景与组件树缺少矢量图与图像载体**：`WidgetNode`（`crates/core/src/component/node.rs`）与 `WidgetKind`（`crates/core/src/widget/widget.rs`）目前仅支持 `Empty`/`Text`/`Container`/`Placeholder`/`Component` 五类节点，无法承载 `ImageId` 视频纹理帧或 **VectorGraphic** 载荷；`DrawCall`（`crates/core/src/scene/scene.rs`）虽预留了 `Image` 与 `Path`，但缺少携带 `view_box` 与混合图元（含文本）的 `VectorGraphic` 绘制指令；`semantic_surface::mapper` 当前将 `Video`/`Audio`/`MediaTrack`/`VectorGraphic` 全部落入通配降级分支。
2. **矢量图元缺少样式属性与 SVG 导入链路**：`VectorPrimitive` 当前仅含几何坐标与可选 `label`，缺少可选的 `fill`/`stroke`/`stroke_width`/`font_size` 属性（`ironside_core::style::Color` 亦尚未派生 `Serialize`/`Deserialize`/`JsonSchema`）；同时缺少将标准 SVG 子集确定性转换为 `VectorGraphicData` 的解析器，无法直接复用现有矢量图标与图表资产。
3. **`GPU Renderer` 尚未落地纹理采样与矢量光栅化**：`crates/render-gpu/src/renderer/encode.rs` 第 149 行当前直接忽略 `DrawCall::Image` 与 `DrawCall::Path`，`GpuRenderer` 既没有 RGBA8 纹理上传与缓存管线，也无法将 `VectorPrimitive`（`Rect`/`Circle`/`Line`/`Path`/`Text`）按 `view_box` 缩放裁剪为真实像素。
4. **缺少可插拔的音视频解码与帧同步 Provider 抽象**：尽管 `ACTION_MEDIA_PLAY`/`PAUSE`/`SEEK`/`SET_VOLUME`/`SELECT_TRACK` 已在核心层冻结，但尚无统一的媒体解码与帧产出 Provider Trait 来驱动播放状态机、推进时间戳、匹配 **MediaTrack** 当前字幕线索并向 `GpuRenderer` 提交 RGBA8 视频帧，也缺少零外部系统库依赖的离线确定性帧 Provider 支撑 CI 像素回归。
5. **缺少跨端能力协商与双 Seam 端到端回归**：`KernelSurface` 与 `SemanticViewContext` 尚未携带 `MediaCapabilityMatrix`，无法在同一份 **Semantic Tree** 上验证「`GPU Renderer` 渲染真实矢量几何与动态视频帧纹理」与「`Terminal Renderer` 确定性降级为标题/描述、播放状态与当前时间轴 WebVTT 字幕线索」的跨端一致性。

## 解决方案

严格遵循 `ADR-0013`、`ADR-0014` 与 `.agents/rules/ironside-architecture.md` 的十一包五层单向依赖红线，在阶段 2C 贯通「语义契约 → 组件与 **SceneBuilder** → **GPU Renderer** 光栅化/纹理管线 → 音视频解码 Provider → 终端确定性降级」全链路：

1. **最小增量补齐核心纯数据与 Provider 协议（第 2 层 `ironside-core`）**：
   - 保持 `ironside-core` 零解码器、零 XML 解析、零图形驱动依赖；为 `Color` 派生 `Hash`/`Serialize`/`Deserialize` 与可选 `schemars::JsonSchema`。
   - 为 `VectorPrimitive` 增量添加向后兼容的可选绘制属性（`fill`/`stroke`/`stroke_width`/`font_size`，全部标注 `#[serde(default, skip_serializing_if = "Option::is_none")]`），保持阶段 1 序列化 JSON 100% 兼容并同步 Draft 2020-12 Schema 契约。
   - 在 `crates/core/src/semantic/media_provider.rs` 定义纯数据 `MediaFrame`（RGBA8 帧）、类型化 `MediaCommand`（统一解析 `ACTION_MEDIA_*`）、`MediaProviderError` 与 Sans-I/O 友好的 `MediaProvider` Trait；在 `MediaCapabilityMatrix` 补充 `gpu_with_media_provider()`。
   - 扩展 `DrawCall::VectorGraphic { rect, data: Arc<VectorGraphicData> }` 及 `WidgetNode`/`WidgetKind` 的 `Image`、`VectorGraphic` 叶子节点，更新 `SceneBuilder`、`reconcile`、`layout/sync`、`hit_test` 与既有 `Renderer` 的安全处理。
2. **构建 GPU RGBA8 纹理管线与 `VectorGraphic` 光栅化（第 4 层 `crates/render-gpu`）**：
   - 新增统一的 `vs_image`/`fs_image` 纹理四边形管线与有界 LRU `TextureCache`，统一承接外部 RGBA8 视频帧（`DrawCall::Image`）与光栅化矢量纹理。
   - 在可选 Cargo feature `vector`（`default = ["vector", "svg"]`，支持 `--no-default-features` 裁剪）下引入纯 Rust `tiny-skia` + `svgtypes`，实现 `VectorPrimitive` 全部 5 类图元（`Rect`/`Circle`/`Line`/`Path` 软光栅上传缓存纹理 + `Text` 复用 `TextPipelineState` 叠加渲染）与 `DrawCall::Path` 的真实 GPU 渲染，以及精确 `view_box` 缩放与裁剪。
3. **落地标准 SVG 子集到 `VectorGraphicData` 确定性解析器（第 3 层 `crates/engine` + 第 4 层 `crates/render-gpu` 重导出）**：
   - 在 `crates/engine/src/vector/svg.rs`（受可选 feature `svg` 门控，引入零传递依赖的纯 Rust `roxmltree` 与 `svgtypes`）实现 `<svg viewBox>`、`<title>`、`<desc>`、`<g>`、`<rect>`、`<circle>`、`<line>`、`<path>`、`<text>` 及颜色/线宽/字号属性的确定性解析，由 `crates/render-gpu` 的 `svg` feature 重导出；不依赖 `wgpu`，确保无头 **KernelApp** 与 **Terminal Renderer** 同样能消费 SVG 语义元数据。
   - 明确安全边界（无条件拒绝 `<script>`、`<foreignObject>`、外链 `<image>` 与 DTD/XXE 实体展开）及两种显式策略：`Strict` 与 `SkipWithWarnings`。
4. **实现媒体播放状态机、离线确定性帧 Provider 与跨端语义面绑定（第 3 层 `crates/engine`）**：
   - 在 `crates/engine/src/media/` 实现纯确定性 `MediaPlaybackMachine`（响应 `ACTION_MEDIA_*`、逻辑时钟 `advance(delta_ms)`、时间轴与音量边界钳制、`MediaTrackData` 轨道互斥激活与 `active_cue_at` 字幕匹配）和零外部系统库依赖的 `SyntheticMediaProvider`（按播放状态与时间戳生成可重复 RGBA8 像素帧，用于 CI 离屏回归）。
   - 预留可选真实媒体后端扩展点（遵循 `MediaProvider` Trait 与插件 `media.provider` 扩展点约定），确保默认构建零 C/FFmpeg/GStreamer 系统库依赖。
   - 升级 `KernelSurface` / `SemanticViewContext` / `semantic_surface::mapper` 以注入 `MediaCapabilityMatrix` 与 `MediaTextureRegistry`：GPU 模式映射为 `WidgetNode::VectorGraphic` / `WidgetNode::Image` + 字幕与控制条，无 Provider / 无头 / **Terminal Renderer** 严格走 `MediaRenderMode::FallbackSummary` 确定性降级。

## User Stories

### 统一语义管线与跨端能力协商

1. 作为跨端应用开发者，我希望在 **KernelApp** 的 **Semantic Tree** 中声明 `VectorGraphic`、`Video`、`Audio` 与 **MediaTrack** 节点后，同一份语义树无需业务分支即可在桌面 **GPU Renderer** 输出真实图形/视频帧，并在无头与 **Terminal Renderer** 自动降级为标题/描述、播放状态与当前时间轴字幕线索。
2. 作为无头服务或终端应用开发者，我希望仅依赖 `ironside-core`、`ironside-kernel` 与 `ironside-render-terminal` 时完全不引入 `wgpu`、解码器或图形驱动依赖，严格保持五层单向依赖与第 4 层零横向依赖。
3. 作为极简 GPU 嵌入者，我希望可通过 `--no-default-features` 关闭 `ironside-render-gpu` 的 `vector`/`svg` 特性，此时 `GpuRenderer` 通过 `MediaCapabilityMatrix` 明确宣告降级并安全忽略未启用指令而不崩溃。

### 矢量光栅化与 SVG 子集解析

4. 作为图标与数据可视化开发者，我希望 `VectorGraphic` 节点中的 `Rect`、`Circle`、`Line`、`Path`（含完整 SVG `d` 路径命令）与 `Text` 均能按 `fill`/`stroke`/`stroke_width`/`font_size` 与 `view_box` 在 **GPU Renderer** 精确缩放裁剪并高分屏清晰渲染，同时保持 AI Agent 对每个图元结构与 `label` 的直接可读性。
5. 作为前端与设计资产迁移开发者，我希望将标准 SVG 子集文档确定性解析为 `VectorGraphicData`（提取 `viewBox`、`<title>`、`<desc>` 与全部支持图元及样式），并在遇到不支持元素或危险标签时获得明确的错误或结构化降级告警。

### 音视频解码 Provider、播放控制与字幕同步

6. 作为媒体应用开发者，我希望通过统一 `ACTION_MEDIA_PLAY`、`ACTION_MEDIA_PAUSE`、`ACTION_MEDIA_SEEK`、`ACTION_MEDIA_SET_VOLUME` 与 `ACTION_MEDIA_SELECT_TRACK` 控制播放状态机——无论指令来自人类交互还是 AI Agent 调用，都能经过 **Agent Kernel** 治理管线、同步更新 **Semantic Tree** 中的 `current_time_ms` 与命中 WebVTT 字幕，并驱动 **GPU Renderer** 更新对应 `ImageId` 纹理帧。
7. 作为 CI 与测试工程师，我希望使用零外部 C/FFmpeg 依赖的离线 `SyntheticMediaProvider` 在无显示器、无音频硬件的环境中确定性复现播放控制与帧像素变化回归。
8. 作为高级平台与插件集成者，我希望依据稳定的 `MediaProvider` Trait 与预留的可选后端入口接入未来真实解码器（如纯 Rust Symphonia、平台原生 AVFoundation/MediaFoundation 或外部 FFmpeg/GStreamer 插件），而无需改动核心管线。

## 实现决策

### 1. `VectorGraphic` GPU 光栅化方案选型对比

| 评估维度 | 方案 A：纯 Rust CPU 软光栅（`tiny-skia` + `svgtypes`）上传 `wgpu` RGBA8 纹理缓存（**推荐**） | 方案 B：CPU 三角化（`lyon_tessellation`）+ 原生 GPU 顶点管线 | 方案 C：GPU Compute 全路径光栅（`vello`） |
|---|---|---|---|
| **全图元与抗锯齿质量** | 原生覆盖 `Rect`/`Circle`/`Line`/任意 `Path`（非零/奇偶填充、描边线宽/线帽）并内置高质量解析抗锯齿；`Pixmap` 物理边界天然实现 `view_box` 硬裁剪不越界；`Text` 直接复用既有 `TextPipelineState`（含无系统字体 CI 回退位图）。 | 需引入 MSAA（`sample_count = 4` + resolve target）或手写边缘 AA 扩张，改动现有单采样 `RenderPass`；仍需另行解决 SVG `d` 弧线离散化与文本渲染。 | 依赖 Compute Shader 与 Storage Buffer，打破当前 `pipeline.rs` 的 `downlevel_webgl2_defaults()` 兼容基线，在软件适配器易失败。 |
| **与视频帧管线复用度** | **单管线复用**：`vs_image`/`fs_image` RGBA8 纹理四边形管线同时服务于视频帧（`DrawCall::Image`）与矢量光栅缓存（`DrawCall::VectorGraphic`/`DrawCall::Path`），工程复杂度最低。 | 除视频帧纹理管线外还需维护独立的三角网格顶点/索引管线与 MSAA 状态，复杂度翻倍。 | 侵入性极高，需重写主 `encode_scene` 架构。 |
| **帧性能与缓存策略** | 静态图标/图表按 `(content_hash, phys_w, phys_h)` 走有界 LRU 纹理缓存，命中后零光栅开销，仅提交 1 个 instanced quad；HiDPI `scale_factor` 变化时按物理尺寸重光栅保证锐利。 | 复杂曲线每帧或缓存顶点缓冲，顶点数随曲率膨胀。 | 面向万级动态路径动画，超出 2C 需求范围。 |
| **MSRV 1.85 与三目标 `clippy` 安全性** | `tiny-skia` 0.11 与 `svgtypes` 0.15 均为纯 Rust、零 C/FFI 系统库，MSRV ≤ 1.65（远低于 workspace `1.85`），在 macOS、`x86_64-unknown-linux-gnu`、`x86_64-pc-windows-msvc` 三目标交叉 `clippy` 100% 稳定。 | 纯 Rust、MSRV 达标，但自建路径/MSAA 边界维护成本高。 | 与 `wgpu 26` 版本易错位，离线软件回退风险高。 |

**结论**：选定 **方案 A（`tiny-skia` + `svgtypes` 软光栅 → 统一 `wgpu` RGBA8 纹理缓存管线）**。

#### 关键 GPU 渲染细节（Alpha 混合、文字、裁剪与缓存）

- **单管线兼顾 Straight Alpha 与 Premultiplied Alpha**：`tiny-skia` 输出预乘 Alpha（Premultiplied RGBA8），而 `MediaFrame` 视频帧采用直通 Alpha（Straight RGBA8）。`ImagePipelineState` 统一采用 `wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING`；在 `ImageInstance` 中携带 `premultiplied: f32`（`1.0` 表示已预乘直接输出，`0.0` 表示着色器内执行 `vec4(c.rgb * c.a, c.a)`），用**单一渲染管线**兼顾矢量抗锯齿无黑边与视频帧零 CPU 预处理。
- **`view_box` 缩放与裁剪**：`view_box = [min_x, min_y, vb_w, vb_h]`（非有限或 `vb_w <= 0` / `vb_h <= 0` 时安全跳过不 panic）。默认采用 SVG 规范 `xMidYMid meet` 等比缩放居中映射至目标 `rect` 物理尺寸，并将 `tiny-skia` `Pixmap` 尺寸严格限制在映射后的 `view_box` 边界内，叠加 `GpuRenderer` 既有 `ScissorRect` 裁剪，确保超界图元 100% 裁切。
- **`VectorPrimitive::Text` 与绘制次序**：按 `primitives` 声明顺序将连续非文本图元合并为 `tiny-skia` 软光栅段，遇到 `VectorPrimitive::Text` 时切分并复用 `TextPipelineState::prepare_text`（将 `(x, y)` 与 `font_size` 从 `view_box` 空间映射到逻辑像素空间，并受当前 `view_box` 裁剪区约束），既保证严格画家序，又自动继承内存字体注册与无字体容器回退位图。
- **缓存命名空间与容量上限**：矢量光栅缓存使用高位保留命名空间（`ImageId(id | (1u64 << 63))`），绝不与外部/媒体 `ImageId` 冲突；`TextureCache` 与 `VectorRasterizer` 均设默认有界 LRU 上限（例如 128 项 / 64 MiB 像素预算），防止长运行显存泄漏。

### 2. 核心协议与场景管线契约草案（五层边界）

#### 2.1 `VectorPrimitive` 向后兼容样式扩展与 `DrawCall` / `WidgetKind` 增量（`ironside-core`）

```rust
// crates/core/src/semantic/media.rs（所有新增字段均 optional + default，阶段 1 JSON 100% 兼容）
#[serde(tag = "shape", rename_all = "snake_case", deny_unknown_fields)]
pub enum VectorPrimitive {
    Rect {
        x: f32, y: f32, width: f32, height: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")] fill: Option<Color>,
        #[serde(default, skip_serializing_if = "Option::is_none")] stroke: Option<Color>,
        #[serde(default, skip_serializing_if = "Option::is_none")] stroke_width: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")] label: Option<String>,
    },
    Circle {
        cx: f32, cy: f32, r: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")] fill: Option<Color>,
        #[serde(default, skip_serializing_if = "Option::is_none")] stroke: Option<Color>,
        #[serde(default, skip_serializing_if = "Option::is_none")] stroke_width: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")] label: Option<String>,
    },
    Line {
        x1: f32, y1: f32, x2: f32, y2: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")] stroke: Option<Color>,
        #[serde(default, skip_serializing_if = "Option::is_none")] stroke_width: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")] label: Option<String>,
    },
    Path {
        d: String,
        #[serde(default, skip_serializing_if = "Option::is_none")] fill: Option<Color>,
        #[serde(default, skip_serializing_if = "Option::is_none")] stroke: Option<Color>,
        #[serde(default, skip_serializing_if = "Option::is_none")] stroke_width: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")] label: Option<String>,
    },
    Text {
        x: f32, y: f32, content: String,
        #[serde(default, skip_serializing_if = "Option::is_none")] fill: Option<Color>,
        #[serde(default, skip_serializing_if = "Option::is_none")] font_size: Option<f32>,
    },
}

// crates/core/src/scene/scene.rs（保持既有 Image / Path 不变）
pub enum DrawCall {
    Rectangle { rect: Rect<f32>, color: Color, corner_radius: f32, border: Option<Border> },
    Text { position: Point<f32>, text: String, color: Color, font_size: f32 },
    Image { rect: Rect<f32>, image_id: ImageId },
    Path { path: Vec<PathOp>, color: Color, stroke_width: f32 },
    VectorGraphic { rect: Rect<f32>, data: Arc<VectorGraphicData> },
    PushClip(Clip),
    PopClip,
}

// crates/core/src/widget/widget.rs（移除未被依赖的 Eq，保留 PartialEq）
pub enum WidgetKind {
    Empty,
    Text(String),
    Container,
    Placeholder { key: String },
    Component,
    Image { image_id: ImageId, alt_text: Option<String> },
    VectorGraphic(Arc<VectorGraphicData>),
}
```

#### 2.2 `MediaProvider`、`MediaFrame`、`MediaCommand` 与标准 `ACTION_MEDIA_*` 参数契约

| 标准 Action 常量 | 规范 JSON 入参 | 映射 `MediaCommand` |
|---|---|---|
| `ACTION_MEDIA_PLAY` (`media.play`) | `{}` | `MediaCommand::Play` |
| `ACTION_MEDIA_PAUSE` (`media.pause`) | `{}` | `MediaCommand::Pause` |
| `ACTION_MEDIA_SEEK` (`media.seek`) | `{ "position_ms": u64 }` | `MediaCommand::Seek { position_ms }` |
| `ACTION_MEDIA_SET_VOLUME` (`media.set_volume`) | `{ "volume": f32, "muted"?: bool }` | `MediaCommand::SetVolume { volume, muted }` |
| `ACTION_MEDIA_SELECT_TRACK` (`media.select_track`) | `{ "track_id": string \| null }` | `MediaCommand::SelectTrack { track_id }` |

```rust
pub struct MediaFrame {
    pub width: u32,
    pub height: u32,
    pub pts_ms: u64,
    pub rgba: Vec<u8>, // 强约束：width > 0 && height > 0 && rgba.len() == width * height * 4
}

pub enum MediaCommand {
    Play,
    Pause,
    Seek { position_ms: u64 },
    SetVolume { volume: f32, muted: Option<bool> },
    SelectTrack { track_id: Option<String> },
}

pub trait MediaProvider: Send {
    fn name(&self) -> &'static str;
    fn capabilities(&self) -> MediaCapabilityMatrix;
    fn open(&mut self, key: &SemanticKey, initial: MediaMetadata) -> Result<MediaMetadata, MediaProviderError>;
    fn apply_command(&mut self, key: &SemanticKey, cmd: MediaCommand) -> Result<MediaMetadata, MediaProviderError>;
    fn advance(&mut self, key: &SemanticKey, delta_ms: u64) -> Result<MediaMetadata, MediaProviderError>;
    fn metadata(&self, key: &SemanticKey) -> Option<&MediaMetadata>;
    fn active_cue(&self, key: &SemanticKey) -> Option<(&MediaTrackData, &WebVttCue)>;
    fn poll_video_frame(&mut self, key: &SemanticKey) -> Result<Option<MediaFrame>, MediaProviderError>;
    fn close(&mut self, key: &SemanticKey);
}
```

#### 2.3 五层依赖边界与跨端能力协商矩阵

| 渲染模式 / 环境 | `video` | `audio` | `vector_graphic` | `semantic_surface::mapper` 渲染行为 |
|---|---|---|---|---|
| **无头 / `TerminalRenderer`** | `FallbackSummary` | `FallbackSummary` | `FallbackSummary` | 输出标题/描述、`MediaMetadata::fallback_summary`（状态 + 时间戳 + 命中 WebVTT 字幕）与 `[vector:...]` 摘要 |
| **`GpuRenderer`（`--no-default-features`，无媒体 Provider）** | `FallbackSummary` | `FallbackSummary` | `FallbackSummary` | 全部确定性降级为文本摘要；忽略 `DrawCall::VectorGraphic`/`Path` |
| **`GpuRenderer`（默认 `vector` 启用，无媒体 Provider）** | `FallbackSummary` | `FallbackSummary` | `GpuTexture` | `VectorGraphic` 映射为 `WidgetNode::VectorGraphic` GPU 光栅化；`Video`/`Audio` 保持文本摘要与字幕 |
| **`GpuRenderer`（默认 `vector` + 挂载 `MediaProvider`）** | `GpuTexture` | `FallbackSummary` / `NativeHardware` | `GpuTexture` | `Video` 映射为 `WidgetNode::Image(image_id)` + 当前 WebVTT 字幕行 + 控制条；`VectorGraphic` 走 GPU 光栅化 |

各层依赖变动严格受控：`ironside-core` **零新增外部依赖**；`ironside-engine` 仅在可选 `svg` feature 引入纯 Rust `roxmltree` + `svgtypes`；`ironside-render-gpu` 在 `default = ["vector", "svg"]` 下仅引入纯 Rust `tiny-skia` + `svgtypes`（`--no-default-features` 可完整剥离）；`ironside-render-terminal` **零新增依赖且与 `render-gpu` 零横向依赖**。

### 3. SVG 子集解析与安全降级规范（`svg_to_vector_graphic`）

| SVG 元素 / 属性 | 映射目标 | 边界与降级规则 |
|---|---|---|
| `<svg viewBox width height>` | `VectorGraphicData.view_box` | `viewBox` 优先（空格/逗号分隔）；缺失回退数值 `width`/`height`；均无效报 `MissingViewBox` |
| `<title>` / `<desc>` | `title` / `description` | 直接子 `<title>` 缺失时回退 `aria-label`/`id`/`"Untitled"`；图元内 `<title>`/`aria-label`/`data-label`/`id` 映射为 `label` |
| `<rect>` / `<circle>` / `<line>` | `VectorPrimitive::{Rect, Circle, Line}` | 负 `width`/`height`/`r` 或非有限数值报 `InvalidAttribute` |
| `<path d="...">` | `VectorPrimitive::Path` | 解析阶段经 `svgtypes::PathParser` 预校验，非法命令报 `InvalidPathData` |
| `<text x y font-size>` | `VectorPrimitive::Text` | 收集节点内文本内容并支持 `fill`、`font-size` |
| `<g>` 与呈现属性 | 子图元扁平化 + 样式继承 | 支持 `fill`（含 `none`/`#RGB`/`#RRGGBB`/`#RRGGBBAA`/`rgb()`/命名色）、`fill-opacity`、`stroke`、`stroke-opacity`、`stroke-width`；带 `transform` 归入未支持属性 |
| `<script>` / `<foreignObject>` / 外链 `<image>` / DTD | **无条件安全拒绝** | 恒返回 `SvgParseError::ForbiddenElement`；`roxmltree` 默认禁止 DTD/XXE 实体展开，同时执行 `max_bytes`/`max_primitives`/`max_depth` 上限 |
| `<filter>` / `<mask>` / `<linearGradient>` / `<use>` / `<animate>` 等 | 按 `SvgUnsupportedPolicy` 处理 | `Strict` 返回 `SvgParseError::UnsupportedElement`；`SkipWithWarnings` 跳过并记录 `SvgWarning`，保留 `<title>`/`<desc>` 与已支持图元 |

### 4. 媒体播放状态机、离线 `SyntheticMediaProvider` 与真实后端预留

- **播放状态机流转（`MediaPlaybackMachine`）**：
  - `Idle` / `Paused` + `Play` → `Playing`；`Ended` + `Play` → `current_time_ms = 0` 且转 `Playing`；
  - `Playing` + `Pause` → `Paused`；`Playing` + `advance(delta_ms)` → 累加 `current_time_ms`，触及 `duration_ms` 自动钳制并转 `Ended`；
  - `Seek { position_ms }` → 按 `duration_ms` 上界钳制，保持播放/暂停态（`Ended` 下前向回溯转 `Paused`）；
  - `SetVolume { volume, muted }` → 音量钳制 `0.0..=1.0`；`SelectTrack { track_id }` → 同 `MediaTrackKind` 互斥单选，实时通过 `MediaTrackData::active_cue_at(current_time_ms)` 解析字幕。
- **离线 `SyntheticMediaProvider`**：内置于 `crates/engine/src/media/synthetic.rs`，纯 Rust 零外部库，依据 `(src, playback_state, current_time_ms, duration_ms, muted, volume)` 生成确定性 RGBA8 帧（含状态标识色带与按播放进度移动的水平条带），以帧签名去重避免重复上传。
- **可选真实媒体后端预留**：默认构建**严格零 C/FFmpeg/GStreamer 系统库依赖**。通过 `MediaProvider` Trait + `MediaProviderBox` 注册入口（并对齐阶段 2B 插件 `media.provider` 扩展点命名），未来可在独立可选 feature 或插件中平滑接入纯 Rust `symphonia` 音频解码、平台硬件解码（AVFoundation/MediaFoundation）或外部 FFmpeg/GStreamer Provider。

### 5. `crates/render-gpu/src/` 与 `crates/engine/src/` 模块拆分规划（单文件严格 ≤ 500 行）

```text
crates/render-gpu/src/
├── shader.wgsl          # 扩充 vs_image / fs_image（~190 行）
├── image/
│   ├── mod.rs           # ImagePipelineState、ImageInstance、有界 LRU TextureCache（≤ 350 行）
│   └── tests.rs         # TextureCache 淘汰与像素长度校验单测
├── vector/              # #[cfg(feature = "vector")]
│   ├── mod.rs           # VectorRasterizer、内容哈希键、高位命名空间 LRU 缓存（≤ 250 行）
│   ├── rasterize.rs     # tiny-skia 软光栅、view_box 变换裁剪、Text 分段委托（≤ 350 行）
│   ├── path_parse.rs    # svgtypes PathParser -> tiny_skia::Path（含 F.6.5 弧线转三次贝塞尔，≤ 250 行）
│   └── tests.rs         # view_box、弧线、非法输入与缓存边界单测
└── renderer/
    ├── mod.rs           # 补充 upload_rgba_texture / remove_rgba_texture / media_capabilities（≤ 400 行）
    ├── pipeline.rs      # DrawBatch::Images 扩展（≤ 260 行）
    └── encode.rs        # 落地 DrawCall::Image / Path / VectorGraphic 编码（≤ 340 行）

crates/engine/src/
├── vector/              # #[cfg(feature = "svg")]
│   ├── mod.rs           # 公共导出与 SvgParseOptions / SvgUnsupportedPolicy
│   ├── svg.rs           # roxmltree + svgtypes 确定性 SVG 子集解析器（≤ 420 行）
│   └── tests.rs         # 正常/降级/安全拒绝/资源上限单测
└── media/
    ├── mod.rs           # 公共导出、NoopMediaProvider 与可选后端装配入口
    ├── playback.rs      # MediaPlaybackMachine 状态机与 WebVTT 线索匹配（≤ 240 行）
    ├── synthetic.rs     # SyntheticMediaProvider 离线确定性 RGBA8 帧生成（≤ 260 行）
    ├── registry.rs      # MediaTextureRegistry（SemanticKey <-> ImageId 稳定映射，≤ 150 行）
    └── tests.rs         # 状态机、字幕线索与帧像素确定性单测
```

## 测试决策

- **好测试标准**：仅断言外部可观察契约与最终渲染产出——包括 JSON Schema Draft 2020-12 兼容性、SVG 解析语义等价性、播放状态机与 WebVTT 字幕匹配、`GpuRenderer` 离屏回读 RGBA 像素值，以及 `TerminalRenderer` `CellBuffer` 纯文本输出；不耦合内部哈希结构或着色器内部变量名。
- **复用两条既有离线测试 Seam（100% 离线、零显示器、零 TTY、零音视频硬件）**：
  1. **Seam ① — 离屏 `GpuRenderer::render_to_rgba` RGBA 像素回读**：
     - 直接渲染与 SVG 解析后渲染 `VectorGraphic`（覆盖 `Rect`/`Circle`/`Line`/`Path`/`Text` 全部 5 类图元），断言几何内外指定坐标精确 RGBA 颜色、`view_box` 越界图元在矩形外像素保持 `[0, 0, 0, 0]` 以及 HiDPI `scale_factor = 2.0` 缩放一致性。
     - 挂载 `SyntheticMediaProvider` 的富媒体 **KernelApp**，经 **Agent Kernel** 派发 `ACTION_MEDIA_PLAY` + 逻辑时钟 `advance` 与 `ACTION_MEDIA_SEEK` 后上传新帧并离屏回读，断言视频纹理区域像素随播放状态与时间戳发生确定性变化，且未注册 `ImageId` 保持安全跳过。
  2. **Seam ② — 无 TTY `TerminalRenderer` + `CellBuffer` 文本断言**：
     - 将**同一个 `AgentKernel` 实例**附着至 `TerminalRenderer`（使用 `MediaCapabilityMatrix::headless_or_terminal()`），渲染 `CellBuffer` 并断言其纯文本准确包含 `VectorGraphic` 的标题/描述摘要、视频节点的播放状态与时间戳，以及当前时间轴命中的 WebVTT 字幕线索文本（且 `ACTION_MEDIA_SEEK` / `ACTION_MEDIA_SELECT_TRACK` 后终端字幕随之确定性切换）。
- **既有测试对齐说明**：`crates/render-gpu/src/lib.rs` 当前断言 `!renderer.supports("image")` 与 `!renderer.supports("path")`，且 `crates/render-gpu/tests/headless_primitives.rs` 依赖 `DrawCall::Path` 被忽略；Issue 02 实施时将同步按真实能力与 `#[cfg(feature = "vector")]` 更新这两个断言，并保留未注册 `ImageId` 安全忽略验证。

## Out of Scope

- 默认构建内引入 FFmpeg、GStreamer、libvpx 或平台原生 C/ObjC/COM 音视频解码库（仅预留 `MediaProvider` Trait 与可选后端入口）
- 真实操作系统音频设备输出混音、硬件视频解码零拷贝 Surface（`CVPixelBuffer` / `ID3D11Texture2D` / DMA-BUF）与流媒体协议（HLS/DASH/WebRTC）
- 完整 SVG 1.1/2.0 规范（滤镜 `<filter>`、渐变/图案、遮罩/裁剪路径 `<clipPath>`、CSS 样式表、SMIL 动画、`<use>` 引用与任意矩阵 `transform`）
- `Canvas` 2D 命令缓冲区即时绘图 API（保留既有 `CanvasData` 语义与降级路径，留待后续独立规格）
- GPU Compute（`vello`）或 MSAA 原生三角化渲染后端

## 工程门禁与开放确认项

- **必跑质量门禁**（涵盖默认特性与 `--no-default-features` 裁剪校验）：
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `cargo clippy -p ironside-render-gpu --no-default-features --all-targets --locked -- -D warnings`
  - `cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings`
  - `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`
  - `cargo test --workspace --locked`
  - `cargo build -p ironside-ui --examples --locked`
  - 全仓扫描确认所有新增与修改的生产源文件严格 ≤ 500 行。
- **待评审确认的开放问题**：
  1. `VectorPrimitive` 样式属性形态与 `Color` JSON 表达：倾向扁平可选字段（`fill`/`stroke`/`stroke_width`/`font_size`）+ `Color` 结构化 `{r,g,b,a}`，还是嵌套 `style: Option<VectorStyle>` / `#RRGGBBAA` 字符串？
  2. `crates/render-gpu` 的 `vector`/`svg` feature 默认策略：推荐 `default = ["vector", "svg"]`（纯 Rust、零系统库，让常规 `cargo test --workspace` 自动跑通像素回归），还是与 2A/2B 一致设为默认关闭？
  3. `VectorGraphic` `view_box` 宽高比不一致时的默认策略：推荐遵循 SVG 标准的 `xMidYMid meet`（等比居中不畸变 + `view_box` 严格裁剪），还是拉伸铺满目标 `rect`？
