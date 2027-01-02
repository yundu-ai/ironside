# 01: PNG/JPEG 位图解码与运行时纹理同步桥接

**What to build:** 为 Ironside 补齐端到端的 PNG/JPEG 位图解码与运行时纹理同步能力。在保持第 2 层 `ironside-core` 纯数据边界的前提下，于 `ironside-engine` 新增可选 `bitmap` feature（基于工作区依赖树中已有的 `image` 0.25.9，关闭默认特性并启用 `png`、`jpeg`），提供面向字节切片与安全资源上限的 RGBA8 解码器与应用侧图像注册表；在 `ironside-ui` 的 `DesktopApp` 与 `WinitHost` 中建立脏纹理同步通道，将已注册或更新的 RGBA8 位图自动上传至 `GpuRenderer::upload_rgba_texture`，并在释放时调用 `remove_rgba_texture`，使任意 **Component** 可直接通过 `WidgetNode::image_with_alt(image_id, alt_text)` 展示本地或远端位图（例如 ADM 的扫码登录 PNG 二维码与抓取结果缩略图）。

**Blocked by:** None (can start immediately)

**Status:** done

- [x] 第 2 层 `ironside-core` 保持纯数据依赖，仅提供或复用纯 RGBA8 位图描述与 `ImageId` 协议，不引入 `image` 解码依赖
- [x] `crates/engine` 新增默认关闭（或按需由 `ironside-ui` 开启）的 `bitmap` feature，依赖 `image = { version = "0.25.9", default-features = false, features = ["png", "jpeg"] }`，兼容 `wasm32-unknown-unknown` 与 `wasm32-wasip2` 目标
- [x] 提供确定性位图解码 API（支持从 `&[u8]` 解码 PNG/JPEG 为紧致 RGBA8 像素缓冲与宽高，并内置最大输入字节数与最大像素数防护，避免恶意或超大图片耗尽内存），对非法或损坏字节返回结构化错误
- [x] 提供线程安全或 UI 线程友好的位图纹理注册表（分配避开 `GpuRenderer` 矢量缓存高位保留位 `1u64 << 63` 的外部命名空间 `ImageId`，支持注册、原地替换与释放，并追踪待上传/待移除增量队列）
- [x] `DesktopApp` 与 `WinitHost` 在每帧渲染前自动将注册表的增量上传/移除同步到 `GpuRenderer::upload_rgba_texture` 与 `GpuRenderer::remove_rgba_texture`，且在 **Surface** 重建后能按需重新上传活跃纹理
- [x] `WidgetNode::image_with_alt` 在 **GPU Renderer** 下正确渲染解码后的位图，在 **Terminal Renderer** 与 `UiTestHarness` 无头测试下稳定呈现 `alt_text` 降级语义
- [x] 覆盖单元测试与集成测试：有效 PNG/JPEG 解码、损坏输入与超限尺寸拒绝、外部 `ImageId` 命名空间隔离、纹理增删改同步以及 `UiTestHarness` 无头渲染验证
- [x] 通过全套质量门禁（`cargo fmt --check`、本机/Linux/Windows/wasm32 `clippy`、`cargo test --workspace` 与 `--examples` 构建）

## 关联下游

- 解除阻塞：`adownloadmanager/.scratch/ironside-desktop/issues/07-site-grabber.md`（缩略图网格）
- 解除阻塞：`adownloadmanager/.scratch/ironside-desktop/issues/08-creator-publish-and-accounts.md`（扫码登录 PNG 二维码与封面预览）
