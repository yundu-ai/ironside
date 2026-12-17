# 42: GPU 渲染器异步初始化

**Phase:** wasm 支持（ADR-0018）

**What to build:** 按 ADR-0018 决策 4 为 `ironside-render-gpu` 增加异步构造函数，去掉浏览器主线程上的 `pollster::block_on`。

**Blocked by:** None (can start immediately)

**Status:** done

- [x] 异步构造 `request_adapter`/`request_device`；原生同步构造函数保留并在内部调用异步版本
- [x] wgpu 启用 WebGPU 与 WebGL2 兜底所需的 feature（只在 wasm 目标上）
- [x] 无头离屏测试在原生平台继续通过；`wasm32-unknown-unknown` clippy 通过
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy 与 ADR-0018 的 wasm clippy，0 warning）

## Comments

### 2026-12-17 完成记录
- `crates/render-gpu/src/renderer/{pipeline.rs,mod.rs}`：`request_adapter`/`request_device` 改为 `async fn`，新增 `GpuRenderer::new_headless_async` 与 `GpuRenderer::new_with_surface_async`；原生同步构造 `new_headless`/`new_with_surface` 以 `#[cfg(not(target_arch = "wasm32"))]` 保留并内部通过 `pollster::block_on` 调用异步版本。
- `crates/render-gpu/Cargo.toml`：`pollster` 移至 `cfg(not(target_arch = "wasm32"))` 依赖，`wgpu` 的 `["webgpu", "webgl"]` feature 仅在 `cfg(target_arch = "wasm32")` 下启用。
- `crates/ui/src/lib.rs`：原生移动壳控制器 `app_controller` 移至 `#[cfg(not(target_arch = "wasm32"))]`，使 `ironside-ui` 在 `wasm32-unknown-unknown` 上完全无阻塞 GPU 初始化。
- 新增 `test_gpu_renderer_headless_async_creation` 单测并跑通全量门禁。
