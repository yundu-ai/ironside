# ironside-engine

[English](README.md) | **简体中文**

[Ironside](https://github.com/yundu-ai/ironside) 框架的响应式 UI 运行时、Taffy 布局引擎、Hit Test、共享 `SceneBuilder`、脏区差分、资源/位图/媒体/矢量图形子系统以及内存渲染器。

`ironside-engine` 与 `ironside-kernel` 同处 Ironside 工作区架构的**第 3 层**，单向依赖 `ironside-core`、`ironside-reactivity`、`ironside-kernel`（启用 `async-handle`）、`serde_json` 与 `taffy`，与具体操作系统窗口宿主、GPU 驱动和终端 TTY 完全解耦。

## 模块概览

| 模块              | 职责                                                                                                                                                                                                      |
| ----------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `runtime`         | `Runtime` 生命周期管理、组件挂载、信号驱动的增量重建、差分协调、焦点管理、变更订阅（`ChangeSubscription`、`WidgetChanges`）以及事件冒泡分发                                                               |
| `layout`          | 基于 Taffy 的 `LayoutTree`（Flex / Stack 布局）、增量 Widget 树同步、可注入 `TextMeasurer`（`MonospaceTextMeasurer`）、半开区间 Hit Test、`ComputedGeometry` 以及输出统一 `RenderScene` 的 `SceneBuilder` |
| `dirty_diff`      | 帧间 `RenderScene` 脏区差分（`diff_render_scenes`、`DirtyRegions`、`DEFAULT_MAX_DIRTY_RECTS`），供各渲染后端执行局部增量重绘                                                                              |
| `assets`          | 懒加载资源与按需资源包管理器（`LazyAssetManager`、`AssetBudgetConfig`、`AssetCacheMetrics`、`OnDemandAssetPackProvider`、`MemoryAssetPackProvider`），内置 LRU 驻留内存预算淘汰策略                     |
| `bitmap`          | RGBA8 位图表示、线程安全 `BitmapTextureRegistry`，以及开启 `bitmap` feature 后的受限 PNG/JPEG 解码（`decode_bitmap`）                                                                                     |
| `media`           | 确定性媒体播放状态机（`MediaPlaybackMachine`）、`MediaTextureRegistry`、`SyntheticMediaProvider`、`NoopMediaProvider` 与 `MEDIA_PROVIDER_EXTENSION_POINT` 后端注册表                                       |
| `vector`          | （`svg` feature）安全 SVG 子集解析器（`parse_svg`、`svg_to_vector_graphic`、`SvgParseOptions`、`SvgUnsupportedPolicy`），带字节/图元/深度上限并输出 `VectorGraphicData`                                  |
| `memory_renderer` | 纯内存 RGBA8 `MemoryRenderer`（实现 `ironside_core::render::Renderer`），用于确定性无头验证与回归测试                                                                                                     |

## Feature Flags

| Feature  | 默认启用 | 引入依赖                                                           | 说明                                                               |
| -------- | -------- | ------------------------------------------------------------------ | ------------------------------------------------------------------ |
| `bitmap` | 否       | `image`（PNG / JPEG）                                              | 在 `bitmap` 模块中启用带资源上限的 PNG/JPEG 解码                   |
| `debug`  | 否       | `ironside-debug`、`ironside-reactivity/debug`、`ironside-kernel/debug` | 在运行时、布局、响应式与内核边界发射零残留调试探针事件             |
| `svg`    | 否       | `roxmltree`、`svgtypes`                                            | 启用 `vector` 模块，将安全 SVG 子集解析为 `VectorGraphicData`      |

## 使用示例

```rust
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Size;
use ironside_core::render::Renderer;
use ironside_engine::layout::{LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::memory_renderer::MemoryRenderer;
use ironside_engine::runtime::Runtime;

struct Greeting;

impl Component for Greeting {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![WidgetNode::text("Hello, Ironside!")])
    }
}

let mut runtime = Runtime::new();
runtime.mount(Greeting);

let tree = runtime.widget_tree().expect("mounted widget tree");
let measurer = MonospaceTextMeasurer::fixed(8.0, 16.0);

let mut layout = LayoutTree::new();
layout.sync_widget_tree(tree);
layout.compute(Size::new(320.0, 200.0), &measurer);

let scene = SceneBuilder::build(tree, &layout);
let mut renderer = MemoryRenderer::new(320, 200);
renderer.render(&scene);
assert_eq!(renderer.buffer().len(), 320 * 200 * 4);
```

## 测试与基准

```bash
# 运行单元测试、集成测试与属性测试
cargo test -p ironside-engine --locked

# 运行 Runtime 与布局引擎基准测试
cargo bench -p ironside-engine --bench runtime_baseline
cargo bench -p ironside-engine --bench layout_baseline
```

## 许可证

遵循 [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE) 开源许可。
