# POC-3 验收报告（GPU Renderer + WinitHost + 桌面 GUI Todo List）

**日期：** 2026-12-14  
**范围：** `.scratch/poc-3-gpu-renderer/spec.md`（Ticket 01–05 全部完成）  
**桌面示例：** `cargo run -p ironside-ui --example todo-list-gpu --locked`  
**验证环境：** macOS (`Darwin arm64`, Apple Silicon Metal GPU)，`rustc 1.100.1 (20ddd0171 2026-11-25)`

---

## 一、ADR-008 POC-3 与 ADR-004 验证项逐项结论

| 验证项 | 结论 | 验证依据 |
| ------ | ---- | -------- |
| **图形栈升级（`wgpu 24` + `winit 0.30`）** | ✅ 通过 | 升级至 `wgpu 24.0.5` 与 `winit 0.30.13`（均兼容 Rust 1.85 MSRV）；通过 `Arc<Window>` 实现静态 `Surface<'static>` 生命周期，彻底解除原 `wgpu 22` 注释阻塞。 |
| **`RenderScene` 矩形/圆角/边框/裁剪 GPU 渲染** | ✅ 通过 | WGSL SDF 片段着色器单通道绘制抗锯齿圆角与描边边框，有序消费 `PushClip`/`PopClip` 映射为 GPU scissor 矩形，安全跳过 `Image`/`Path`。`headless_primitives` 3 项 Metal 离屏像素测试全绿。 |
| **桌面 `cosmic-text` 测量与 GPU 文字光栅化** | ✅ 通过 | `CosmicTextMeasurer` 实现 `TextMeasurer`（支持系统字体 + `with_font_bytes` 兜底字体 + 无系统字体容器回退）；`TextPipelineState` 维护 `1024×1024 R8Unorm` 动态字形图集。`headless_text` 2 项中英文排版与裁剪像素测试全绿。 |
| **HiDPI 倍率缩放与 ADR-004 Surface 恢复状态机** | ✅ 通过 | `SurfaceLifecycle` 完整实现 `Ready / Resizing / Lost / Paused` 转换与自动全量重绘标记；`render_to_surface` 在 `Paused` 安全跳过、遇 `Lost`/`Outdated` 自动重建重试。`surface_and_hidpi` 3 项 2× Retina 与状态机测试全绿。 |
| **桌面 `WinitHost` 按需重绘与共享 `TodoApp` 闭环** | ✅ 通过 | `DesktopApp` 与 `WinitHost`（`ControlFlow::Wait` 按需请求重绘）零改动复用 POC-6 共享 `TodoApp`；`desktop_gpu_todo` 在 2× Retina 无头 Metal 画布上跑通按需重绘、中文输入、物理坐标点击添加/勾选与 Resize，且 `examples/todo-list-gpu.rs` 编译通过。 |

---

## 二、与 ADR-008 / ADR-004 的差异与环境边界说明（保留原 ADR 未改写）

1. **澄清 `ADR-008` POC-3「窗口归属」措辞**：`ADR-008` 曾写作「GPU Renderer 能创建窗口」；POC-3 遵循 `GLOSSARY.md` 与 `ADR-0010`，窗口创建、事件循环与 `Surface` 归属平台层 `WinitHost`，`GpuRenderer` 仅接收 `SurfaceTarget<'static>` 或离屏纹理并消费 `RenderScene`（零 `winit` 依赖）。
2. **`DrawCall::Image` 与 `DrawCall::Path`**：保留枚举协议并在 `GpuRenderer` 中安全跳过，留待后续迭代补齐纹理上传与矢量路径管线。
3. **跨平台真机与 CI 边界**：本机 Apple Silicon macOS 已完成真实 Metal GPU 无头像素回归测试与 `todo-list-gpu` 示例编译；Windows / Linux 实体桌面窗口的视觉观感需在对应桌面环境人工补验，若无硬件 GPU 的 Linux CI runner 无软件 Vulkan 驱动（如 Lavapipe），需在 CI 环境确认适配器可用性或显式标注软件后端配置。
4. **覆盖率门槛**：本机未安装覆盖率工具（`cargo-llvm-cov`/`llvm-cov`），行覆盖率百分比待 CI 补齐。
