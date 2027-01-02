# 02: GPU RGBA8 纹理缓存管线与 `VectorGraphic` 离屏光栅化

**What to build:** 在第 4 层 `crates/render-gpu` 落地统一的 `wgpu` RGBA8 纹理采样管线与有界 LRU `TextureCache`（正式支撑 `DrawCall::Image` 外部帧上传），并在可选 Cargo feature `vector` 下基于纯 Rust `tiny-skia` + `svgtypes` 实现 `VectorGraphic` 全部 5 类图元（`Rect`/`Circle`/`Line`/`Path`/`Text`）及 `DrawCall::Path` 的真实 GPU 光栅化、`view_box` 缩放裁剪与纹理缓存。

**Blocked by:** `01: 核心媒体 Provider 契约、矢量样式属性与 SceneBuilder 管线贯通`

**Status:** done

## 实现范围

- [x] 在根目录 `Cargo.toml` 与 `crates/render-gpu/Cargo.toml` 配置特性隔离：
  - `default = ["vector", "svg"]`、`vector = ["dep:tiny-skia", "dep:svgtypes"]`（纯 Rust、零 C/系统库，兼容 MSRV 1.85）
  - 确认 `cargo check -p ironside-render-gpu --no-default-features` 可独立通过编译，无 `vector` 特性时 `GpuRenderer` 安全跳过 `DrawCall::VectorGraphic` / `DrawCall::Path`
- [x] 扩展 `crates/render-gpu/src/shader.wgsl` 新增 `vs_image` / `fs_image` 着色器，并在 `crates/render-gpu/src/image/{mod,tests}.rs` 实现 `ImagePipelineState`：
  - 采用单一 `PREMULTIPLIED_ALPHA_BLENDING` 管线，借助 `ImageInstance` 的 `premultiplied` 标志位同时正确混合 Straight RGBA8（视频帧）与 Premultiplied RGBA8（`tiny-skia` 矢量纹理）
  - 提供有界 LRU `TextureCache`（按项数与字节上限淘汰）及 `GpuRenderer::{upload_rgba_texture, remove_rgba_texture, clear_rgba_textures, media_capabilities}` 公开 API；强校验 `rgba.len() == width * height * 4`
- [x] 在 `crates/render-gpu/src/vector/`（受 `#[cfg(feature = "vector")]` 门控，单文件严格 ≤ 500 行）拆分实现：
  - `path_parse.rs`：通过 `svgtypes::PathParser` 将完整 SVG `d` 路径（`M/L/H/V/C/S/Q/T/A/Z` 及相对命令，含 W3C SVG F.6.5 椭圆弧转三次贝塞尔）转换为 `tiny_skia::Path`
  - `rasterize.rs`：将 `Rect`/`Circle`/`Line`/`Path` 及 `DrawCall::Path` 按 `view_box`（`xMidYMid meet` 等比缩放居中 + `Pixmap` 硬裁剪）光栅为物理像素 RGBA8；按声明顺序切分连续非文本图元段，将 `VectorPrimitive::Text` 变换坐标/字号并委托既有 `TextPipelineState`（保留无系统字体兜底位图与 `ScissorRect` 裁剪）
  - `mod.rs`：以 `(content_hash, phys_w, phys_h)` 为键在高位保留 `ImageId` 命名空间内维护有界 LRU 光栅缓存，对非有限或零宽高 `view_box` 安全跳过
- [x] 更新 `crates/render-gpu/src/renderer/{mod,pipeline,encode}.rs`：新增 `DrawBatch::Images` 批次提交，落地 `DrawCall::Image`（未注册 `ImageId` 安全跳过）、`DrawCall::Path` 与 `DrawCall::VectorGraphic`；同步更新 `Renderer::supports`（`"image"` 恒 `true`，`"path"`/`"vector_graphic"` 跟随 `cfg!(feature = "vector")`）

## 架构边界与关键文件

- **五层依赖与特性隔离**：`crates/render-gpu` 仅依赖 `ironside-core`、`ironside-engine`、`wgpu`、`cosmic-text`、`bytemuck`、`pollster` 及可选纯 Rust `tiny-skia`/`svgtypes`，与 `render-terminal`/`platform`/`plugins`/`protocol` 零横向依赖
- **重点锚定与新增文件**（全部单文件严格 ≤ 500 行）：
  - 修改：`crates/render-gpu/Cargo.toml`、`src/shader.wgsl`、`src/lib.rs`、`src/renderer/{mod,pipeline,encode}.rs`、`tests/headless_primitives.rs`
  - 新增：`crates/render-gpu/src/image/{mod,tests}.rs`、`crates/render-gpu/src/vector/{mod,rasterize,path_parse,tests}.rs`、`tests/headless_vector_and_image.rs`
- **关键渲染不变量**：
  - 矢量光栅缓存统一使用高位命名空间 `ImageId(id | (1u64 << 63))`，杜绝与外部/媒体纹理 ID 冲突
  - `view_box` 非有限或零/负宽高安全跳过；`Text` 委托既有 `TextPipelineState` 确保无系统字体 CI 容器回退位图生效

## 验收与测试标准

- [x] 同步更新 `crates/render-gpu/src/lib.rs` 能力断言与 `crates/render-gpu/tests/headless_primitives.rs`（保留未注册 `ImageId` 安全忽略并对齐已启用的 `DrawCall::Path` 行为）
- [x] 复用离屏 `GpuRenderer::render_to_rgba` Seam 新增 `crates/render-gpu/tests/headless_vector_and_image.rs`：
  - 验证 Straight RGBA8 上传渲染精确像素、覆盖更新同一 `ImageId` 后的像素变化及 LRU 淘汰边界
  - 验证 `VectorGraphic` 全部 5 类图元（含曲线/椭圆弧 `Path` 与 `Text`）的填充/描边颜色像素、`view_box` 越界几何被裁切为 `[0, 0, 0, 0]` 以及 HiDPI `scale_factor = 2.0` 缩放一致性

## 门禁清单

- [x] `cargo fmt --all -- --check`
- [x] `cargo clippy -p ironside-render-gpu --no-default-features --all-targets --locked -- -D warnings`
- [x] 本机、Linux（`x86_64-unknown-linux-gnu`）与 Windows（`x86_64-pc-windows-msvc`）三目标 `cargo clippy --workspace --all-targets --locked -- -D warnings`
- [x] `cargo test --workspace --locked` 且所有新增与修改生产源文件严格 ≤ 500 行

## Comments
