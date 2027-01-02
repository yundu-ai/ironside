# ironside-render-gpu

[English](README.md) | **简体中文**

[Ironside](https://github.com/yundu-ai/ironside) 框架的硬件加速 GPU 渲染后端，基于 `wgpu` 与 `cosmic-text` 构建。

`ironside-render-gpu` 位于 Ironside 工作区架构的**第 4 层**，仅依赖 `ironside-core`、`ironside-engine`、`wgpu`、`bytemuck`、`pollster`（非 WASM）与 `cosmic-text`（默认通过 `vector` 引入 `tiny-skia`/`svgtypes`、通过 `svg` 开启 `ironside-engine/svg`；macOS/iOS 上引入 `metal`/`objc`/`wgpu-hal`；可选 `debug` 引入 `ironside-debug`），与窗口系统解耦——窗口 Surface 由平台宿主通过 `wgpu::SurfaceTarget<'static>` 传入。

## Feature Flags

| Feature  | 默认值 | 引入依赖                                  | 说明                                                                 |
| -------- | ------ | ----------------------------------------- | -------------------------------------------------------------------- |
| `vector` | 开启   | `tiny-skia`、`svgtypes`                   | 启用 `VectorGraphic` 矢量路径辅助光栅化与 GPU 纹理缓存               |
| `svg`    | 开启   | `ironside-engine/svg`                     | 联动开启 `ironside-engine` 的安全 SVG 子集解析能力                   |
| `debug`  | 关闭   | `ironside-debug`、`ironside-engine/debug` | 发射零残留 GPU 渲染耗时、管线与 Surface 调试探针事件                 |

## 核心能力

- **双模式 GPU 渲染**：
  - **无头离屏模式（`GpuRenderer::new_headless` + `render_to_rgba`）**：将 `RenderScene` 渲染到 RGBA8 纹理并回读 `HeadlessFrame`，便于像素级断言与 CI 回归测试。
  - **窗口 Surface 模式（`GpuRenderer::new_with_surface` + `render_to_surface`）**：向宿主拥有的 `wgpu::Surface` 提交绘制帧，并在 Surface 丢失或过期时自动恢复配置。
- **Surface 生命周期与 HiDPI 缩放**：`SurfaceLifecycle` 与 `SurfaceState`（`Ready`、`Resizing`、`Lost`、`Paused`）完整管理窗口缩放、高分屏倍率变更以及后台暂停/恢复。
- **文本排版与布局测量**：`CosmicTextMeasurer` 实现 `ironside_engine::layout::TextMeasurer`，`GpuRenderer::register_font_bytes` 支持注册内存中的 TTF/OTF 补充字体。
- **支持的渲染原语**：实心矩形、圆角（`corner_radius`）、边框、裁剪区域、文本、HiDPI 缩放与无头回读（可通过 `Renderer::supports` 查询）。
- **外部硬件媒体分级（ADR-0031、ADR-0053）**：
  - **已验证零拷贝（`ExternalTextureZeroCopyTier::VerifiedZeroCopy`）**：macOS / iOS Metal `IOSurface`（`ExternalTexturePlatform::MacOsIosSurface`）经由 `wgpu-hal` Metal 导入，对单平面 BGRA8/RGBA8 与双平面 NV12/P010 帧返回 `ExternalTextureImportMode::ZeroCopyHardware`，并具备 GPU 像素回读与精确一次（exact-once）释放校验。
  - **显式上传回退（`ExternalTextureZeroCopyTier::ExplicitUploadFallback`）**：Linux `DMA-BUF`、Windows DXGI、Android `AHardwareBuffer`、HarmonyOS `OH_NativeBuffer` 与 `HeadlessSimulated`。导入时报告 `ExternalTextureImportMode::UploadFallback(reason)` 及结构化 `ExternalTextureFallbackReason`（或在未提供回退缓冲区时返回诊断 `Err`，同时仍保证精确一次触发释放守卫）。
  - 将任意平台升级至 **已验证零拷贝** 必须同时交付 ADR-0053 全部三道门禁：真实原生句柄导入 `wgpu-hal`、目标平台 GPU 像素回读测试以及跨 GPU 提交的精确一次释放校验。
- **管线预热策略（ADR-0051、ADR-0053）**：9 条核心管线在 `GpuRenderer` 初始化时立即编译；8 条扩展混合管线（`Multiply`、`Screen`、`Darken`、`Lighten`）默认在首次使用时按需惰性编译，平台宿主也可基于实测冷启动、内存与首帧抖动数据显式调用 `GpuRenderer::warm_up_pipelines()` 预热。

## 公开 API

| 符号                                                           | 职责                                                                       |
| -------------------------------------------------------------- | -------------------------------------------------------------------------- |
| `GpuRenderer`                                                  | 支持无头离屏与窗口 Surface 渲染的 `Renderer` 实现                          |
| `HeadlessFrame`                                                | 离屏 RGBA8 像素帧缓冲，支持按 `(x, y)` 像素坐标查询                        |
| `SurfaceLifecycle` / `SurfaceState`                            | GPU Surface 状态机与 HiDPI 物理尺寸追踪                                    |
| `CosmicTextMeasurer`                                           | 供 `LayoutTree` 使用的 `cosmic-text` 文本测量器                            |
| `ExternalTextureHandle` / `ExternalTextureReleaseGuard`        | 平台无关的外部硬件纹理描述符与精确一次 GPU 释放守卫                        |
| `ExternalTexturePlatform` / `ExternalTextureZeroCopyTier`      | 硬件传输分级分类（`VerifiedZeroCopy` vs `ExplicitUploadFallback`）         |
| `ExternalTextureImportMode` / `ExternalTextureFallbackReason`  | 显式零拷贝 / 上传回退导入状态与结构化回退原因诊断                          |
| `PipelineWarmupReport`                                         | 幂等按需扩展混合管线预热指标报告                                           |
| `SurfaceTarget`                                                | 重新导出的 `wgpu::SurfaceTarget`，供平台宿主接入                           |

## 使用示例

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

## 测试

```bash
cargo test -p ironside-render-gpu --locked
```

> **无头 Linux 环境提示**：无头 GPU 测试需要可用的 `wgpu` 适配器。在无物理显卡的服务器或 CI Runner 上，请安装 Mesa 软件 Vulkan 驱动（例如 Debian/Ubuntu 下的 `mesa-vulkan-drivers libvulkan1`）。

## 许可证

遵循 [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE) 开源许可。
