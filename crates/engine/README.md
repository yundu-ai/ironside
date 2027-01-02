# ironside-engine

**English** | [简体中文](README.zh-CN.md)

Reactive UI runtime, Taffy layout engine, hit testing, shared `SceneBuilder`, dirty-region scene diffing, asset/bitmap/media/vector subsystems, and `MemoryRenderer` for the [Ironside](https://github.com/yundu-ai/ironside) framework.

`ironside-engine` sits at **Layer 3** of the Ironside workspace architecture alongside `ironside-kernel`, depending unidirectionally on `ironside-core`, `ironside-reactivity`, `ironside-kernel` (`async-handle`), `serde_json`, and `taffy`. It stays fully decoupled from concrete OS window hosts, GPU drivers, and terminal TTYs.

## Modules

| Module            | Responsibilities                                                                                                                                                                                                                          |
| ----------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `runtime`         | `Runtime` lifecycle, component mounting, signal-driven incremental rebuilds, reconciliation, focus management, change subscriptions (`ChangeSubscription`, `WidgetChanges`), and bubbling event dispatch                                  |
| `layout`          | Taffy-backed `LayoutTree` (Flex & Stack layout), incremental widget-tree sync, injectable `TextMeasurer` (`MonospaceTextMeasurer`), half-open interval hit testing, `ComputedGeometry`, and shared `SceneBuilder` producing `RenderScene` |
| `dirty_diff`      | Frame-to-frame `RenderScene` diffing (`diff_render_scenes`, `DirtyRegions`, `DEFAULT_MAX_DIRTY_RECTS`) for incremental partial redraws across render backends                                                                             |
| `assets`          | Lazy asset & on-demand asset-pack manager (`LazyAssetManager`, `AssetBudgetConfig`, `AssetCacheMetrics`, `OnDemandAssetPackProvider`, `MemoryAssetPackProvider`) with LRU eviction budgets                                                |
| `bitmap`          | RGBA8 bitmap representation, thread-safe `BitmapTextureRegistry`, and resource-bounded PNG/JPEG decoding (`decode_bitmap` when the `bitmap` feature is enabled)                                                                           |
| `media`           | Deterministic `MediaPlaybackMachine`, `MediaTextureRegistry`, `SyntheticMediaProvider`, `NoopMediaProvider`, and `MEDIA_PROVIDER_EXTENSION_POINT` backend registry                                                                        |
| `vector`          | (`svg` feature) Safe SVG subset parser (`parse_svg`, `svg_to_vector_graphic`, `SvgParseOptions`, `SvgUnsupportedPolicy`) producing `VectorGraphicData` with resource limits                                                               |
| `memory_renderer` | Pure in-memory RGBA8 `MemoryRenderer` implementing `ironside_core::render::Renderer` for deterministic headless verification                                                                                                              |

## Feature Flags

| Feature  | Default | Dependencies                                                               | Description                                                                                                       |
| -------- | ------- | -------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------- |
| `bitmap` | No      | `image` (PNG / JPEG)                                                       | Enables bounded PNG/JPEG decoding (`decode_bitmap`, `decode_bitmap_with_options`) in `bitmap`                     |
| `debug`  | No      | `ironside-debug`, `ironside-reactivity/debug`, `ironside-kernel/debug`     | Emits zero-residue debug telemetry probes across runtime, layout, reactivity, and kernel boundaries               |
| `svg`    | No      | `roxmltree`, `svgtypes`                                                    | Enables the `vector` module for parsing a safe SVG subset into `VectorGraphicData`                                |

## Usage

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

## Testing & Benchmarks

```bash
# Run unit, integration, and property-based tests
cargo test -p ironside-engine --locked

# Run runtime and layout benchmarks
cargo bench -p ironside-engine --bench runtime_baseline
cargo bench -p ironside-engine --bench layout_baseline
```

## License

Licensed under the [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE).
