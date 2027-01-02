# ironside-render-gpu

**English** | [简体中文](README.zh-CN.md)

Hardware-accelerated GPU rendering backend for the [Ironside](https://github.com/yundu-ai/ironside) framework, powered by `wgpu` and `cosmic-text`.

`ironside-render-gpu` sits at **Layer 4** of the Ironside workspace architecture. It depends only on `ironside-core`, `ironside-engine`, `wgpu`, `bytemuck`, `pollster` (non-WASM), and `cosmic-text` (plus default-enabled `tiny-skia` / `svgtypes` via `vector` and `ironside-engine/svg` via `svg`, Apple `metal`/`objc`/`wgpu-hal` on macOS/iOS, and optional `ironside-debug` via `debug`), staying decoupled from window creation—surfaces are handed in as `wgpu::SurfaceTarget<'static>` by the platform host.

## Feature Flags

| Feature  | Default | Dependencies                                             | Description                                                                                         |
| -------- | ------- | -------------------------------------------------------- | --------------------------------------------------------------------------------------------------- |
| `vector` | On      | `tiny-skia`, `svgtypes`                                  | Enables CPU-assisted vector path rasterization and GPU texture caching for `VectorGraphic` draw calls |
| `svg`    | On      | `ironside-engine/svg`                                    | Enables safe SVG subset parsing support in `ironside-engine` for vector graphics                    |
| `debug`  | Off     | `ironside-debug`, `ironside-engine/debug`                | Emits zero-residue GPU render timing, pipeline, and surface telemetry events                        |

## Key Capabilities

- **Dual-mode GPU rendering**:
  - **Headless offscreen mode (`GpuRenderer::new_headless` + `render_to_rgba`)**: Renders a `RenderScene` to an RGBA8 texture and reads back a `HeadlessFrame` for deterministic pixel assertions and CI regression testing.
  - **Window surface mode (`GpuRenderer::new_with_surface` + `render_to_surface`)**: Presents frames to a host-owned `wgpu::Surface` with automatic recovery on lost/outdated surfaces.
- **Surface lifecycle & HiDPI scaling**: `SurfaceLifecycle` and `SurfaceState` (`Ready`, `Resizing`, `Lost`, `Paused`) handle window resizing, scale-factor changes, and background pause/resume cleanly.
- **Text shaping & layout measurement**: `CosmicTextMeasurer` implements `ironside_engine::layout::TextMeasurer`, and `GpuRenderer::register_font_bytes` accepts embedded TTF/OTF font data.
- **Supported primitives**: Solid rectangles, rounded corners (`corner_radius`), borders, clip regions, text, HiDPI scaling, and headless readback (verified via `Renderer::supports`).
- **External hardware media tiers (ADR-0031, ADR-0053)**:
  - **Verified Zero-Copy (`ExternalTextureZeroCopyTier::VerifiedZeroCopy`)**: macOS / iOS Metal `IOSurface` (`ExternalTexturePlatform::MacOsIosSurface`) via `wgpu-hal` Metal, returning `ExternalTextureImportMode::ZeroCopyHardware` for single-plane BGRA8/RGBA8 and bi-planar NV12/P010 frames with GPU pixel readback and exact-once release verification.
  - **Explicit Upload Fallback (`ExternalTextureZeroCopyTier::ExplicitUploadFallback`)**: Linux `DMA-BUF`, Windows DXGI, Android `AHardwareBuffer`, HarmonyOS `OH_NativeBuffer`, and `HeadlessSimulated`. Imports report `ExternalTextureImportMode::UploadFallback(reason)` with a structured `ExternalTextureFallbackReason` (or return a diagnostic `Err` while firing the release guard exact-once when no fallback buffer is supplied).
  - Promoting any platform to **Verified Zero-Copy** requires delivering all three ADR-0053 gates together: real native handle import into `wgpu-hal`, target-platform GPU pixel readback tests, and exact-once release verification across GPU submission.
- **Pipeline warm-up policy (ADR-0051, ADR-0053)**: The 9 core pipelines compile eagerly during `GpuRenderer` initialization; the 8 extended blend pipelines (`Multiply`, `Screen`, `Darken`, `Lighten`) compile lazily on first use unless a platform host opts into `GpuRenderer::warm_up_pipelines()` based on measured cold-start, memory, and first-use jank data.

## Public API

| Symbol                                                                 | Role                                                                                   |
| ---------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| `GpuRenderer`                                                          | `Renderer` implementation supporting headless and window-surface rendering             |
| `HeadlessFrame`                                                        | Offscreen RGBA8 pixel buffer with `(x, y)` pixel lookup                                |
| `SurfaceLifecycle` / `SurfaceState`                                    | GPU surface state machine and HiDPI physical-size tracking                             |
| `CosmicTextMeasurer`                                                   | `cosmic-text`-backed text measurer for `LayoutTree`                                    |
| `ExternalTextureHandle` / `ExternalTextureReleaseGuard`                | Platform-neutral external hardware texture descriptor and exact-once GPU release guard |
| `ExternalTexturePlatform` / `ExternalTextureZeroCopyTier`              | Hardware transport classification (`VerifiedZeroCopy` vs `ExplicitUploadFallback`)     |
| `ExternalTextureImportMode` / `ExternalTextureFallbackReason`          | Explicit zero-copy vs upload-fallback import status and structured fallback diagnostics |
| `PipelineWarmupReport`                                                 | Idempotent opt-in extended blend pipeline warm-up metrics                              |
| `SurfaceTarget`                                                        | Re-export of `wgpu::SurfaceTarget` for platform host integration                       |

## Usage

```rust
use ironside_core::geometry::{Rect, Size};
use ironside_core::scene::{Color, DrawCall, RenderScene};
use ironside_render_gpu::GpuRenderer;

let mut renderer = GpuRenderer::new_headless()?;

let mut scene = RenderScene::new();
scene.add_draw_call(DrawCall::Rectangle {
    rect: Rect::new(10.0, 20.0, 40.0, 30.0),
    color: Color::rgb(220, 40, 80),
    corner_radius: 4.0,
    border: None,
});

let frame = renderer.render_to_rgba(&scene, Size::new(100.0, 80.0), 1.0)?;
assert_eq!(frame.width, 100);
assert_eq!(frame.height, 80);
# Ok::<(), ironside_core::types::Error>(())
```

## Testing

```bash
cargo test -p ironside-render-gpu --locked
```

> **Note for headless Linux environments**: Headless GPU tests require a compatible `wgpu` adapter. On servers or CI runners without a physical GPU, install Mesa's software Vulkan driver (for example `mesa-vulkan-drivers libvulkan1` on Debian/Ubuntu).

## License

Licensed under the [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE).
